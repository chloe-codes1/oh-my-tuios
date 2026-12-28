use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use anyhow::Result;
use clap::ValueEnum;

use crate::{
    config::{self, Agent},
    tuios,
};

pub(super) enum Package {
    Cask(&'static str),
    Formula(&'static str),
}

impl Agent {
    /// The agents the user asked for, or else the saved ones, or else the installed ones.
    pub(super) fn choose(asked: &[Self], saved: Option<&[Self]>) -> Vec<Self> {
        let installed: Vec<_> = Self::value_variants().iter().copied().filter(|agent| agent.is_installed()).collect();
        let choices = [asked, saved.unwrap_or_default(), &installed, &[Self::Claude]];
        let mut agents = Vec::new();
        for agent in choices.into_iter().find(|agents| !agents.is_empty()).unwrap_or_default() {
            if !agents.contains(agent) {
                agents.push(*agent);
            }
        }
        agents
    }

    pub(super) fn name(self) -> String {
        self.to_possible_value().map_or_else(String::new, |value| value.get_name().to_owned())
    }

    pub(super) fn folder(self) -> PathBuf {
        config::home().join(match self {
            Self::Claude => ".claude",
            Self::Codex => ".codex",
            Self::Opencode => ".config/opencode",
            Self::Cursor => ".cursor",
            Self::Copilot => ".copilot",
            Self::Pi => ".pi/agent",
        })
    }

    /// Cursor has no file for instructions that apply everywhere.
    fn own_rules(self) -> Option<PathBuf> {
        let name = match self {
            Self::Claude => "CLAUDE.md",
            Self::Codex | Self::Opencode | Self::Pi => "AGENTS.md",
            Self::Copilot => "copilot-instructions.md",
            Self::Cursor => return None,
        };
        Some(self.folder().join(name))
    }

    /// `OpenCode` stops reading the Claude instructions once it has a file of its own, so it gets one only
    /// when there are none.
    pub(super) fn rules(self, agents: &[Self]) -> Option<PathBuf> {
        let own = self.own_rules()?;
        if self == Self::Opencode && !own.exists() {
            return Self::Claude
                .own_rules()
                .filter(|claude| claude.exists() || agents.contains(&Self::Claude))
                .or(Some(own));
        }
        Some(own)
    }

    pub(super) fn skills(self) -> PathBuf {
        config::home().join(if self == Self::Claude { ".claude/skills" } else { ".agents/skills" })
    }

    pub(super) fn package(self) -> Package {
        match self {
            Self::Claude => Package::Cask("claude-code"),
            Self::Codex => Package::Cask("codex"),
            Self::Cursor => Package::Cask("cursor-cli"),
            Self::Copilot => Package::Cask("copilot-cli"),
            Self::Opencode => Package::Formula("opencode"),
            Self::Pi => Package::Formula("pi-coding-agent"),
        }
    }

    pub(super) fn login(self) -> &'static str {
        match self {
            Self::Claude => "claude, then answer its first questions",
            Self::Codex => "codex login",
            Self::Cursor => "cursor-agent login",
            Self::Copilot => "copilot login",
            Self::Opencode => "opencode, then /connect",
            Self::Pi => "pi, then /login",
        }
    }

    /// `None` for an agent that has no command to check it.
    pub(super) fn is_logged_in(self) -> Option<bool> {
        match self {
            Self::Claude => Some(run("claude", &["auth", "status"]).is_ok()),
            Self::Codex => Some(run("codex", &["login", "status"]).is_ok()),
            // cursor-agent exits with 0 either way.
            Self::Cursor => {
                Some(run("cursor-agent", &["status"]).is_ok_and(|status| !status.contains("Not logged in")))
            }
            Self::Opencode | Self::Copilot | Self::Pi => None,
        }
    }

    pub(super) fn is_installed(self) -> bool {
        find(self.program()).is_some()
    }
}

pub(super) const TIMEOUT: Duration = Duration::from_secs(120);

pub(super) fn run(program: &str, args: &[&str]) -> Result<String> {
    let mut command = Command::new(program);
    command.args(args);
    tuios::output(command, Some(TIMEOUT))
}

/// The path as one word for a shell.
pub(super) fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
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
