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
}
