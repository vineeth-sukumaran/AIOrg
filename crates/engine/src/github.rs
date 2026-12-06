//! The GitHub repository that holds a product's baseline.
//!
//! The app helps the customer create or choose the repository and checks
//! that Git on this PC can reach it. It never handles a GitHub login
//! itself: creating happens on GitHub's own page in the customer's browser,
//! and signing in is done by Git.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{EngineError, Result};
use crate::tools::{process, tail};

/// How long a check may take. Long enough for the customer to complete the
/// sign-in window Git opens the first time.
const CHECK_TIMEOUT: Duration = Duration::from_secs(180);

/// GitHub's limit for a repository name.
const MAX_NAME: usize = 100;

/// First parts of a GitHub address that are pages, not account names.
const NOT_OWNERS: [&str; 12] = [
    "new",
    "login",
    "signup",
    "settings",
    "orgs",
    "organizations",
    "users",
    "repos",
    "dashboard",
    "explore",
    "topics",
    "marketplace",
];

fn valid_part(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Splits what the customer entered into owner and repository name.
///
/// Accepts the address as copied from the browser, with anything after the
/// repository name ignored (`https://github.com/owner/name/settings`), the
/// forms Git uses (`...name.git`, `git@github.com:owner/name.git`), and the
/// short form `owner/name`.
pub fn parse_repository(input: &str) -> Option<(String, String)> {
    let input = input.trim();
    let known_prefix = [
        "https://github.com/",
        "http://github.com/",
        "https://www.github.com/",
        "github.com/",
        "www.github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|p| input.strip_prefix(p));

    let rest = match known_prefix {
        Some(rest) => rest,
        // The short form: exactly `owner/name`, nothing that looks like
        // another website or a path on this PC.
        None if input.matches('/').count() == 1 && !input.contains(':') => input,
        None => return None,
    };

    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let mut parts = rest.split('/').filter(|p| !p.is_empty());
    let owner = parts.next()?;
    let name = parts.next()?;
    let name = name.strip_suffix(".git").unwrap_or(name);

    if !valid_part(owner) || !valid_part(name) || owner.contains('.') {
        return None;
    }
    if NOT_OWNERS.contains(&owner.to_ascii_lowercase().as_str()) {
        return None;
    }
    Some((owner.to_string(), name.to_string()))
}

/// The address in the one form the app stores:
/// `https://github.com/owner/name`.
pub fn canonical_address(input: &str) -> Option<String> {
    parse_repository(input).map(|(owner, name)| format!("https://github.com/{owner}/{name}"))
}

/// Turns a product name into a repository name GitHub accepts: letters,
/// digits, `.`, `-` and `_`, at most 100 characters.
pub fn repository_name(product: &str) -> String {
    let mut name = String::new();
    for c in product.trim().chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
            name.push(c);
        } else if !name.ends_with('-') {
            // Spaces and anything GitHub does not allow become one dash.
            name.push('-');
        }
    }
    let name = name.trim_matches(['-', '.']);
    name.chars().take(MAX_NAME).collect()
}

/// A link to GitHub's own page for creating a repository, filled in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewRepositoryLink {
    /// The repository name the page will show.
    pub name: String,
    pub url: String,
}

/// The link that opens GitHub's "new repository" page with the name filled
/// in, the customer's own account as owner, and visibility set to private.
/// The customer presses the button on GitHub; the app creates nothing.
/// Reference: GitHub Docs, "Creating a new repository from a URL query".
pub fn new_repository_link(product: &str) -> Result<NewRepositoryLink> {
    let name = repository_name(product);
    if name.is_empty() {
        return Err(EngineError::Rule(
            "give the product a name with letters or numbers first".into(),
        ));
    }
    Ok(NewRepositoryLink {
        url: format!("https://github.com/new?name={name}&owner=@me&visibility=private"),
        name,
    })
}

/// Whether Git is installed on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitInfo {
    pub installed: bool,
    pub version: Option<String>,
}

pub fn git_info() -> GitInfo {
    let Ok(git) = which::which("git") else {
        return GitInfo {
            installed: false,
            version: None,
        };
    };
    let version = process::run(
        &git,
        &["--version".to_string()],
        None,
        &[],
        None,
        Duration::from_secs(15),
    )
    .ok()
    .flatten()
    .map(|out| {
        out.stdout
            .trim()
            .trim_start_matches("git version ")
            .to_string()
    })
    .filter(|v| !v.is_empty());
    GitInfo {
        installed: true,
        version,
    }
}

/// Why a repository could not be reached, so the screen can offer the
/// right next step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckProblem {
    NotAnAddress,
    GitMissing,
    /// It does not exist, or the signed-in account may not see it. GitHub
    /// gives the same answer for both.
    NotFound,
    SignIn,
    Network,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositoryCheck {
    pub reachable: bool,
    pub message: String,
    /// The address in the form the app stores, when it could be read.
    pub address: Option<String>,
    /// True when the repository has nothing in it yet.
    pub empty: bool,
    pub problem: Option<CheckProblem>,
}

impl RepositoryCheck {
    fn failed(problem: CheckProblem, message: String, address: Option<String>) -> Self {
        RepositoryCheck {
            reachable: false,
            message,
            address,
            empty: false,
            problem: Some(problem),
        }
    }
}

/// Asks Git whether the repository can be reached with the sign-in saved on
/// this PC. Git may open its own sign-in window the first time.
pub fn check_repository(input: &str) -> RepositoryCheck {
    let Some((owner, name)) = parse_repository(input) else {
        return RepositoryCheck::failed(
            CheckProblem::NotAnAddress,
            "This is not the address of a GitHub repository. It looks like https://github.com/your-name/your-product.".to_string(),
            None,
        );
    };
    let address = format!("https://github.com/{owner}/{name}");
    let Ok(git) = which::which("git") else {
        return RepositoryCheck::failed(
            CheckProblem::GitMissing,
            "Git is not installed on this PC. OmniForge needs it to reach GitHub.".to_string(),
            Some(address),
        );
    };

    let args = vec!["ls-remote".to_string(), address.clone()];
    // Git has no terminal to ask in here. Its own sign-in window still works.
    let outcome = process::run(
        &git,
        &args,
        None,
        &[("GIT_TERMINAL_PROMPT", "0")],
        None,
        CHECK_TIMEOUT,
    );
    match outcome {
        Ok(Some(out)) if out.success() => {
            let empty = out.stdout.trim().is_empty();
            RepositoryCheck {
                reachable: true,
                message: if empty {
                    format!("Connected to {owner}/{name}. It is empty and ready.")
                } else {
                    format!("Connected to {owner}/{name}. It already has content.")
                },
                address: Some(address),
                empty,
                problem: None,
            }
        }
        Ok(Some(out)) => {
            let (problem, message) = explain_failure(&out.stderr, &owner, &name);
            RepositoryCheck::failed(problem, message, Some(address))
        }
        Ok(None) => RepositoryCheck::failed(
            CheckProblem::SignIn,
            "Git did not answer within three minutes. If a sign-in window is open, finish it and check again.".to_string(),
            Some(address),
        ),
        Err(e) => RepositoryCheck::failed(
            CheckProblem::Other,
            format!("Git could not be started: {e}"),
            Some(address),
        ),
    }
}

/// Turns Git's error output into a reason and a sentence for the customer.
pub(crate) fn explain_failure(stderr: &str, owner: &str, name: &str) -> (CheckProblem, String) {
    let text = stderr.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| text.contains(n));

    if has(&[
        "could not read username",
        "terminal prompts disabled",
        "authentication failed",
        "invalid username or",
        "logon failed",
        "permission denied",
    ]) {
        (
            CheckProblem::SignIn,
            "Git is not signed in to GitHub on this PC. Check again and complete the sign-in window that Git opens.".to_string(),
        )
    } else if has(&[
        "could not resolve host",
        "failed to connect",
        "connection timed out",
        "network is unreachable",
    ]) {
        (
            CheckProblem::Network,
            "GitHub could not be reached. Check the internet connection and try again.".to_string(),
        )
    } else if has(&["repository not found", "not found"]) {
        (
            CheckProblem::NotFound,
            format!(
                "GitHub does not show {owner}/{name} to the account Git is signed in with. Check the address, or create the repository first."
            ),
        )
    } else {
        (
            CheckProblem::Other,
            format!("Git could not reach this repository. {}", tail(stderr, 2)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(owner: &str, name: &str) -> Option<(String, String)> {
        Some((owner.to_string(), name.to_string()))
    }

    #[test]
    fn parses_the_common_address_forms() {
        let expected = parsed("owner", "my-repo");
        for input in [
            "https://github.com/owner/my-repo",
            "https://github.com/owner/my-repo.git",
            " https://github.com/owner/my-repo/ ",
            "git@github.com:owner/my-repo.git",
            "github.com/owner/my-repo",
            "owner/my-repo",
        ] {
            assert_eq!(parse_repository(input), expected, "{input}");
        }
    }

    #[test]
    fn ignores_what_follows_the_repository_in_a_copied_address() {
        let expected = parsed("owner", "my-repo");
        for input in [
            "https://github.com/owner/my-repo/settings",
            "https://github.com/owner/my-repo/tree/main/src",
            "https://github.com/owner/my-repo?tab=readme-ov-file",
            "https://github.com/owner/my-repo#readme",
        ] {
            assert_eq!(parse_repository(input), expected, "{input}");
        }
    }

    #[test]
    fn rejects_what_is_not_a_repository_address() {
        for input in [
            "https://gitlab.com/owner/repo",
            "https://github.com/owner",
            "https://github.com/new?name=my-product",
            "https://github.com/orgs/acme/repositories",
            "https://github.com/settings/profile",
            "owner/a/b",
            "C:/Users/me",
            "my product",
            "",
        ] {
            assert_eq!(parse_repository(input), None, "{input}");
        }
    }

    #[test]
    fn the_stored_address_has_one_form() {
        assert_eq!(
            canonical_address("git@github.com:owner/my-repo.git").as_deref(),
            Some("https://github.com/owner/my-repo")
        );
        assert_eq!(canonical_address("not an address"), None);
    }

    #[test]
    fn product_names_become_valid_repository_names() {
        assert_eq!(repository_name("Notes App"), "Notes-App");
        assert_eq!(repository_name("  my_product.v2  "), "my_product.v2");
        assert_eq!(repository_name("café & bar!"), "caf-bar");
        assert_eq!(repository_name("---"), "");
        assert_eq!(repository_name(&"x".repeat(300)).len(), 100);
    }

    #[test]
    fn the_creation_link_is_private_and_owned_by_the_customer() {
        let link = new_repository_link("Notes App").unwrap();
        assert_eq!(link.name, "Notes-App");
        assert_eq!(
            link.url,
            "https://github.com/new?name=Notes-App&owner=@me&visibility=private"
        );
        assert!(new_repository_link("  !! ").is_err());
    }

    #[test]
    fn an_invalid_address_is_not_sent_to_git() {
        let check = check_repository("not a url");
        assert!(!check.reachable);
        assert_eq!(check.problem, Some(CheckProblem::NotAnAddress));
        assert_eq!(check.address, None);
    }

    #[test]
    fn git_errors_are_explained_in_plain_words() {
        let explain = |stderr: &str| explain_failure(stderr, "owner", "name").0;
        assert_eq!(
            explain(
                "remote: Repository not found.\nfatal: repository 'https://github.com/owner/name/' not found"
            ),
            CheckProblem::NotFound
        );
        assert_eq!(
            explain(
                "fatal: could not read Username for 'https://github.com': terminal prompts disabled"
            ),
            CheckProblem::SignIn
        );
        assert_eq!(
            explain("fatal: Authentication failed for 'https://github.com/owner/name/'"),
            CheckProblem::SignIn
        );
        assert_eq!(
            explain(
                "fatal: unable to access 'https://github.com/owner/name/': Could not resolve host: github.com"
            ),
            CheckProblem::Network
        );
        let (problem, message) = explain_failure("fatal: something new", "owner", "name");
        assert_eq!(problem, CheckProblem::Other);
        assert!(message.contains("something new"));
    }

    #[test]
    fn git_is_reported_with_its_version_when_installed() {
        let info = git_info();
        assert_eq!(info.installed, which::which("git").is_ok());
        if let Some(version) = info.version {
            assert!(!version.starts_with("git version"));
        }
    }
}
