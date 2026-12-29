use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use clap::ValueEnum;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

pub(crate) const NAME: &str = "oh-my-tuios";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Agent {
    Claude,
    Codex,
    Opencode,
    Cursor,
    Copilot,
    Pi,
}

impl Agent {
    pub(crate) fn of(command: &str) -> Option<Self> {
        let program = command.split_whitespace().next()?;
        Self::value_variants().iter().copied().find(|agent| agent.program() == program)
    }

    pub(crate) fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Opencode => "opencode",
            Self::Cursor => "cursor-agent",
            Self::Copilot => "copilot",
            Self::Pi => "pi",
        }
    }

    /// The name tuios uses for this agent.
    pub(crate) fn harness(self) -> &'static str {
        match self {
            Self::Claude => "claude-code",
            other => other.program(),
        }
    }

    /// The names its process can have. Some agents are scripts that another program runs.
    pub(crate) fn processes(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &["claude"],
            Self::Codex => &["codex"],
            Self::Opencode => &["opencode", "node", "bun"],
            Self::Cursor => &["cursor-agent", "node"],
            Self::Copilot => &["copilot", "node"],
            Self::Pi => &["pi", "node", "bun"],
        }
    }

    fn command(self) -> &'static str {
        match self {
            Self::Codex => "codex --approve-for-me",
            other => other.program(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Module {
    /// Theme, layout and sidebar
    Look,
    /// tmux keys on ctrl+a with vim movement
    Keys,
    /// PATH, and no flicker when tuios starts in Warp
    Shell,
    /// tuios hooks and everyday skills for your agents
    Agents,
    /// The request ledger, delegation, board and digest
    Boss,
    /// Recommended plugins: superpowers, pstack, ponytail and Codex review
    Plugins,
    /// Working rules for your agents
    Rules,
    /// Claude Code asks before it publishes anything
    Guards,
}

impl Module {
    pub(crate) const DEFAULT: [Self; 5] = [Self::Look, Self::Keys, Self::Shell, Self::Agents, Self::Boss];
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choices {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) user_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) agents: Option<Vec<Agent>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) agent_command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) boss_command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) workspace: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) digest_hour: Option<i8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) schedule: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) pr_watch: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) modules: Option<Vec<Module>>,
}

impl Choices {
    pub(crate) fn load() -> Result<Self> {
        let path = path();
        if !path.is_file() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(&path)?;
        serde_json::from_str(&text).with_context(|| format!("invalid settings in {}", path.display()))
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Settings {
    pub(crate) user_name: String,
    pub(crate) language: String,
    pub(crate) zone: TimeZone,
    pub(crate) agents: Vec<Agent>,
    pub(crate) agent_command: String,
    pub(crate) boss_command: String,
    pub(crate) workspace: PathBuf,
    pub(crate) digest_hour: i8,
    pub(crate) pr_watch: bool,
    pub(crate) modules: Vec<Module>,
}

impl Settings {
    pub(crate) fn load() -> Result<Self> {
        Self::resolve(Choices::load()?)
    }

    pub(crate) fn resolve(choices: Choices) -> Result<Self> {
        let agents = choices.agents.filter(|agents| !agents.is_empty()).unwrap_or_else(|| vec![Agent::Claude]);
        let worker = if agents.contains(&Agent::Codex) { Agent::Codex } else { agents[0] };
        let boss = agents[0].program();
        let boss_command = choices.boss_command.filter(|command| command.split_whitespace().next() == Some(boss));
        let zone = match choices.timezone {
            Some(name) => TimeZone::get(&name).with_context(|| format!("unknown timezone {name}"))?,
            None => TimeZone::system(),
        };
        Ok(Self {
            user_name: choices.user_name.unwrap_or_else(|| "the user".to_owned()),
            language: choices.language.unwrap_or_else(|| "English".to_owned()),
            zone,
            agent_command: choices.agent_command.unwrap_or_else(|| worker.command().to_owned()),
            boss_command: boss_command.unwrap_or_else(|| boss.to_owned()),
            agents,
            workspace: expand_home(&choices.workspace.unwrap_or_else(|| "~".to_owned())),
            digest_hour: choices.digest_hour.unwrap_or(9),
            pr_watch: choices.pr_watch.unwrap_or_default(),
            modules: choices.modules.unwrap_or_default(),
        })
    }

    /// tuios gives a child no wider permissions than its parent. For a Claude boss that asks before every edit,
    /// it adds an option that some Codex versions reject.
    pub(crate) fn boss_limits_codex(&self) -> bool {
        let mut words = self.boss_command.split([' ', '=']).skip_while(|word| *word != "--permission-mode");
        self.agents[0] == Agent::Claude
            && self.agent_command.split_whitespace().next() == Some(Agent::Codex.program())
            && !matches!(words.nth(1), Some("acceptEdits" | "auto"))
    }

    /// Options the user set for this agent in `agent_command` still count.
    pub(crate) fn command_for(&self, agent: Agent) -> &str {
        let configured = self.agent_command.split_whitespace().next() == Some(agent.program());
        if configured { &self.agent_command } else { agent.command() }
    }
}

/// Claude asks before it reads outside its workspace, and `--add-dir` would let it change the files too.
/// `omt prime` only reads.
pub(crate) fn read_rule(command: &str, brief: Option<&Path>) -> Option<String> {
    let is_claude = Agent::of(command) == Some(Agent::Claude);
    let brief = brief.map(|path| format!(",Read(/{})", path.display())).unwrap_or_default();
    is_claude.then(|| format!("--allowedTools=Read(/{}/**),Bash(omt prime *){brief}", folder().display()))
}

pub(crate) fn home() -> PathBuf {
    env::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

pub(crate) fn folder() -> PathBuf {
    home().join(".config").join(NAME)
}

pub(crate) fn state_folder() -> PathBuf {
    home().join(".local/state").join(NAME)
}

pub(crate) fn path() -> PathBuf {
    match env::var("BOSS_CONFIG") {
        Ok(path) if !path.is_empty() => expand_home(&path),
        _ => folder().join("config.json"),
    }
}

pub(crate) fn expand_home(path: &str) -> PathBuf {
    match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => home().join(rest.trim_start_matches('/')),
        _ => PathBuf::from(path),
    }
}

pub(crate) fn boss() -> (String, String) {
    let name = |variable| env::var(variable).ok().filter(|name| !name.is_empty()).unwrap_or_else(|| "boss".to_owned());
    (name("BOSS_SESSION"), name("BOSS_PANE"))
}
