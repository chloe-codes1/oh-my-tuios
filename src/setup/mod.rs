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

#[derive(Debug, Args)]
struct Choose {
    /// The name agents use for you
    #[arg(long)]
    user: Option<String>,
    /// The language the boss uses with you
    #[arg(long)]
    language: Option<String>,
    /// The agents to set up
    #[arg(long, value_delimiter = ',')]
    agents: Vec<Agent>,
    /// The command omt spin starts
    #[arg(long)]
    agent_command: Option<String>,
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
    /// Show the changes and make none
    #[arg(long)]
    dry_run: bool,
}

fn timezone(name: &str) -> Result<String, String> {
    TimeZone::get(name).map(|_| name.to_owned()).map_err(|_| format!("unknown timezone {name}"))
}

#[derive(Debug, Args)]
pub(crate) struct UninstallOptions {
    /// Show the changes and make none
    #[arg(long)]
    dry_run: bool,
}

impl InstallOptions {
    pub(crate) fn run(self) -> Result<()> {
        install(self.modules, self.choose)
    }
}

fn install(modules: Vec<Module>, choose: Choose) -> Result<()> {
    let mut files = Files::load(choose.dry_run)?;
    let saved = Choices::load()?;
    let known = saved.modules.clone().unwrap_or_default();
    let mut modules = [modules, known].concat();
    if modules.is_empty() {
        modules = Module::DEFAULT.to_vec();
    }
    modules.sort_unstable();
    modules.dedup();
    let found = || Agent::ALL.into_iter().filter(|agent| agent.is_installed()).collect::<Vec<_>>();
    let agents = [Some(choose.agents), saved.agents.clone(), Some(found()), Some(vec![Agent::Claude])];
    let choices = Choices {
        user_name: choose.user.or_else(|| saved.user_name.clone()),
        language: choose.language.or_else(|| saved.language.clone()),
        timezone: choose.timezone.or_else(|| saved.timezone.clone()),
        agents: agents.into_iter().flatten().find(|agents| !agents.is_empty()),
        agent_command: choose.agent_command.or_else(|| saved.agent_command.clone()),
        workspace: choose.workspace.or_else(|| saved.workspace.clone()),
        digest_hour: choose.digest_hour.or(saved.digest_hour),
        modules: Some(modules.clone()),
    };
    let settings = Settings::resolve(choices.clone())?;
    if choices != saved {
        files.say("write", config::path().display());
        if !files.dry_run {
            let text = format!("{}\n", serde_json::to_string_pretty(&choices)?);
            files::replace(&config::path(), text.as_bytes())?;
        }
    }
    let mut installer = Installer { files: &mut files, settings: &settings };
    for module in &modules {
        println!("{}:", module.to_possible_value().map_or_else(String::new, |name| name.get_name().to_owned()));
        installer.install(*module)?;
    }
    installer.instructions(&modules)?;
    if modules.contains(&Module::Boss) && (choose.schedule || !files.manifest.jobs.is_empty()) {
        schedule::install(&mut files, &settings)?;
    }
    files.remove_stale()?;
    files.save()
}

impl UninstallOptions {
    pub(crate) fn run(&self) -> Result<()> {
        if !Files::manifest_path().is_file() {
            bail!("oh-my-tuios is not installed.");
        }
        let mut files = Files::load(self.dry_run)?;
        schedule::uninstall(&mut files);
        guards::uninstall(&mut files)?;
        files.remove_all()?;
        if !self.dry_run {
            std::fs::remove_file(Files::manifest_path())?;
        }
        println!(
            "Kept: your settings ({}), your ledger (~/.local/state/boss), installed programs and plugins, and the \
             tuios agent integration (tuios integration uninstall removes it).",
            config::path().display()
        );
        Ok(())
    }
}
