use std::{fs, io, path::PathBuf};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{
    agent::{omt, quoted},
    files::Files,
};
use crate::config::{self, Agent};

const ASK: [&str; 8] = [
    "Bash(git push:*)",
    "Bash(gh pr create:*)",
    "Bash(gh pr edit:*)",
    "Bash(gh pr merge:*)",
    "Bash(gh pr review:*)",
    "Bash(gh pr comment:*)",
    "Bash(gh issue create:*)",
    "Bash(gh issue comment:*)",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Guarded {
    created: bool,
    ask: Vec<String>,
    hook: Option<String>,
}

fn path() -> PathBuf {
    config::home().join(".claude/settings.json")
}

fn read() -> Result<Value> {
    let path = path();
    if !path.is_file() {
        return Ok(json!({}));
    }
    let settings: Value =
        serde_json::from_slice(&fs::read(&path)?).with_context(|| format!("reading {}", path.display()))?;
    ensure!(settings.is_object(), "{} must hold a JSON object", path.display());
    Ok(settings)
}

pub(super) fn install(files: &mut Files, agents: &[Agent]) -> Result<()> {
    if !agents.contains(&Agent::Claude) {
        println!("  skip: the guards are for Claude Code");
        return Ok(());
    }
    let current = read()?;
    let mut settings = current.clone();
    let earlier = files.manifest.guarded.clone();
    if let Some(earlier) = &earlier {
        earlier.remove_from(&mut settings);
    }
    let created = earlier.map_or_else(|| !path().exists(), |earlier| earlier.created);
    let hook = agents.contains(&Agent::Codex).then(omt).transpose()?;
    let hook = hook.map(|omt| format!("{} hook codex-guard", quoted(&omt)));
    let guarded = Guarded::add_to(&mut settings, hook, created).context("unexpected Claude Code settings")?;
    if settings == current {
        return Ok(());
    }
    files.say("add questions before publishing to", path().display());
    files.manifest.guarded = Some(guarded);
    files.save()?;
    files.edit(&path(), &pretty(&settings)?)
}

pub(super) fn uninstall(files: &mut Files) -> Result<()> {
    let Some(guarded) = files.manifest.guarded.take() else { return Ok(()) };
    let mut settings = read()?;
    guarded.remove_from(&mut settings);
    files.say("remove the questions before publishing from", path().display());
    if guarded.created && settings.as_object().is_some_and(Map::is_empty) {
        files.delete(&path())?;
    } else {
        files.edit(&path(), &pretty(&settings)?)?;
    }
    files.save()
}

fn pretty(settings: &Value) -> Result<String> {
    Ok(format!("{}\n", serde_json::to_string_pretty(settings)?))
}

impl Guarded {
    fn add_to(settings: &mut Value, hook: Option<String>, created: bool) -> Option<Self> {
        let asked = list(settings, "permissions", "ask")?;
        let missing = ASK.iter().filter(|rule| !asked.iter().any(|known| known == *rule));
        let ask: Vec<String> = missing.map(|rule| (*rule).to_owned()).collect();
        asked.extend(ask.iter().cloned().map(Value::String));
        let entries = list(settings, "hooks", "PreToolUse")?;
        let known = |command: &String| {
            let bash = entries.iter().filter(|entry| entry["matcher"] == "Bash");
            let mut hooks = bash.filter_map(|entry| entry["hooks"].as_array()).flatten();
            hooks.any(|hook| hook["command"] == **command)
        };
        let hook = hook.filter(|command| !known(command));
        if let Some(command) = &hook {
            let entry = json!({"matcher": "Bash", "hooks": [{"type": "command", "command": command}]});
            entries.push(entry);
        }
        Some(Self { created, ask, hook })
    }

    fn remove_from(&self, settings: &mut Value) {
        if let Some(asked) = settings["permissions"]["ask"].as_array_mut() {
            asked.retain(|rule| !self.ask.iter().any(|added| rule == added));
        }
        if let (Some(hook), Some(entries)) = (&self.hook, settings["hooks"]["PreToolUse"].as_array_mut()) {
            entries.retain_mut(|entry| {
                if entry["matcher"] != "Bash" {
                    return true;
                }
                let Some(hooks) = entry["hooks"].as_array_mut() else { return true };
                let before = hooks.len();
                hooks.retain(|known| known["command"] != **hook);
                hooks.len() == before || !hooks.is_empty()
            });
        }
        prune(settings, "permissions", "ask");
        prune(settings, "hooks", "PreToolUse");
    }
}

fn list<'json>(settings: &'json mut Value, section: &str, name: &str) -> Option<&'json mut Vec<Value>> {
    let section = settings.as_object_mut()?.entry(section).or_insert_with(|| json!({}));
    section.as_object_mut()?.entry(name).or_insert_with(|| json!([])).as_array_mut()
}

/// Indexing a missing key adds `null`, so this also clears those.
fn prune(settings: &mut Value, section: &str, name: &str) {
    let is_empty = |value: &Value| match value {
        Value::Null => true,
        Value::Array(items) => items.is_empty(),
        Value::Object(fields) => fields.is_empty(),
        _ => false,
    };
    let Some(settings) = settings.as_object_mut() else { return };
    if let Some(fields) = settings.get_mut(section).and_then(Value::as_object_mut)
        && fields.get(name).is_some_and(is_empty)
    {
        fields.shift_remove(name);
    }
    if settings.get(section).is_some_and(is_empty) {
        settings.shift_remove(section);
    }
}

pub(crate) fn codex_guard() -> Result<()> {
    let call: Value = serde_json::from_reader(io::stdin().lock())?;
    if starts_unreviewed_codex(call["tool_input"]["command"].as_str().unwrap_or_default()) {
        let reason = "Start Codex with automatic approval review: use the agent command 'codex --approve-for-me' \
                      in tuios start-agent.";
        let answer = json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny",
                                                   "permissionDecisionReason": reason}});
        println!("{answer}");
    }
    Ok(())
}

fn starts_unreviewed_codex(command: &str) -> bool {
    let words: Vec<&str> =
        command.split(|c: char| !(c.is_alphanumeric() || "_./-".contains(c))).filter(|word| !word.is_empty()).collect();
    let starts_agent =
        words.windows(2).any(|pair| pair[0].rsplit('/').next() == Some("tuios") && pair[1] == "start-agent");
    starts_agent && words.contains(&"codex") && !words.contains(&"--approve-for-me")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unreviewed_codex_start_is_denied() {
        for denied in [
            "tuios start-agent codex --name a",
            "cd x && /opt/homebrew/bin/tuios  start-agent -s work 'codex --model m'",
        ] {
            assert!(starts_unreviewed_codex(denied), "{denied}");
        }
        for allowed in [
            "tuios start-agent 'codex --approve-for-me' --name a",
            "tuios start-agent claude --name codex-review",
            "tuios start-agent claude --cwd ~/code/codex",
            "codex exec hi",
            "",
        ] {
            assert!(!starts_unreviewed_codex(allowed), "{allowed}");
        }
    }

    #[test]
    fn a_hook_that_was_there_before_stays() {
        let hook = "omt hook codex-guard";
        let before =
            json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"command": "mine"}, {"command": hook}]}]}});
        let mut settings = before.clone();
        Guarded::add_to(&mut settings, Some(hook.to_owned()), false).unwrap().remove_from(&mut settings);
        assert_eq!(settings, before);
    }

    #[test]
    fn the_same_hook_for_another_tool_does_not_count() {
        let hook = "omt hook codex-guard";
        let mut settings = json!({"hooks": {"PreToolUse": [{"matcher": "Read", "hooks": [{"command": hook}]}]}});
        let before = settings.clone();
        let added = Guarded::add_to(&mut settings, Some(hook.to_owned()), false).unwrap();
        assert_eq!(settings["hooks"]["PreToolUse"][1]["matcher"], "Bash");
        added.remove_from(&mut settings);
        assert_eq!(settings, before);
    }

    #[test]
    fn removing_the_guards_gives_back_the_same_settings() {
        for text in [
            r#"{"model":"x","permissions":{"allow":["Read"],"ask":["Bash(git push:*)"]},"hooks":{"Stop":[]}}"#,
            r#"{"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"mine"}]}]}}"#,
            "{}",
        ] {
            let before: Value = serde_json::from_str(text).unwrap();
            let mut settings = before.clone();
            let guarded = Guarded::add_to(&mut settings, Some("omt hook codex-guard".to_owned()), false).unwrap();
            assert_ne!(settings, before);
            guarded.remove_from(&mut settings);
            assert_eq!(settings.to_string(), before.to_string());
        }
    }
}
