//! Baut einen Code-Graph aus einem GitHub-Repository (ADR 0019): flacher Klon mit `git`,
//! danach `graphify` (nur AST, ohne LLM). Beides sind externe Programme, kein Code von
//! Blossom; ohne Konfiguration (`[code]` in der Config) ist die Funktion aus.

use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use base64::Engine;

#[derive(Debug, thiserror::Error)]
pub enum RepoImportError {
    #[error(
        "invalid repository '{0}': expected https://github.com/<owner>/<repo> or <owner>/<repo>"
    )]
    InvalidRepo(String),
    #[error("{tool} not available: {source}")]
    ToolMissing {
        tool: &'static str,
        source: std::io::Error,
    },
    #[error("{tool} failed: {detail}")]
    ToolFailed { tool: &'static str, detail: String },
    #[error("{tool} timed out after {secs} s")]
    Timeout { tool: &'static str, secs: u64 },
    #[error("graphify wrote no graph.json")]
    NoGraph,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Ein gebauter Graph, bereit für `parse_code_graph`.
#[derive(Debug)]
pub struct RepoBuild {
    pub json: Vec<u8>,
    /// Kurzer Commit-Hash des geklonten Stands.
    pub commit: Option<String>,
    /// Kanonische Repo-URL (ohne Zugangsdaten).
    pub url: String,
    /// Repo-Name, Vorschlag für den Namen des Graphen.
    pub repo_name: String,
}

#[derive(Clone)]
pub struct RepoImporter {
    pub git_bin: String,
    pub graphify_bin: String,
    /// GitHub-Token für private Repositories (nie loggen).
    pub github_token: Option<String>,
    pub timeout: Duration,
}

impl std::fmt::Debug for RepoImporter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RepoImporter")
            .field("git_bin", &self.git_bin)
            .field("graphify_bin", &self.graphify_bin)
            .field("has_token", &self.github_token.is_some())
            .finish_non_exhaustive()
    }
}

/// Nur GitHub über https, nur sichere Zeichen: kein Argument- oder Host-Schmuggel.
pub fn parse_repo(input: &str) -> Result<(String, String), RepoImportError> {
    let bad = || RepoImportError::InvalidRepo(input.chars().take(100).collect());
    let s = input.trim().trim_end_matches('/');
    let s = s.strip_suffix(".git").unwrap_or(s);
    let path = s.strip_prefix("https://github.com/").unwrap_or(s);
    let (owner, repo) = path.split_once('/').ok_or_else(bad)?;
    let ok = |p: &str| {
        !p.is_empty()
            && p.len() <= 100
            && !p.starts_with(['.', '-'])
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    };
    if !ok(owner) || !ok(repo) {
        return Err(bad());
    }
    Ok((owner.to_owned(), repo.to_owned()))
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl RepoImporter {
    pub fn build(&self, repo: &str) -> Result<RepoBuild, RepoImportError> {
        let (owner, name) = parse_repo(repo)?;
        let url = format!("https://github.com/{owner}/{name}");
        let tmp = TempDir(std::env::temp_dir().join(format!(
            "blossom-repo-{}-{}",
            std::process::id(),
            blossom_domain::Id::new()
        )));
        let dir = tmp.0.join("repo");
        std::fs::create_dir_all(&tmp.0)?;

        let mut git = Command::new(&self.git_bin);
        git.args(["clone", "--depth", "1", "--quiet", "--", &url])
            .arg(&dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_LFS_SKIP_SMUDGE", "1");
        if let Some(token) = self.github_token.as_deref().filter(|t| !t.is_empty()) {
            // Per Umgebung statt Argument, damit das Token nicht in der Prozessliste steht.
            let basic =
                base64::engine::general_purpose::STANDARD.encode(format!("x-access-token:{token}"));
            git.env("GIT_CONFIG_COUNT", "1")
                .env("GIT_CONFIG_KEY_0", "http.https://github.com/.extraheader")
                .env(
                    "GIT_CONFIG_VALUE_0",
                    format!("AUTHORIZATION: basic {basic}"),
                );
        }
        run(git, "git", self.timeout)?;

        let commit = Command::new(&self.git_bin)
            .args(["-C"])
            .arg(&dir)
            .args(["rev-parse", "--short", "HEAD"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .filter(|s| !s.is_empty());

        let mut gf = Command::new(&self.graphify_bin);
        gf.arg(".")
            .current_dir(&dir)
            .env("GRAPHIFY_BACKEND", "none");
        run(gf, "graphify", self.timeout)?;

        let json = read_graph(&dir.join("graphify-out").join("graph.json"))?;
        Ok(RepoBuild {
            json,
            commit,
            url,
            repo_name: name,
        })
    }
}

fn read_graph(path: &Path) -> Result<Vec<u8>, RepoImportError> {
    std::fs::read(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            RepoImportError::NoGraph
        } else {
            e.into()
        }
    })
}

/// Startet das Programm, wartet höchstens `timeout` und sammelt nur das Ende von stderr.
fn run(mut cmd: Command, tool: &'static str, timeout: Duration) -> Result<(), RepoImportError> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| RepoImportError::ToolMissing { tool, source })?;
    let mut stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(s) = stderr.as_mut() {
            let _ = s.take(64 * 1024).read_to_end(&mut buf);
            let _ = std::io::copy(s, &mut std::io::sink());
        }
        buf
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break st;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(RepoImportError::Timeout {
                tool,
                secs: timeout.as_secs(),
            });
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let err = reader.join().unwrap_or_default();
    if status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&err);
    let detail: String = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("no output")
        .chars()
        .take(300)
        .collect();
    Err(RepoImportError::ToolFailed { tool, detail })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_repo_forms() {
        for s in [
            "jakobneri/50Hz",
            "https://github.com/jakobneri/50Hz",
            "https://github.com/jakobneri/50Hz.git/",
        ] {
            assert_eq!(parse_repo(s).unwrap(), ("jakobneri".into(), "50Hz".into()));
        }
    }

    #[test]
    fn rejects_other_hosts_and_tricks() {
        for s in [
            "https://evil.com/a/b",
            "http://github.com/a/b",
            "--upload-pack=x/y",
            "a/b/c",
            "a/..",
            "a/b c",
            "",
            "file:///etc",
        ] {
            assert!(parse_repo(s).is_err(), "{s}");
        }
    }

    #[test]
    fn missing_tool_is_reported() {
        let imp = RepoImporter {
            git_bin: "/nonexistent/git".into(),
            graphify_bin: "graphify".into(),
            github_token: None,
            timeout: Duration::from_secs(5),
        };
        assert!(matches!(
            imp.build("a/b"),
            Err(RepoImportError::ToolMissing { tool: "git", .. })
        ));
    }
}
