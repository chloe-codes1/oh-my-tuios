use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    path::Path,
    process::Command,
};

use anyhow::{Result, bail};
use clap::ValueEnum;

use super::{
    Choose, SetupOptions,
    agent::{Package, find, run},
    choices, install, save,
};
use crate::{
    config::{self, Agent, Choices, Module, Settings},
    tuios::{self, Tuios},
};

const HOMEBREW: &str =
    r#"/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)""#;
const FONT: &str = "font-jetbrains-mono-nerd-font";
const TUTORIAL: &str = "https://github.com/chloe-codes1/oh-my-tuios/blob/main/docs/tutorial.md";

struct Guide {
    yes: bool,
    dry_run: bool,
}

impl Guide {
    fn asks(&self) -> bool {
        !(self.yes || self.dry_run)
    }

    fn ask(&self, question: &str, default: &str) -> Result<String> {
        if !self.asks() {
            return Ok(default.to_owned());
        }
        print!("{question} [{default}] ");
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        let answer = answer.trim();
        Ok(if answer.is_empty() { default.to_owned() } else { answer.to_owned() })
    }

    fn confirm(&self, question: &str, default: bool) -> Result<bool> {
        let answer = self.ask(question, if default { "Y/n" } else { "y/N" })?;
        Ok(match answer.to_lowercase().as_str() {
            "y" | "yes" => true,
            "n" | "no" => false,
            _ => default,
        })
    }

    fn run(&self, command: &[&str]) -> Result<()> {
        println!("  $ {}", command.join(" "));
        // Homebrew would ask again what the person has just answered.
        let mut program = Command::new(command[0]);
        program.args(&command[1..]).env("HOMEBREW_NO_ASK", "1");
        if !self.dry_run && !program.status()?.success() {
            bail!("That command failed. Fix it, then run omt setup again. It remembers your answers.");
        }
        Ok(())
    }
}

pub(crate) fn setup(mut options: SetupOptions) -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("omt setup supports macOS. On Linux, install tuios yourself, then run omt install.");
    }
    let guide = Guide { yes: options.yes, dry_run: options.choose.dry_run };
    if guide.asks() && !io::stdin().is_terminal() {
        bail!("omt setup asks questions. Run it in a terminal, or pass --yes.");
    }
    println!("oh-my-tuios setup. You can stop at any time and run it again.\n");
    let saved = Choices::load()?;
    let settings = Settings::resolve(saved.clone())?;
    let choose = &mut options.choose;
    if choose.user.is_none() {
        choose.user = Some(guide.ask("What should agents call you?", &settings.user_name)?);
    }
    if choose.language.is_none() {
        choose.language = Some(guide.ask("Which language should the boss use with you?", &settings.language)?);
    }
    if choose.agents.is_empty() {
        let names = |agents: &[Agent]| agents.iter().map(|agent| agent.name()).collect::<Vec<_>>().join(", ");
        let default = names(&Agent::choose(&[], saved.agents.as_deref()));
        let all = names(Agent::value_variants());
        let question = format!("Which agents do you use? The first one runs the boss. ({all})");
        while choose.agents.is_empty() {
            let answer = guide.ask(&question, &default)?;
            let chosen = answer.split([',', ' ']).filter(|name| !name.is_empty());
            match chosen.map(|name| Agent::from_str(name, true).map_err(|_| name)).collect() {
                Ok(agents) => choose.agents = agents,
                Err(name) => println!("Unknown agent {name}. Choose from {all}."),
            }
        }
    }
    if choose.agent_command.is_none() {
        let settings = Settings::resolve(Choices { agents: Some(choose.agents.clone()), ..saved.clone() })?;
        let answer = guide.ask("Which agent does the work? A name or a full command", &settings.agent_command)?;
        if answer != settings.agent_command {
            let command = Agent::from_str(&answer, true).map(|agent| settings.command_for(agent).to_owned());
            choose.agent_command = Some(command.unwrap_or(answer));
        }
    }
    let settings = Settings::resolve(choices(&[], choose, &saved))?;
    if settings.boss_limits_codex()
        && guide.confirm("Let the boss edit files without asking? It needs this to open Codex for you", false)?
    {
        choose.boss_command = Some("claude --permission-mode acceptEdits".to_owned());
    }
    let uses = |agent| options.choose.agents.contains(&agent);
    let claude = uses(Agent::Claude);
    // Someone who set this up before has already said no to a module they do not have.
    let first_time = saved.modules.is_none();
    let mut modules = saved.modules.clone().unwrap_or_else(|| Module::DEFAULT.to_vec());
    for (module, question, default, fits) in [
        (
            Module::Plugins,
            "Add the plugins pstack, ponytail, superpowers and Codex review?",
            true,
            claude || uses(Agent::Codex),
        ),
        (Module::Rules, "Add short working rules to your agents' instructions?", false, true),
        (Module::Guards, "Make Claude Code ask before it pushes, opens a PR or comments?", false, claude),
    ] {
        if fits && !modules.contains(&module) && guide.confirm(question, default && first_time)? {
            modules.push(module);
        }
    }
    let schedule = options.choose.schedule
        || guide.confirm("Run a morning digest and a check every five minutes?", saved.schedule.unwrap_or(true))?;
    let choose = Choose { schedule, ..options.choose };
    if !choose.dry_run {
        save(&Choices { schedule: Some(schedule), ..choices(&modules, &choose, &saved) })?;
    }
    programs(&guide, &choose.agents)?;
    println!("\nFiles");
    let agents = choose.agents.clone();
    install(modules, &choose)?;
    next_steps(&agents);
    Ok(())
}

fn programs(guide: &Guide, agents: &[Agent]) -> Result<()> {
    explain_hidden_homebrew()?;
    if find("brew").is_none() {
        if !guide.confirm("Homebrew is missing. Install it with its official script?", true)? {
            bail!("Homebrew is needed. See https://brew.sh");
        }
        guide.run(&["/bin/bash", "-c", HOMEBREW])?;
        explain_hidden_homebrew()?;
    }
    if find("tuios").is_none() && guide.confirm("Install tuios?", true)? {
        guide.run(&["brew", "install", "tuios"])?;
    }
    if run("brew", &["list", "--cask", FONT]).is_err()
        && guide.confirm("Install a font with icons (JetBrainsMono Nerd Font)?", true)?
    {
        guide.run(&["brew", "install", "--cask", FONT])?;
    }
    for agent in agents.iter().filter(|agent| !agent.is_installed()) {
        if guide.confirm(&format!("Install {}?", agent.program()), true)? {
            match agent.package() {
                Package::Cask(name) => guide.run(&["brew", "install", "--cask", name])?,
                Package::Formula(name) => guide.run(&["brew", "install", name])?,
            }
        }
    }
    Ok(())
}

/// A shell that started before Homebrew was installed does not have it on PATH yet.
fn explain_hidden_homebrew() -> Result<()> {
    const BREW: &str = "/opt/homebrew/bin/brew";
    if find("brew").is_none() && Path::new(BREW).exists() {
        bail!("Homebrew is not on PATH yet. Run eval \"$({BREW} shellenv)\" and then omt setup again.");
    }
    Ok(())
}

fn next_steps(agents: &[Agent]) {
    let logins = agents
        .iter()
        .filter(|agent| agent.is_logged_in() != Some(true))
        .map(|agent| format!("Log in, if you have not yet: {}", agent.login()));
    let mut steps: Vec<String> = logins.collect();
    steps.push("Choose JetBrainsMono Nerd Font Mono as your terminal font (Ghostty needs no change).".to_owned());
    steps.push("Open a new terminal, then run: omt boss".to_owned());
    if agents.contains(&Agent::Codex) {
        steps.push("Approve the tuios hooks when Codex asks.".to_owned());
    }
    steps.push("Check everything with: omt doctor".to_owned());
    println!("\nYour turn");
    for (index, step) in steps.iter().enumerate() {
        println!("  {}. {step}", index + 1);
    }
    println!("\nFirst five minutes: {TUTORIAL}");
}

pub(crate) fn open_boss(settings: &Settings, tuios: &dyn Tuios) -> Result<()> {
    let (session, name) = config::boss();
    let flow = config::folder().join("boss-flow.md");
    if fs::metadata(&flow).is_err() {
        bail!("The boss is not installed. Run omt install boss");
    }
    let agent = settings.boss_command.as_str();
    let windows = tuios::windows(tuios, &session).unwrap_or_default();
    match windows.iter().find(|window| window.custom_name == name) {
        Some(boss) if boss.has_agent() => {}
        Some(_) => println!("The pane {session}/{name} exists but no agent runs in it. Start {agent} there."),
        None => {
            let prompt = format!("You are the boss. Read {}, then say in one line that you are ready.", flow.display());
            let workspace = settings.workspace.display().to_string();
            let rule = config::read_rule(agent, None);
            let mut args =
                vec!["start-agent", agent, "-s", &session, "--name", &name, "--cwd", &workspace, "--prompt", &prompt];
            if let Some(rule) = &rule {
                args.extend(["--", rule]);
            }
            match tuios.run(&args) {
                Ok(answer) => println!("{}", answer.trim()),
                Err(error) => {
                    println!("{error:#}");
                    println!("{agent} may be waiting for you, for example to trust the folder. Open the session.");
                }
            }
        }
    }
    if !windows.iter().any(|window| window.custom_name == "board") {
        let omt = env::current_exe()?.display().to_string();
        let args = ["new-window", "-s", &session, "--workspace", "2", "--no-focus", "board", "--", &omt, "board"];
        match tuios.run(&args) {
            Ok(_) => println!("Opened the request board in tab 2."),
            Err(error) => println!("{error:#}"),
        }
    }
    if io::stdin().is_terminal() && io::stdout().is_terminal() && env::var_os("TUIOS_PANE_ID").is_none() {
        return tuios::attach(&session);
    }
    println!("Open it with: tuios attach {session}");
    Ok(())
}
