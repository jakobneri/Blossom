//! Kommandozeile. Bewusst ohne CLI-Crate: eine Handvoll Optionen rechtfertigt keine Abhängigkeit.

use std::path::PathBuf;

use anyhow::Context;
use blossom_service::{ClientKind, domain::Scope};

pub const USAGE: &str = "\
Usage:
  blossomd [--config <PATH>]                      Start the server
  blossomd [--config <PATH>] token create --name <NAME> [--kind agent|web|android] [--scopes <LIST>]
                                                  Create an API token (printed once)
  blossomd [--config <PATH>] snapshot <FILE>      Write a consistent copy of the database (VACUUM INTO)
  blossomd verify <FILE>                          Check a database file (integrity_check), no migration

Options:
  -c, --config <PATH>  TOML config file (default: built-in defaults)
  -V, --version        Print version
  -h, --help           Print help

Scopes (comma-separated): notes:read, notes:write, knowledge:read, knowledge:write, admin.
Default for tokens: all except admin.";

#[derive(Debug, PartialEq)]
pub enum Command {
    Serve,
    TokenCreate {
        name: String,
        kind: ClientKind,
        scopes: Vec<Scope>,
    },
    Snapshot {
        dest: PathBuf,
    },
    Verify {
        file: PathBuf,
    },
}

#[derive(Debug, PartialEq)]
pub struct Args {
    pub config: Option<PathBuf>,
    pub command: Command,
}

impl Args {
    /// `Ok(None)` heißt: Hilfe oder Version wurde ausgegeben, beenden.
    pub fn parse(args: impl Iterator<Item = String>) -> anyhow::Result<Option<Self>> {
        let mut config = None;
        let mut rest = Vec::new();
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-c" | "--config" => {
                    config = Some(args.next().context("--config needs a path")?.into());
                }
                "-V" | "--version" => {
                    println!("blossomd {}", env!("CARGO_PKG_VERSION"));
                    return Ok(None);
                }
                "-h" | "--help" => {
                    println!("{USAGE}");
                    return Ok(None);
                }
                other => match other.strip_prefix("--config=") {
                    Some(path) => config = Some(path.into()),
                    None => rest.push(arg),
                },
            }
        }
        let command = match rest.first().map(String::as_str) {
            None => Command::Serve,
            Some("token") if rest.get(1).map(String::as_str) == Some("create") => {
                parse_token_create(&rest[2..])?
            }
            Some("snapshot") if rest.len() == 2 => Command::Snapshot {
                dest: rest[1].clone().into(),
            },
            Some("verify") if rest.len() == 2 => Command::Verify {
                file: rest[1].clone().into(),
            },
            Some(other) => anyhow::bail!("unknown argument: {other}\n\n{USAGE}"),
        };
        Ok(Some(Self { config, command }))
    }
}

fn parse_token_create(args: &[String]) -> anyhow::Result<Command> {
    let mut name = None;
    let mut kind = ClientKind::Agent;
    let mut scopes = vec![
        Scope::NotesRead,
        Scope::NotesWrite,
        Scope::KnowledgeRead,
        Scope::KnowledgeWrite,
    ];
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |flag: &str| it.next().with_context(|| format!("{flag} needs a value"));
        match arg.as_str() {
            "--name" => name = Some(value("--name")?.clone()),
            "--kind" => {
                let v = value("--kind")?;
                kind = ClientKind::parse(v).with_context(|| format!("unknown kind {v}"))?;
            }
            "--scopes" => {
                scopes = value("--scopes")?
                    .split(',')
                    .map(|s| Scope::parse(s.trim()).with_context(|| format!("unknown scope {s}")))
                    .collect::<anyhow::Result<_>>()?;
            }
            other => anyhow::bail!("unknown argument: {other}\n\n{USAGE}"),
        }
    }
    Ok(Command::TokenCreate {
        name: name.context("token create needs --name")?,
        kind,
        scopes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> anyhow::Result<Option<Args>> {
        Args::parse(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn serve_with_config() {
        let a = parse(&["--config", "/etc/blossom/config.toml"])
            .unwrap()
            .unwrap();
        assert_eq!(a.config, Some("/etc/blossom/config.toml".into()));
        assert_eq!(a.command, Command::Serve);
        let a = parse(&["--config=/x.toml"]).unwrap().unwrap();
        assert_eq!(a.config, Some("/x.toml".into()));
        assert_eq!(parse(&[]).unwrap().unwrap().command, Command::Serve);
    }

    #[test]
    fn token_create() {
        let a = parse(&[
            "-c",
            "/x",
            "token",
            "create",
            "--name",
            "Claude Code",
            "--scopes",
            "notes:read, admin",
        ])
        .unwrap()
        .unwrap();
        assert_eq!(
            a.command,
            Command::TokenCreate {
                name: "Claude Code".into(),
                kind: ClientKind::Agent,
                scopes: vec![Scope::NotesRead, Scope::Admin],
            }
        );
        assert!(parse(&["token", "create"]).is_err());
        assert!(parse(&["token", "create", "--name", "x", "--scopes", "root"]).is_err());
        assert!(parse(&["token", "create", "--name", "x", "--kind", "robot"]).is_err());
    }

    #[test]
    fn rejects_unknown_and_missing_value() {
        assert!(parse(&["--bogus"]).is_err());
        assert!(parse(&["--config"]).is_err());
        assert!(parse(&["token"]).is_err());
        assert!(parse(&["snapshot"]).is_err());
        assert!(parse(&["verify"]).is_err());
        assert_eq!(
            parse(&["verify", "/tmp/s.db"]).unwrap().unwrap().command,
            Command::Verify {
                file: "/tmp/s.db".into()
            }
        );
        assert_eq!(
            parse(&["snapshot", "/tmp/s.db"]).unwrap().unwrap().command,
            Command::Snapshot {
                dest: "/tmp/s.db".into()
            }
        );
    }
}
