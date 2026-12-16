use std::{fs, path::PathBuf};

use anyhow::Result;
use serde_json::Value;

use super::{agent::run, files::Files};
use crate::config::{self, Agent};

struct Plugin {
    id: &'static str,
    source: &'static str,
    agents: &'static [Agent],
}

const BOTH: [Agent; 2] = [Agent::Claude, Agent::Codex];

const PLUGINS: [Plugin; 4] = [
    Plugin { id: "pstack@cursor-plugins", source: "cursor/plugins", agents: &BOTH },
    Plugin { id: "ponytail@ponytail", source: "DietrichGebert/ponytail", agents: &BOTH },
    Plugin { id: "superpowers@claude-plugins-official", source: "anthropics/claude-plugins-official", agents: &BOTH },
    Plugin { id: "codex@openai-codex", source: "openai/codex-plugin-cc", agents: &[Agent::Claude] },
];

pub(super) fn ponytail_settings() -> PathBuf {
    config::home().join(".config/ponytail/config.json")
}

/// A plugin that cannot be installed must not stop the rest of the setup.
pub(super) fn install(files: &mut Files, agents: &[Agent]) -> Result<()> {
    files.seed(&ponytail_settings(), b"{\n  \"defaultMode\": \"lite\"\n}\n")?;
    for agent in agents {
        if !BOTH.contains(agent) {
            println!("  skip {}: add its plugins yourself", agent.name());
            continue;
        }
        let installed = installed(*agent);
        for plugin in PLUGINS.iter().filter(|plugin| plugin.agents.contains(agent)) {
            if installed.iter().any(|id| id == plugin.id) {
                continue;
            }
            files.say("add", format!("{} to {}", plugin.id, agent.program()));
            if files.dry_run {
                continue;
            }
            if let Err(error) = add(*agent, plugin) {
                eprintln!("  warning: {} was not added to {}: {error:#}", plugin.id, agent.program());
            }
        }
    }
    Ok(())
}

fn add(agent: Agent, plugin: &Plugin) -> Result<()> {
    // Adding a marketplace twice fails, and the next command shows whether it is really there.
    run(agent.program(), &["plugin", "marketplace", "add", plugin.source]).ok();
    let verb = if agent == Agent::Claude { "install" } else { "add" };
    run(agent.program(), &["plugin", verb, plugin.id]).map(drop)
}

fn installed(agent: Agent) -> Vec<String> {
    match agent {
        Agent::Claude => {
            let text = fs::read(config::home().join(".claude/settings.json")).unwrap_or_default();
            let settings: Value = serde_json::from_slice(&text).unwrap_or_default();
            settings["enabledPlugins"].as_object().into_iter().flatten().map(|(id, _)| id.clone()).collect()
        }
        Agent::Codex => {
            let text = fs::read_to_string(config::home().join(".codex/config.toml")).unwrap_or_default();
            let names = text.lines().filter_map(|line| line.trim().strip_prefix("[plugins.\"")?.strip_suffix("\"]"));
            names.map(ToOwned::to_owned).collect()
        }
        _ => Vec::new(),
    }
}
