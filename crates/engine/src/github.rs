//! The GitHub repository that holds a product's baseline.
//!
//! This version only checks that the repository can be reached with the
//! customer's own git sign-in. It never handles a GitHub login itself.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::tools::{process, tail};

/// Splits a GitHub address into owner and repository name. Accepts
/// `https://github.com/owner/name`, with or without `.git`, and
/// `git@github.com:owner/name.git`.
pub fn parse_repository(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    let rest = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("http://github.com/"))
        .or_else(|| url.strip_prefix("git@github.com:"))
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, name) = rest.split_once('/')?;
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if valid(owner) && valid(name) {
        Some((owner.to_string(), name.to_string()))
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositoryCheck {
    pub reachable: bool,
    pub message: String,
}

/// Asks git whether the repository can be reached with the sign-in already
/// saved on this PC. Git is told not to ask for a password.
pub fn check_repository(url: &str) -> RepositoryCheck {
    if parse_repository(url).is_none() {
        return RepositoryCheck {
            reachable: false,
            message: "This is not a GitHub repository address.".to_string(),
        };
    }
    let Ok(git) = which::which("git") else {
        return RepositoryCheck {
            reachable: false,
            message: "Git is not installed on this PC.".to_string(),
        };
    };
    let args = vec![
        "ls-remote".to_string(),
        "--heads".to_string(),
        url.trim().to_string(),
    ];
    match process::run(
        &git,
        &args,
        None,
        &[("GIT_TERMINAL_PROMPT", "0")],
        None,
        Duration::from_secs(30),
    ) {
        Ok(Some(out)) if out.success() => RepositoryCheck {
            reachable: true,
            message: "Git can reach this repository.".to_string(),
        },
        Ok(Some(out)) => RepositoryCheck {
            reachable: false,
            message: format!(
                "Git could not reach this repository. {}",
                tail(&out.stderr, 2)
            ),
        },
        Ok(None) => RepositoryCheck {
            reachable: false,
            message: "Git did not answer within 30 seconds.".to_string(),
        },
        Err(e) => RepositoryCheck {
            reachable: false,
            message: format!("Git could not be started: {e}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_common_address_forms() {
        let expected = Some(("owner".to_string(), "my-repo".to_string()));
        assert_eq!(
            parse_repository("https://github.com/owner/my-repo"),
            expected
        );
        assert_eq!(
            parse_repository("https://github.com/owner/my-repo.git"),
            expected
        );
        assert_eq!(
            parse_repository(" https://github.com/owner/my-repo/ "),
            expected
        );
        assert_eq!(
            parse_repository("git@github.com:owner/my-repo.git"),
            expected
        );
    }

    #[test]
    fn rejects_other_addresses() {
        assert_eq!(parse_repository("https://gitlab.com/owner/repo"), None);
        assert_eq!(parse_repository("https://github.com/owner"), None);
        assert_eq!(parse_repository("https://github.com/owner/a/b"), None);
        assert_eq!(parse_repository("owner/repo"), None);
        assert_eq!(parse_repository(""), None);
    }

    #[test]
    fn an_invalid_address_is_not_sent_to_git() {
        let check = check_repository("not a url");
        assert!(!check.reachable);
        assert!(check.message.contains("not a GitHub"));
    }
}
