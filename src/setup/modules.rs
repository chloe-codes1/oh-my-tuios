use std::{collections::BTreeSet, env, fs, path::PathBuf};

use anyhow::Result;

use super::{
    agent::{TIMEOUT, find, omt, quoted, run},
    files::{Existing, Files, Place, root_lines, without_block},
    guards, plugins,
};
use crate::{
    config::{self, Agent, Module, Settings},
    tuios::{Cli, Tuios},
};

type Skill = (&'static str, &'static str);

macro_rules! skill {
    ($module:literal, $name:literal) => {
        ($name, include_str!(concat!("../../assets/", $module, "/skills/", $name, "/SKILL.md")))
    };
}

const AGENT_SKILLS: [Skill; 4] = [
    skill!("agents", "capture"),
    skill!("agents", "handoff"),
    skill!("agents", "review-change"),
    skill!("agents", "tuios-doctor"),
];
const BOSS_SKILLS: [Skill; 4] =
    [skill!("boss", "adopt"), skill!("boss", "done"), skill!("boss", "here"), skill!("boss", "spin")];
const BOSS_RULES: &str = "\
## tuios boss flow

- In the tuios session `boss`, in the pane named `boss`, you are the boss. Run `omt prime boss` before your first reply, and again after your conversation is compacted. If it fails, read `{{CONFIG}}/boss-flow.md`.
- When your first prompt gives you a request ID such as `R-001`, run `omt prime R-001` first, and again after your conversation is compacted. If it says that your pane is not registered, stop.
- Otherwise, ignore this section.
";

pub(super) fn tuios_folder() -> PathBuf {
    match env::var_os("XDG_CONFIG_HOME").filter(|folder| !folder.is_empty()) {
        Some(folder) => PathBuf::from(folder).join("tuios"),
        None if cfg!(target_os = "macos") => config::home().join("Library/Application Support/tuios"),
        None => config::home().join(".config/tuios"),
    }
}

pub(super) fn tuios_settings(name: &str) -> PathBuf {
    tuios_folder().join(format!("config.d/50-oh-my-tuios-{name}.toml"))
}

pub(super) struct Installer<'run> {
    pub(super) files: &'run mut Files,
    pub(super) settings: &'run Settings,
}

impl Installer<'_> {
    pub(super) fn install(&mut self, module: Module) -> Result<()> {
        match module {
            Module::Look => {
                let theme = tuios_folder().join("themes/one-dark-green.json");
                self.files.write(&theme, include_bytes!("../../assets/look/one-dark-green.json"), Existing::Replace)?;
                self.tuios("look", include_str!("../../assets/look/tuios.toml"))
            }
            Module::Keys => self.tuios("keys", include_str!("../../assets/keys/tuios.toml")),
            Module::Shell => {
                let script = config::folder().join("oh-my-tuios.zsh");
                self.files.write(&script, include_bytes!("../../assets/shell/oh-my-tuios.zsh"), Existing::Replace)?;
                let script = quoted(&script);
                let line = format!("[ -f {script} ] && source {script}");
                self.files.block(&config::home().join(".zshrc"), &line, Place::Bottom)
            }
            Module::Agents => {
                self.skills(&AGENT_SKILLS)?;
                if self.files.only_remove {
                    self.files.keep(&config::home().join(".codex/config.toml"));
                    return Ok(());
                }
                self.integrations()?;
                if self.settings.agents.contains(&Agent::Codex) { self.codex() } else { Ok(()) }
            }
            Module::Boss => {
                for (name, text) in [
                    ("boss-flow.md", include_str!("../../assets/boss/boss-flow.md")),
                    ("boss-reference.md", include_str!("../../assets/boss/boss-reference.md")),
                    ("task-brief.md", include_str!("../../assets/boss/task-brief.md")),
                ] {
                    let text = self.render(text)?;
                    self.files.write(&config::folder().join(name), text.as_bytes(), Existing::Replace)?;
                }
                self.skills(&BOSS_SKILLS)?;
                self.tuios("boss", include_str!("../../assets/boss/tuios.toml"))
            }
            Module::Plugins | Module::Guards if self.files.only_remove => {
                self.files.keep(&plugins::ponytail_settings());
                Ok(())
            }
            Module::Plugins => plugins::install(self.files, &self.settings.agents),
            Module::Rules => Ok(()),
            Module::Guards => guards::install(self.files, &self.settings.agents),
        }
    }

    /// Two modules add to the same instructions file, so one block holds both sections.
    pub(super) fn instructions(&mut self, modules: &[Module]) -> Result<()> {
        let mut sections = Vec::new();
        if modules.contains(&Module::Boss) {
            sections.push(self.render(BOSS_RULES)?);
        }
        if modules.contains(&Module::Rules) {
            sections.push(self.render(include_str!("../../assets/rules/rules.md"))?);
        }
        if sections.is_empty() {
            return Ok(());
        }
        println!("instructions:");
        let mut paths = Vec::new();
        for agent in &self.settings.agents {
            match agent.rules(&self.settings.agents) {
                Some(path) if paths.contains(&path) => {}
                Some(path) => paths.push(path),
                None => println!("  skip {}: it has no file for your own instructions", agent.name()),
            }
        }
        for path in paths {
            self.files.block(&path, &sections.join("\n"), Place::Bottom)?;
        }
        Ok(())
    }

    fn render(&self, text: &str) -> Result<String> {
        Ok(text
            .replace("{{USER}}", &self.settings.user_name)
            .replace("{{LANGUAGE}}", &self.settings.language)
            .replace("{{CONFIG}}", &config::folder().display().to_string())
            .replace("{{OMT}}", &omt()?.display().to_string()))
    }

    /// tuios reads `config.d` only when `config.toml` exists.
    fn tuios(&mut self, name: &str, text: &str) -> Result<()> {
        self.files
            .seed(&tuios_folder().join("config.toml"), b"# Your own tuios settings. They win over config.d.\n")?;
        let text = self.render(text)?;
        self.files.write(&tuios_settings(name), text.as_bytes(), Existing::Replace).map(drop)
    }

    fn skills(&mut self, skills: &[Skill]) -> Result<()> {
        for folder in self.skill_folders() {
            for (name, text) in skills {
                let path = folder.join(name).join("SKILL.md");
                let text = self.render(text)?;
                self.files.write(&path, text.as_bytes(), Existing::Keep)?;
            }
        }
        Ok(())
    }

    /// Skills of the user with the name of one of ours.
    pub(super) fn hidden_skills(&self) -> Result<Vec<PathBuf>> {
        let mut hidden = Vec::new();
        for (module, skills) in [(Module::Agents, &AGENT_SKILLS), (Module::Boss, &BOSS_SKILLS)] {
            if !self.settings.modules.contains(&module) {
                continue;
            }
            for folder in self.skill_folders() {
                for (name, text) in skills {
                    let path = folder.join(name).join("SKILL.md");
                    let ours = self.render(text)?;
                    if !self.files.installed(&path) && fs::read_to_string(&path).is_ok_and(|text| text != ours) {
                        hidden.push(path);
                    }
                }
            }
        }
        Ok(hidden)
    }

    fn skill_folders(&self) -> BTreeSet<PathBuf> {
        self.settings.agents.iter().map(|agent| agent.skills()).collect()
    }

    fn integrations(&self) -> Result<()> {
        for agent in &self.settings.agents {
            let name = agent.harness();
            if find("tuios").is_none() || !agent.is_installed() {
                println!("  skip the {name} integration: tuios or {} is not installed yet", agent.program());
                continue;
            }
            // tuios refuses an agent that has never run, because its folder is missing.
            self.files.folder(&agent.folder())?;
            self.files.say("run", format!("tuios integration install {name}"));
            if !self.files.dry_run
                && let Err(error) = Cli::with_timeout(TIMEOUT).run(&["integration", "install", name])
            {
                eprintln!("  warning: {error:#}");
            }
        }
        Ok(())
    }

    /// Two Codex start screens keep tuios from seeing a ready prompt.
    fn codex(&mut self) -> Result<()> {
        let path = config::home().join(".codex/config.toml");
        let text = if path.is_file() { fs::read_to_string(&path)? } else { String::new() };
        let own = without_block(&path, &text).unwrap_or(text);
        let chosen = root_lines(&own).any(|line| line.trim_start().starts_with("check_for_update_on_startup"));
        if !chosen {
            self.files.block(&path, "check_for_update_on_startup = false", Place::Top)?;
        }
        let features = run("codex", &["features", "list"]).unwrap_or_default();
        let starts_daemon = features.lines().any(|line| {
            let mut words = line.split_whitespace();
            words.next() == Some("daemon_auto_start") && words.next_back() == Some("true")
        });
        if starts_daemon {
            self.files.say("run", "codex features disable daemon_auto_start");
            if !self.files.dry_run {
                run("codex", &["features", "disable", "daemon_auto_start"])?;
            }
        }
        Ok(())
    }
}
