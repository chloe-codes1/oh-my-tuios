//! `omt`: set up tuios for working with coding agents, and keep track of what you asked them.

mod board;
mod config;
mod ledger;
mod lock;
mod notify;
mod prime;
mod pulls;
mod reap;
mod request;
mod setup;
mod spin;
mod time;
mod tuios;

use std::time::Duration;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::{config::Settings, ledger::Store, tuios::Cli as Tuios};

#[derive(Debug, Parser)]
#[command(name = "omt", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Set up everything, from a new Mac to a running boss
    Setup(setup::SetupOptions),
    /// Install or update modules, without installing programs
    Install(setup::InstallOptions),
    /// Undo what install changed
    Uninstall(setup::UninstallOptions),
    /// Check the setup and say how to fix it
    Doctor,
    /// Open the boss session and its request board
    Boss,
    /// Read and write the request ledger
    Request {
        #[command(subcommand)]
        action: request::Action,
    },
    /// Show every request and who works on it
    Board(board::Options),
    /// Print what needs you today
    Digest(board::DigestOptions),
    /// Mail the boss what is due
    Notify(notify::Options),
    /// Print what an agent needs to begin: its rules and where things stand
    Prime(prime::Options),
    /// Give a request to an agent in its own pane
    Spin(spin::Options),
    /// Report the panes of finished requests, or close them
    Reap(reap::Options),
    #[command(hide = true)]
    Hook {
        #[command(subcommand)]
        hook: Hook,
    },
    #[command(hide = true)]
    Relay {
        #[command(subcommand)]
        relay: Relay,
    },
}

#[derive(Debug, Subcommand)]
enum Hook {
    CodexGuard,
}

#[derive(Debug, Subcommand)]
enum Relay {
    Handoff(spin::Handoff),
    Capture(reap::CaptureRelay),
}

fn main() -> Result<()> {
    let within = |seconds| Tuios::with_timeout(Duration::from_secs(seconds));
    let store = Store::from_env();
    match Cli::parse().command {
        Command::Setup(options) => setup::setup(options),
        Command::Install(options) => options.run(),
        Command::Uninstall(options) => options.run(),
        Command::Doctor => setup::doctor(&Settings::load()?),
        Command::Boss => setup::open_boss(&Settings::load()?, &Tuios::new()),
        Command::Request { action } => request::run(action, &store, &Settings::load()?.zone, &within(30)),
        Command::Board(options) => board::show(&options, &Settings::load()?, &store, &within(5)),
        Command::Digest(options) => board::print_digest(&options, &Settings::load()?, &store, &within(5)),
        Command::Notify(options) => notify::run(&options, &Settings::load()?, &store, &within(30)),
        Command::Prime(options) => prime::run(&options, &Settings::load()?, &store, &within(5)),
        Command::Spin(options) => spin::run(&options, &Settings::load()?, &store, &Tuios::new()),
        Command::Reap(options) => reap::run(&options, &Settings::load()?, &store, &within(30)),
        Command::Hook { hook: Hook::CodexGuard } => setup::codex_guard(),
        Command::Relay { relay: Relay::Handoff(relay) } => relay.run(&Settings::load()?, &Tuios::new()),
        Command::Relay { relay: Relay::Capture(relay) } => relay.run(&Settings::load()?, &Tuios::new()),
    }
}
