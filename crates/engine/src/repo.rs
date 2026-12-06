//! Keeping records in the product's repository.
//!
//! The workspace folder is a copy (a clone) of the product's repository.
//! The engine writes record files there, commits them with the customer's
//! own Git identity, and sends them to GitHub with the customer's own Git
//! sign-in. It only ever touches the files it is given.

use std::path::Path;
use std::time::Duration;

use crate::error::{EngineError, Result};
use crate::github;
use crate::tools::{process, tail};

const GIT_TIMEOUT: Duration = Duration::from_secs(180);

fn git(workspace: Option<&Path>, args: &[&str]) -> Result<process::Output> {
    let program = which::which("git")
        .map_err(|_| EngineError::Rule("Git is not installed on this PC".into()))?;
    let mut full: Vec<String> = Vec::new();
    if let Some(dir) = workspace {
        full.push("-C".to_string());
        full.push(dir.display().to_string());
    }
    full.extend(args.iter().map(|a| a.to_string()));
    process::run(
        &program,
        &full,
        None,
        &[("GIT_TERMINAL_PROMPT", "0")],
        None,
        GIT_TIMEOUT,
    )?
    .ok_or_else(|| EngineError::Rule("Git did not answer within three minutes".into()))
}

fn failed(what: &str, output: &process::Output) -> EngineError {
    EngineError::Rule(format!("{what}. Git says: {}", tail(&output.stderr, 3)))
}

/// Two addresses name the same repository when they match once written
/// the same way.
fn same_repository(a: &str, b: &str) -> bool {
    match (github::canonical_address(a), github::canonical_address(b)) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(&b),
        _ => a.trim().trim_end_matches('/') == b.trim().trim_end_matches('/'),
    }
}

/// Makes sure the workspace folder is a copy of the repository: copies it
/// into an empty folder, accepts a folder that already is a copy, and
/// refuses anything else so no other folder is ever written into.
pub fn prepare_workspace(workspace: &Path, repository: &str) -> Result<()> {
    std::fs::create_dir_all(workspace)?;

    if workspace.join(".git").exists() {
        let origin = git(Some(workspace), &["remote", "get-url", "origin"])?;
        let origin = origin.stdout.trim();
        if !origin.is_empty() && same_repository(origin, repository) {
            return Ok(());
        }
        return Err(EngineError::Rule(format!(
            "the workspace folder is a copy of a different repository ({origin}). Choose an empty folder for this product"
        )));
    }

    let has_files = std::fs::read_dir(workspace)?.next().is_some();
    if has_files {
        return Err(EngineError::Rule(
            "the workspace folder has files in it but is not a copy of the repository. Choose an empty folder for this product".into(),
        ));
    }

    let target = workspace.display().to_string();
    let cloned = git(None, &["clone", repository, &target])?;
    if !cloned.success() {
        return Err(failed(
            "The repository could not be copied to this PC",
            &cloned,
        ));
    }
    Ok(())
}

/// The customer's name as Git knows it, for the records.
pub fn identity(workspace: &Path) -> Result<String> {
    let name = git(Some(workspace), &["config", "user.name"])?;
    let name = name.stdout.trim().to_string();
    if name.is_empty() {
        return Err(EngineError::Rule(
            "Git does not know your name yet. Open a terminal and run: git config --global user.name \"Your Name\", and the same with user.email and your e-mail address".into(),
        ));
    }
    Ok(name)
}

/// Writes the files below the workspace and commits exactly those files.
/// Returns the commit's short id. If nothing changed, returns the commit
/// the workspace is already at.
pub fn commit_files(workspace: &Path, files: &[(String, String)], message: &str) -> Result<String> {
    let mut paths: Vec<&str> = Vec::new();
    for (relative, text) in files {
        let relative_path = Path::new(relative);
        let stays_inside = relative_path.is_relative()
            && !relative_path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir));
        if !stays_inside {
            return Err(EngineError::Rule(format!(
                "a record must stay inside the workspace: {relative}"
            )));
        }
        let path = workspace.join(relative_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, text)?;
        paths.push(relative);
    }

    let mut add = vec!["add", "--"];
    add.extend(&paths);
    let added = git(Some(workspace), &add)?;
    if !added.success() {
        return Err(failed("The records could not be added", &added));
    }

    let mut staged = vec!["diff", "--cached", "--quiet", "--"];
    staged.extend(&paths);
    // Exit code 1 means there is something to commit.
    if git(Some(workspace), &staged)?.code == Some(1) {
        let mut commit = vec!["commit", "-m", message, "--"];
        commit.extend(&paths);
        let committed = git(Some(workspace), &commit)?;
        if !committed.success() {
            return Err(failed("The records could not be committed", &committed));
        }
    }

    let head = git(Some(workspace), &["rev-parse", "--short", "HEAD"])?;
    if !head.success() {
        return Err(failed("The commit could not be read", &head));
    }
    Ok(head.stdout.trim().to_string())
}

/// Sends the workspace's commits to the repository.
pub fn push(workspace: &Path) -> Result<()> {
    let pushed = git(Some(workspace), &["push", "-u", "origin", "HEAD"])?;
    if !pushed.success() {
        return Err(failed(
            "The records could not be sent to the repository",
            &pushed,
        ));
    }
    Ok(())
}

// ---- building: a stage's branch ---------------------------------------------

fn text_of(workspace: &Path, args: &[&str], what: &str) -> Result<String> {
    let out = git(Some(workspace), args)?;
    if !out.success() {
        return Err(failed(what, &out));
    }
    Ok(out.stdout.trim().to_string())
}

/// The branch the workspace is on.
pub fn current_branch(workspace: &Path) -> Result<String> {
    text_of(
        workspace,
        &["rev-parse", "--abbrev-ref", "HEAD"],
        "The workspace's branch could not be read",
    )
}

/// The short id of the commit the workspace is at.
pub fn head(workspace: &Path) -> Result<String> {
    text_of(
        workspace,
        &["rev-parse", "--short", "HEAD"],
        "The commit could not be read",
    )
}

/// Whether anything in the workspace differs from the last commit.
pub fn has_changes(workspace: &Path) -> Result<bool> {
    Ok(!text_of(
        workspace,
        &["status", "--porcelain"],
        "The workspace's state could not be read",
    )?
    .is_empty())
}

/// Moves the workspace to a stage's branch, making it from where the
/// workspace stands if it does not exist yet.
pub fn start_branch(workspace: &Path, branch: &str) -> Result<()> {
    let exists = git(
        Some(workspace),
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )?
    .success();
    let moved = if exists {
        git(Some(workspace), &["checkout", branch])?
    } else {
        git(Some(workspace), &["checkout", "-b", branch])?
    };
    if !moved.success() {
        return Err(failed(
            "The branch for this stage could not be opened",
            &moved,
        ));
    }
    Ok(())
}

/// Commits everything that changed in the workspace. Returns the commit's
/// short id, or `None` when nothing had changed.
pub fn commit_all(workspace: &Path, message: &str) -> Result<Option<String>> {
    let added = git(Some(workspace), &["add", "-A"])?;
    if !added.success() {
        return Err(failed("The work could not be added", &added));
    }
    // Exit code 1 means there is something to commit.
    if git(Some(workspace), &["diff", "--cached", "--quiet"])?.code != Some(1) {
        return Ok(None);
    }
    let committed = git(Some(workspace), &["commit", "-m", message])?;
    if !committed.success() {
        return Err(failed("The work could not be committed", &committed));
    }
    head(workspace).map(Some)
}

/// The files that differ between a commit and where the workspace is now.
pub fn files_changed_since(workspace: &Path, base: &str) -> Result<Vec<String>> {
    Ok(text_of(
        workspace,
        &["diff", "--name-only", base, "HEAD"],
        "The changed files could not be listed",
    )?
    .lines()
    .map(str::to_string)
    .collect())
}

/// Throws away whatever was changed and not committed. Used after a seat
/// that only checks has run, so that it cannot leave changes behind.
/// Returns whether there was anything to throw away.
pub fn discard_uncommitted(workspace: &Path) -> Result<bool> {
    if !has_changes(workspace)? {
        return Ok(false);
    }
    let reset = git(Some(workspace), &["reset", "--hard", "--quiet"])?;
    if !reset.success() {
        return Err(failed("Changes could not be undone", &reset));
    }
    let cleaned = git(Some(workspace), &["clean", "-fd", "--quiet"])?;
    if !cleaned.success() {
        return Err(failed("New files could not be removed", &cleaned));
    }
    Ok(true)
}

/// Sends a branch to the repository.
pub fn push_branch(workspace: &Path, branch: &str) -> Result<()> {
    let pushed = git(Some(workspace), &["push", "-u", "origin", branch])?;
    if !pushed.success() {
        return Err(failed(
            "The branch could not be sent to the repository",
            &pushed,
        ));
    }
    Ok(())
}

/// Brings a stage's branch into the baseline with a merge commit, leaving
/// the workspace on the baseline. Returns the merge's short id.
pub fn merge_into(workspace: &Path, baseline: &str, branch: &str, message: &str) -> Result<String> {
    let moved = git(Some(workspace), &["checkout", baseline])?;
    if !moved.success() {
        return Err(failed("The baseline could not be opened", &moved));
    }
    let merged = git(
        Some(workspace),
        &["merge", "--no-ff", "-m", message, branch],
    )?;
    if !merged.success() {
        // Leave the baseline as it was.
        let _ = git(Some(workspace), &["merge", "--abort"]);
        return Err(failed("The stage could not be merged", &merged));
    }
    head(workspace)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Remote {
        _dir: tempfile::TempDir,
        url: String,
    }

    /// A repository standing in for GitHub: an empty one in a folder.
    fn remote() -> Remote {
        let dir = tempfile::tempdir().unwrap();
        let out = git(None, &["init", "--bare", &dir.path().display().to_string()]).unwrap();
        assert!(out.success());
        Remote {
            url: dir.path().display().to_string(),
            _dir: dir,
        }
    }

    fn name_the_customer(workspace: &Path) {
        for (key, value) in [
            ("user.name", "A Customer"),
            ("user.email", "customer@example.com"),
        ] {
            assert!(
                git(Some(workspace), &["config", key, value])
                    .unwrap()
                    .success()
            );
        }
    }

    fn file(path: &str, text: &str) -> (String, String) {
        (path.to_string(), text.to_string())
    }

    #[test]
    fn records_are_committed_and_reach_the_repository() {
        let remote = remote();
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().join("product");

        prepare_workspace(&workspace, &remote.url).unwrap();
        name_the_customer(&workspace);
        assert_eq!(identity(&workspace).unwrap(), "A Customer");

        let files = [
            file("product/rules.md", "# Rules\n"),
            file("product/plan/plan.json", "{}\n"),
        ];
        let commit = commit_files(&workspace, &files, "Plan version 1 approved").unwrap();
        assert!(!commit.is_empty());
        push(&workspace).unwrap();

        // Someone else copying the repository gets the records.
        let other = tempfile::tempdir().unwrap();
        prepare_workspace(other.path(), &remote.url).unwrap();
        // Git on Windows may hand the lines out with its own endings.
        assert_eq!(
            std::fs::read_to_string(other.path().join("product/rules.md"))
                .unwrap()
                .replace("\r\n", "\n"),
            "# Rules\n"
        );
        let log = git(Some(other.path()), &["log", "--format=%an: %s"]).unwrap();
        assert_eq!(log.stdout.trim(), "A Customer: Plan version 1 approved");
    }

    #[test]
    fn saving_the_same_records_twice_makes_one_commit() {
        let remote = remote();
        let dir = tempfile::tempdir().unwrap();
        prepare_workspace(dir.path(), &remote.url).unwrap();
        name_the_customer(dir.path());
        let files = [file("product/rules.md", "# Rules\n")];
        let first = commit_files(dir.path(), &files, "one").unwrap();
        let second = commit_files(dir.path(), &files, "two").unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn only_the_given_files_are_committed() {
        let remote = remote();
        let dir = tempfile::tempdir().unwrap();
        prepare_workspace(dir.path(), &remote.url).unwrap();
        name_the_customer(dir.path());
        std::fs::write(dir.path().join("notes.txt"), "the customer's own file").unwrap();
        commit_files(
            dir.path(),
            &[file("product/rules.md", "# Rules\n")],
            "records",
        )
        .unwrap();
        let tracked = git(Some(dir.path()), &["ls-files"]).unwrap();
        assert_eq!(tracked.stdout.trim(), "product/rules.md");
    }

    #[test]
    fn a_folder_that_is_not_a_copy_of_the_repository_is_refused() {
        let remote = remote();

        let with_files = tempfile::tempdir().unwrap();
        std::fs::write(with_files.path().join("a.txt"), "x").unwrap();
        let err = prepare_workspace(with_files.path(), &remote.url)
            .unwrap_err()
            .to_string();
        assert!(err.contains("not a copy of the repository"), "{err}");

        let other_remote = self::remote();
        let copy = tempfile::tempdir().unwrap();
        prepare_workspace(copy.path(), &other_remote.url).unwrap();
        let err = prepare_workspace(copy.path(), &remote.url)
            .unwrap_err()
            .to_string();
        assert!(err.contains("different repository"), "{err}");
    }

    #[test]
    fn a_record_cannot_be_written_outside_the_workspace() {
        let remote = remote();
        let dir = tempfile::tempdir().unwrap();
        prepare_workspace(dir.path(), &remote.url).unwrap();
        for path in ["../escape.md", "/tmp/escape.md"] {
            assert!(
                commit_files(dir.path(), &[file(path, "x")], "no").is_err(),
                "{path}"
            );
        }
    }

    #[test]
    fn addresses_are_compared_as_repositories() {
        assert!(same_repository(
            "git@github.com:Owner/Product.git",
            "https://github.com/owner/product"
        ));
        assert!(!same_repository(
            "https://github.com/owner/product",
            "https://github.com/owner/other"
        ));
        assert!(same_repository("/srv/git/product/", "/srv/git/product"));
    }

    #[test]
    fn a_stage_is_built_on_its_own_branch_and_merged_on_request() {
        let remote = remote();
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        prepare_workspace(ws, &remote.url).unwrap();
        for (key, value) in [
            ("user.name", "Test Customer"),
            ("user.email", "t@example.com"),
        ] {
            assert!(git(Some(ws), &["config", key, value]).unwrap().success());
        }
        commit_files(ws, &[("product/plan.md".into(), "plan\n".into())], "Plan").unwrap();
        let baseline = current_branch(ws).unwrap();
        let base = head(ws).unwrap();

        start_branch(ws, "stage-1").unwrap();
        assert_eq!(current_branch(ws).unwrap(), "stage-1");
        // Nothing changed yet: nothing to commit.
        assert_eq!(commit_all(ws, "empty").unwrap(), None);

        std::fs::create_dir_all(ws.join("src")).unwrap();
        std::fs::write(ws.join("src/app.txt"), "code\n").unwrap();
        assert!(has_changes(ws).unwrap());
        let commit = commit_all(ws, "Stage 1, package 1").unwrap().unwrap();
        assert_eq!(head(ws).unwrap(), commit);
        assert_eq!(files_changed_since(ws, &base).unwrap(), ["src/app.txt"]);

        // A seat that only checks left a change and a new file behind.
        std::fs::write(ws.join("src/app.txt"), "tampered\n").unwrap();
        std::fs::write(ws.join("left-behind.log"), "x").unwrap();
        assert!(discard_uncommitted(ws).unwrap());
        assert_eq!(
            std::fs::read_to_string(ws.join("src/app.txt"))
                .unwrap()
                .trim(),
            "code"
        );
        assert!(!ws.join("left-behind.log").exists());
        assert!(!discard_uncommitted(ws).unwrap());

        // Opening the branch again returns to it.
        start_branch(ws, "stage-1").unwrap();
        push_branch(ws, "stage-1").unwrap();
        // The baseline has not moved until the customer merges.
        assert!(
            !git(Some(ws), &["show", &format!("{baseline}:src/app.txt")])
                .unwrap()
                .success()
        );
        merge_into(ws, &baseline, "stage-1", "Merge stage 1").unwrap();
        assert_eq!(current_branch(ws).unwrap(), baseline);
        assert!(ws.join("src/app.txt").exists());
    }
}
