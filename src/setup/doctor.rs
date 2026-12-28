use std::{env, time::Duration};

use anyhow::{Result, bail};

use super::{
    agent::{find, run},
    files::Files,
    modules::{Installer, tuios_settings},
    schedule,
};
use crate::{
    config::{self, Agent, Module, Settings},
    tuios::{self, Cli},
};

#[derive(Default)]
struct Report {
    failures: usize,
}

impl Report {
    fn require(&mut self, passed: bool, good: &str, bad: &str) {
        self.failures += usize::from(!passed);
        println!("{}", if passed { format!("ok    {good}") } else { format!("FAIL  {bad}") });
    }
}

fn suggest(passed: bool, good: &str, bad: &str) {
    println!("{}", if passed { format!("ok    {good}") } else { format!("warn  {bad}") });
}

pub(crate) fn doctor(settings: &Settings) -> Result<()> {
    let mut report = Report::default();
    if settings.modules.is_empty() {
        println!("Nothing is installed yet. Run omt setup");
    }
    report.require(find("tuios").is_some(), "tuios is installed", "tuios is missing. Run brew install tuios");
    let hooks_path = env::var_os("PATH").unwrap_or_default();
    let reachable = env::split_paths(&hooks_path).any(|folder| folder.join("omt").is_file());
    report.require(reachable, "omt is on PATH", "omt is not on PATH, so agents cannot run it. Open a new terminal");
    for (module, name) in [(Module::Look, "look"), (Module::Keys, "keys"), (Module::Boss, "boss")] {
        if settings.modules.contains(&module) {
            report.require(
                tuios_settings(name).is_file(),
                &format!("tuios settings for {name} are in place"),
                &format!("tuios settings for {name} are missing. Run omt install"),
            );
        }
    }
    for agent in &settings.agents {
        let program = agent.program();
        let installed = agent.is_installed();
        report.require(installed, &format!("{program} is installed"), &format!("{program} is missing. Run omt setup"));
        if let Some(logged_in) = installed.then(|| agent.is_logged_in()).flatten() {
            report.require(
                logged_in,
                &format!("{program} is logged in"),
                &format!("{program} is not logged in. Run {}", agent.login()),
            );
        }
    }
    if settings.boss_limits_codex() && Agent::Codex.is_installed() {
        suggest(
            run("codex", &["--ask-for-approval", "untrusted", "--version"]).is_ok(),
            "The boss can open Codex",
            "The boss cannot open Codex: it asks before every edit, and this Codex version has no mode that narrow. \
             To let it edit without asking, run omt install --boss-command 'claude --permission-mode acceptEdits', \
             close the boss pane and run omt boss",
        );
    }
    for path in (Installer { files: &mut Files::load(true)?, settings }).hidden_skills()? {
        println!(
            "warn  Your own skill {} has the name of one of ours. Rename it, then run omt install",
            path.display()
        );
    }
    if settings.modules.contains(&Module::Boss) {
        boss(settings.agents[0]);
    }
    if settings.pr_watch {
        suggest(
            run("gh", &["auth", "status"]).is_ok(),
            "gh can look for pull requests",
            "gh is missing or not logged in, so nobody watches your pull requests. \
             Run brew install gh, then gh auth login",
        );
    }
    if report.failures > 0 {
        bail!("{} of the checks failed", report.failures);
    }
    Ok(())
}

fn boss(agent: Agent) {
    let (session, name) = config::boss();
    match tuios::windows(&Cli::with_timeout(Duration::from_secs(30)), &session) {
        Err(error) => println!("warn  Could not check the boss pane: {error}. If tuios is not running, run omt boss"),
        Ok(windows) => {
            let boss = windows.iter().find(|window| window.custom_name == name);
            suggest(boss.is_some(), "The boss pane exists", "No boss pane. Run omt boss");
            if let Some(boss) = boss {
                suggest(
                    boss.has_agent(),
                    "An agent runs in the boss pane",
                    &format!("No agent runs in the boss pane. Start {} there", agent.program()),
                );
            }
        }
    }
    if cfg!(target_os = "macos") {
        suggest(
            schedule::all_loaded(),
            "The schedule is loaded",
            "No schedule. Run omt install --schedule for a morning digest",
        );
    }
}
