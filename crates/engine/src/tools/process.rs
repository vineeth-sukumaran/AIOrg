//! Runs an external program with a time limit and captures its output.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// How long to keep reading output after the program has exited. A program
/// can leave a background process behind that keeps the output open; this
/// stops such a process from blocking the app.
const OUTPUT_GRACE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// The exit code. `None` if the program was stopped by a signal.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

/// Finds a command the way a terminal would. A tool installed while the
/// app is open may have added its folder to the search path after the app
/// read it, so on Windows the path as it is saved now is searched as well.
pub fn find_command(command: &str) -> Option<std::path::PathBuf> {
    if let Ok(found) = which::which(command) {
        return Some(found);
    }
    let saved = saved_search_path()?;
    let here = std::env::current_dir().ok()?;
    which::which_in(command, Some(saved), here).ok()
}

/// The search path Windows has saved for this PC and this account.
#[cfg(windows)]
fn saved_search_path() -> Option<String> {
    const SCRIPT: &str = "[Environment]::GetEnvironmentVariable('Path','Machine') + ';' +         [Environment]::GetEnvironmentVariable('Path','User')";
    let powershell = which::which("powershell").ok()?;
    let out = run(
        &powershell,
        &[
            "-NoProfile".to_string(),
            "-Command".to_string(),
            SCRIPT.to_string(),
        ],
        None,
        &[],
        None,
        Duration::from_secs(20),
    )
    .ok()??;
    let path = out.stdout.trim().to_string();
    (!path.is_empty()).then_some(path)
}

#[cfg(not(windows))]
fn saved_search_path() -> Option<String> {
    // On Linux a running program sees the same search path a new one would.
    None
}

/// The script an npm launcher file starts, relative to the launcher's
/// folder. npm puts a small batch file on the search path for every tool
/// it installs; a batch file cannot take a long prompt as an argument, so
/// the script is started with Node directly instead.
///
/// The launcher's last line reads:
/// `... "%_prog%"  "%dp0%\node_modules\pkg\bin\tool" %*`
pub fn npm_launcher_script(launcher: &str) -> Option<String> {
    let line = launcher.lines().rev().find(|l| l.contains("%*"))?;
    let before = line.split("%*").next()?.trim_end();
    let quoted = before.strip_suffix('"')?;
    let script = quoted.rsplit('"').next()?;
    let relative = script.strip_prefix("%dp0%\\")?;
    (!relative.is_empty()).then(|| relative.to_string())
}

/// How to start `program` so that any text can be passed as an argument:
/// the program itself, or Node with the script behind an npm launcher.
pub fn direct_start(program: &Path) -> Option<(std::path::PathBuf, Vec<String>)> {
    let ending = program
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ending != "cmd" && ending != "bat" {
        return Some((program.to_path_buf(), Vec::new()));
    }
    let folder = program.parent()?;
    let script = npm_launcher_script(&std::fs::read_to_string(program).ok()?)?;
    let target = folder.join(&script);
    // Some packages ship a program of their own; the launcher then names
    // it directly and Node is not involved.
    if script.to_lowercase().ends_with(".exe") {
        return Some((target, Vec::new()));
    }
    let node = [folder.join("node.exe")]
        .into_iter()
        .find(|p| p.is_file())
        .or_else(|| which::which("node").ok())?;
    Some((node, vec![target.display().to_string()]))
}

/// Runs `program` and waits for it, at most `timeout`.
///
/// Returns `Ok(None)` when the time limit was reached; the program and
/// everything it started are then stopped. The text in `stdin`, if any, is
/// written to the program's input.
pub fn run(
    program: &Path,
    args: &[String],
    workdir: Option<&Path>,
    envs: &[(&str, &str)],
    stdin: Option<&str>,
    timeout: Duration,
) -> std::io::Result<Option<Output>> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = workdir {
        cmd.current_dir(dir);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    prepare(&mut cmd);

    let mut child = cmd.spawn()?;

    // Feed stdin from its own thread so a full pipe cannot block us.
    if let (Some(mut pipe), Some(text)) = (child.stdin.take(), stdin) {
        let text = text.to_owned();
        thread::spawn(move || {
            // The program may exit before reading everything; that is fine.
            let _ = pipe.write_all(text.as_bytes());
        });
    }

    let stdout = child.stdout.take().map(Capture::start);
    let stderr = child.stderr.take().map(Capture::start);

    let started = Instant::now();
    let status = loop {
        match child.try_wait()? {
            Some(status) => break status,
            None if started.elapsed() >= timeout => {
                stop_tree(&mut child);
                let _ = child.wait();
                return Ok(None);
            }
            None => thread::sleep(Duration::from_millis(40)),
        }
    };

    let deadline = Instant::now() + OUTPUT_GRACE;
    Ok(Some(Output {
        code: status.code(),
        stdout: stdout.map(|c| c.finish(deadline)).unwrap_or_default(),
        stderr: stderr.map(|c| c.finish(deadline)).unwrap_or_default(),
    }))
}

/// Starts `program`, sends it `input`, and keeps its input open while it
/// answers. Returns what it printed once `done` says the answer is
/// complete, the program ends, or `timeout` passes; the program is then
/// stopped.
///
/// This is for programs that serve requests over standard input and
/// output and would stop, mid-answer, if their input were closed.
pub fn exchange(
    program: &Path,
    args: &[String],
    workdir: Option<&Path>,
    input: &str,
    done: impl Fn(&str) -> bool,
    timeout: Duration,
) -> std::io::Result<String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = workdir {
        cmd.current_dir(dir);
    }
    prepare(&mut cmd);

    let mut child = cmd.spawn()?;
    // Held open until the answer is complete.
    let mut stdin = child.stdin.take();
    if let Some(pipe) = stdin.as_mut() {
        let _ = pipe.write_all(input.as_bytes());
        let _ = pipe.flush();
    }
    let stdout = child.stdout.take().map(Capture::start);
    // Read and discard, so a full pipe cannot block the program.
    let _stderr = child.stderr.take().map(Capture::start);

    let started = Instant::now();
    loop {
        let so_far = stdout.as_ref().map(Capture::snapshot).unwrap_or_default();
        if done(&so_far) || started.elapsed() >= timeout || child.try_wait()?.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(40));
    }

    drop(stdin);
    stop_tree(&mut child);
    let _ = child.wait();
    Ok(stdout
        .map(|c| c.finish(Instant::now() + Duration::from_millis(200)))
        .unwrap_or_default())
}

/// Collects a program's output on a background thread, so what was read so
/// far is available even if the output never closes.
struct Capture {
    bytes: Arc<Mutex<Vec<u8>>>,
    done: Arc<AtomicBool>,
}

impl Capture {
    fn start<R: Read + Send + 'static>(mut pipe: R) -> Capture {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let done = Arc::new(AtomicBool::new(false));
        let (bytes_in, done_in) = (bytes.clone(), done.clone());
        thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => bytes_in
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .extend_from_slice(&chunk[..n]),
                }
            }
            done_in.store(true, Ordering::SeqCst);
        });
        Capture { bytes, done }
    }

    /// What has been read so far.
    fn snapshot(&self) -> String {
        let bytes = self.bytes.lock().unwrap_or_else(|e| e.into_inner());
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// Waits until the output is complete or `deadline` passes, then
    /// returns what was read.
    fn finish(self, deadline: Instant) -> String {
        while !self.done.load(Ordering::SeqCst) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        let bytes = self.bytes.lock().unwrap_or_else(|e| e.into_inner());
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// Unix: give the program its own process group, so it can be stopped
/// together with everything it started.
#[cfg(unix)]
fn prepare(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

#[cfg(unix)]
fn stop_tree(child: &mut Child) {
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: `kill` has no memory-safety requirements. A negative id
        // addresses the process group created in `prepare`.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
}

/// Windows: a console program started from a windowed app opens a console
/// window unless told not to.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
fn prepare(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(windows)]
fn stop_tree(child: &mut Child) {
    use std::os::windows::process::CommandExt;
    // `taskkill /T` stops the program together with everything it started.
    let _ = Command::new("taskkill")
        .args(["/PID", &child.id().to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let _ = child.kill();
}

#[cfg(not(any(unix, windows)))]
fn prepare(_cmd: &mut Command) {}

#[cfg(not(any(unix, windows)))]
fn stop_tree(child: &mut Child) {
    let _ = child.kill();
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    use std::path::PathBuf;

    fn sh() -> PathBuf {
        PathBuf::from("/bin/sh")
    }

    fn args(script: &str) -> Vec<String> {
        vec!["-c".to_string(), script.to_string()]
    }

    #[test]
    fn captures_output_and_exit_code() {
        let out = run(
            &sh(),
            &args("echo hello; echo oops >&2; exit 3"),
            None,
            &[],
            None,
            Duration::from_secs(5),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out.code, Some(3));
        assert_eq!(out.stdout.trim(), "hello");
        assert_eq!(out.stderr.trim(), "oops");
        assert!(!out.success());
    }

    #[test]
    fn passes_stdin_and_environment() {
        let out = run(
            &sh(),
            &args("cat; echo \"-$OMNIFORGE_TEST\""),
            None,
            &[("OMNIFORGE_TEST", "yes")],
            Some("from stdin"),
            Duration::from_secs(5),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out.stdout.trim(), "from stdin-yes");
    }

    #[test]
    fn captures_large_output() {
        let out = run(
            &sh(),
            &args("i=0; while [ $i -lt 20000 ]; do echo 0123456789; i=$((i+1)); done"),
            None,
            &[],
            None,
            Duration::from_secs(30),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out.stdout.len(), 20000 * 11);
    }

    #[test]
    fn stops_a_program_and_what_it_started_when_time_is_up() {
        let started = Instant::now();
        // The shell starts `sleep` as a separate process that would keep
        // the output open for 30 seconds if only the shell were stopped.
        let out = run(
            &sh(),
            &args("sleep 30; echo late"),
            None,
            &[],
            None,
            Duration::from_millis(200),
        )
        .unwrap();
        assert!(out.is_none());
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn an_exchange_keeps_the_input_open_until_the_answer_is_complete() {
        let started = Instant::now();
        // Answers each line after a short pause, as a server would.
        let out = exchange(
            &sh(),
            &args("while read line; do sleep 0.2; echo \"got $line\"; done"),
            None,
            "one\ntwo\n",
            |so_far| so_far.contains("got two"),
            Duration::from_secs(20),
        )
        .unwrap();
        assert!(out.contains("got one"));
        assert!(out.contains("got two"));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn an_exchange_gives_up_when_time_is_up() {
        let started = Instant::now();
        let out = exchange(
            &sh(),
            &args("echo hello; sleep 30"),
            None,
            "",
            |so_far| so_far.contains("never"),
            Duration::from_millis(300),
        )
        .unwrap();
        assert_eq!(out.trim(), "hello");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_leftover_background_process_does_not_block() {
        let started = Instant::now();
        let out = run(
            &sh(),
            &args("sleep 30 & echo done"),
            None,
            &[],
            None,
            Duration::from_secs(20),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out.stdout.trim(), "done");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn the_script_behind_an_npm_launcher_is_found() {
        // As npm 10 writes the launcher for a package's command.
        let launcher = "@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n  SET PATHEXT=%PATHEXT:;.JS;=;%\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@maker\\tool\\bin\\tool\" %*\r\n";
        assert_eq!(
            npm_launcher_script(launcher).as_deref(),
            Some("node_modules\\@maker\\tool\\bin\\tool")
        );
        // A package with a program of its own (as opencode-ai 1.19.6 has).
        assert_eq!(
            npm_launcher_script(
                "@ECHO off\r\n\"%dp0%\\node_modules\\opencode-ai\\bin\\opencode.exe\"   %*\r\n"
            )
            .as_deref(),
            Some("node_modules\\opencode-ai\\bin\\opencode.exe")
        );
        // Another batch file is left alone.
        assert_eq!(npm_launcher_script("@echo off\r\necho hello\r\n"), None);
        assert_eq!(
            npm_launcher_script("@echo off\r\ncall other.exe %*\r\n"),
            None
        );
        // A program that is not a batch file starts as it is.
        let plain = Path::new("/usr/bin/tool");
        assert_eq!(direct_start(plain), Some((plain.to_path_buf(), Vec::new())));
    }
}
