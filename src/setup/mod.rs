mod agent;
mod doctor;
mod files;
mod guards;
mod guide;
mod modules;
mod plugins;
mod schedule;

use anyhow::{Result, bail};
use clap::{Args, ValueEnum};
use jiff::tz::TimeZone;

pub(crate) use self::{
    doctor::doctor,
    guards::codex_guard,
    guide::{open_boss, setup},
};
use self::{files::Files, modules::Installer};
use crate::config::{self, Agent, Choices, Module, Settings};

#[derive(Debug, Args)]
pub(crate) struct SetupOptions {
    /// Accept every default
    #[arg(long)]
    yes: bool,
    #[command(flatten)]
    choose: Choose,
}

#[derive(Debug, Args)]
pub(crate) struct InstallOptions {
    /// The modules to add. Without any: look, keys, shell, agents and boss, or the ones you have
    modules: Vec<Module>,
    #[command(flatten)]
    choose: Choose,
}

#[derive(Debug, Default, Args)]
struct Choose {
    /// The name agents use for you
    #[arg(long)]
    user: Option<String>,
    /// The language the boss uses with you
    #[arg(long)]
    language: Option<String>,
    /// The agents to set up. The first one runs the boss
    #[arg(long, value_delimiter = ',')]
    agents: Vec<Agent>,
    /// The command omt spin starts
    #[arg(long)]
    agent_command: Option<String>,
    /// The command omt boss starts, for example 'claude --permission-mode acceptEdits'
    #[arg(long)]
    boss_command: Option<String>,
    /// An IANA name such as Asia/Seoul
    #[arg(long, value_parser = timezone)]
    timezone: Option<String>,
    /// The folder new sessions open in
    #[arg(long)]
    workspace: Option<String>,
    /// The hour of the morning digest, 0 to 23
    #[arg(long, value_parser = clap::value_parser!(i8).range(0..24))]
    digest_hour: Option<i8>,
    /// Run the digest and the pane report (macOS)
    #[arg(long)]
    schedule: bool,
    /// Tell the boss when a pull request on GitHub needs you. Needs gh and the schedule
    #[arg(long)]
    pr_watch: bool,
    /// Show the changes and make none
    #[arg(long)]
    dry_run: bool,
}

fn name(module: Module) -> String {
    module.to_possible_value().map_or_else(String::new, |value| value.get_name().to_owned())
}

fn timezone(name: &str) -> Result<String, String> {
    TimeZone::get(name).map(|_| name.to_owned()).map_err(|_| format!("unknown timezone {name}"))
}

#[derive(Debug, Args)]
pub(crate) struct UninstallOptions {
    /// The modules to remove. Without any: everything
    modules: Vec<Module>,
    /// Show the changes and make none
    #[arg(long)]
    dry_run: bool,
}

impl InstallOptions {
    pub(crate) fn run(self) -> Result<()> {
        install(self.modules, &self.choose)
    }
}

fn choices(modules: &[Module], choose: &Choose, saved: &Choices) -> Choices {
    fn or<T: Clone>(chosen: Option<&T>, saved: Option<&T>) -> Option<T> {
        chosen.or(saved).cloned()
    }
    Choices {
        user_name: or(choose.user.as_ref(), saved.user_name.as_ref()),
        language: or(choose.language.as_ref(), saved.language.as_ref()),
        timezone: or(choose.timezone.as_ref(), saved.timezone.as_ref()),
        agents: Some(Agent::choose(&choose.agents, saved.agents.as_deref())),
        agent_command: or(choose.agent_command.as_ref(), saved.agent_command.as_ref()),
        boss_command: or(choose.boss_command.as_ref(), saved.boss_command.as_ref()),
        workspace: or(choose.workspace.as_ref(), saved.workspace.as_ref()),
        digest_hour: choose.digest_hour.or(saved.digest_hour),
        schedule: choose.schedule.then_some(true).or(saved.schedule),
        pr_watch: choose.pr_watch.then_some(true).or(saved.pr_watch),
        modules: Some(modules.to_vec()),
    }
}

fn save(choices: &Choices) -> Result<()> {
    files::replace(&config::path(), format!("{}\n", serde_json::to_string_pretty(choices)?).as_bytes())
}

fn install(modules: Vec<Module>, choose: &Choose) -> Result<()> {
    let saved = Choices::load()?;
    let mut modules = [modules, saved.modules.clone().unwrap_or_default()].concat();
    if modules.is_empty() {
        modules = Module::DEFAULT.to_vec();
    }
    converge(Files::load(choose.dry_run)?, modules, choose, &saved)
}

/// Makes the files match exactly these modules.
fn converge(mut files: Files, mut modules: Vec<Module>, choose: &Choose, saved: &Choices) -> Result<()> {
    modules.sort_unstable();
    modules.dedup();
    let choices = choices(&modules, choose, saved);
    let settings = Settings::resolve(choices.clone())?;
    if choices != *saved {
        files.say("write", config::path().display());
        if !files.dry_run {
            save(&choices)?;
        }
    }
    let mut installer = Installer { files: &mut files, settings: &settings };
    for module in &modules {
        if !installer.files.only_remove {
            println!("{}:", name(*module));
        }
        installer.install(*module)?;
    }
    installer.instructions(&modules)?;
    if modules.contains(&Module::Boss) && (choose.schedule || !files.manifest.jobs.is_empty()) {
        schedule::install(&mut files, &settings)?;
    }
    if !modules.contains(&Module::Boss) {
        schedule::uninstall(&mut files);
    }
    if !modules.contains(&Module::Guards) {
        guards::uninstall(&mut files)?;
    }
    files.remove_stale()?;
    files.save()
}

impl UninstallOptions {
    pub(crate) fn run(&self) -> Result<()> {
        if !Files::manifest_path().is_file() {
            bail!("oh-my-tuios is not installed.");
        }
        if !self.modules.is_empty() {
            let saved = Choices::load()?;
            let mut kept = saved.modules.clone().unwrap_or_default();
            if let Some(missing) = self.modules.iter().find(|module| !kept.contains(module)) {
                bail!("{} is not installed.", name(*missing));
            }
            kept.retain(|module| !self.modules.contains(module));
            if !kept.is_empty() {
                let mut files = Files::load(self.dry_run)?;
                files.only_remove = true;
                return converge(files, kept, &Choose { dry_run: self.dry_run, ..Choose::default() }, &saved);
            }
        }
        let mut files = Files::load(self.dry_run)?;
        schedule::uninstall(&mut files);
        guards::uninstall(&mut files)?;
        files.remove_all()?;
        files.delete(&Files::manifest_path())?;
        println!(
            "Kept: your settings ({}), your ledger (~/.local/state/boss), installed programs and plugins, and the \
             tuios agent integration (tuios integration uninstall removes it).",
            config::path().display()
        );
        Ok(())
    }
}
