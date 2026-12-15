use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use anyhow::Result;

use crate::{config, config::Agent, tuios};

impl Agent {
    pub(super) const ALL: [Self; 2] = [Self::Claude, Self::Codex];

    pub(super) fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    pub(super) fn rules(self) -> PathBuf {
        config::home().join(match self {
            Self::Claude => ".claude/CLAUDE.md",
            Self::Codex => ".codex/AGENTS.md",
        })
    }

    pub(super) fn skills(self) -> PathBuf {
        config::home().join(match self {
            Self::Claude => ".claude/skills",
            Self::Codex => ".agents/skills",
        })
    }

    /// The name tuios uses for its hooks, which is also the name of the Homebrew cask.
    pub(super) fn package(self) -> &'static str {
        match self {
            Self::Claude => "claude-code",
            Self::Codex => "codex",
        }
    }

    pub(super) fn login(self) -> &'static str {
        match self {
            Self::Claude => "claude auth login",
            Self::Codex => "codex login",
        }
    }

    pub(super) fn is_logged_in(self) -> bool {
        match self {
            Self::Claude => run("claude", &["auth", "status"]),
            Self::Codex => run("codex", &["login", "status"]),
        }
        .is_ok()
    }

    pub(super) fn is_installed(self) -> bool {
        find(self.program()).is_some()
    }
}

pub(super) fn run(program: &str, args: &[&str]) -> Result<String> {
    let mut command = Command::new(program);
    command.args(args);
    tuios::output(command, Some(Duration::from_secs(120)))
}

pub(super) fn find(program: &str) -> Option<PathBuf> {
    let folders = env::var_os("PATH")?;
    env::split_paths(&folders).map(|folder| folder.join(program)).find(|path| path.is_file())
}

/// The path that stays the same when Homebrew updates omt.
pub(super) fn omt() -> Result<PathBuf> {
    let current = env::current_exe()?;
    let same = |path: &Path| path.canonicalize().ok() == current.canonicalize().ok();
    Ok(find("omt").filter(|path| same(path)).unwrap_or(current))
}
