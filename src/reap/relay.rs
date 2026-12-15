use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;
use serde_json::json;

use super::{Keep, Rule, log, own_program, runs_in, window};
use crate::{
    config::{self, Settings},
    ledger::{Change, PaneId, Place, Store},
    request::{self, Action, pane_id},
    time,
    tuios::{self, Tuios},
};

#[derive(Debug, Args)]
pub(crate) struct CaptureRelay {
    ledger: PathBuf,
    session: String,
    #[arg(value_parser = pane_id)]
    pane: PaneId,
    hours: u32,
}

fn relay_name(pane: &PaneId) -> String {
    format!("capture-{}", pane.short())
}

/// Saving findings can take minutes, so a temporary pane asks for it.
pub(super) fn launch(tuios: &dyn Tuios, store: &Store, place: &Place, hours: u32) -> Result<()> {
    let ledger = store.path().canonicalize()?;
    let args = ["new-window", "-s", &place.session, "--no-focus", "--print-id", &relay_name(&place.pane), "--"];
    let ledger = ledger.to_str().context("the path of the ledger must be UTF-8")?;
    let relay = [&own_program()?, "relay", "capture", ledger, &place.session, place.pane.as_str(), &hours.to_string()];
    tuios.run(&[&args[..], &relay[..]].concat()).map(drop)
}

impl CaptureRelay {
    pub(crate) fn run(&self, settings: &Settings, tuios: &dyn Tuios) -> Result<()> {
        let relay = tuios::own_relay(tuios, &self.session, &relay_name(&self.pane), &self.pane)?;
        let asked = self.ask(settings, tuios);
        tuios.run(&["close-window", "-s", &self.session, relay.as_str()]).ok();
        asked
    }

    fn ask(&self, settings: &Settings, tuios: &dyn Tuios) -> Result<()> {
        let place = Place { session: self.session.clone(), pane: self.pane.clone() };
        let Some(window) = window(tuios, &place)? else { return Ok(()) };
        let agents = tuios::agents(tuios, &self.session)?;
        let Some(agent) = agents.iter().find(|agent| agent.window_id == self.pane) else { return Ok(()) };
        let now = time::now(&settings.zone)?.timestamp().as_second();
        let rests = Rule { now, hours: self.hours, keep: &Keep::load()? }.at_rest(agent).is_some();
        if window.focused || !rests || !runs_in(agent, &window) {
            return Ok(());
        }
        let claim = Action::CapturePrompt { session: self.session.clone(), pane: self.pane.clone() };
        let (_, change) = request::execute(claim, &Store::new(&self.ledger), &settings.zone)?;
        let Some(Change::CapturePrompt { targets, .. }) = change else { return Ok(()) };
        let commands: Vec<String> =
            targets.iter().map(|(id, result)| format!("omt request capture {id} --result {result}")).collect();
        let prompt = format!(
            "Before this pane is closed, save any non-obvious findings, decisions or lessons from your work. Use your \
             capture skill if you have one, otherwise the project's memory or notes. Keep secrets and customer data out \
             of capture files and ledger notes. Record an outcome for each command below. Append --captured with the \
             path you saved to, or --skipped with a one-line reason. Use the ledger at {} (set BOSS_LEDGER). Run each \
             command separately, then reply done.\n{}",
            self.ledger.display(),
            commands.join("\n")
        );
        let args = ["ask-agent", "-s", &self.session, "-w", self.pane.as_str(), "--ready-timeout", "30000"];
        let sent = tuios.run(&[&args[..], &["--timeout", "600000", "--lines", "1", "--", &prompt]].concat());
        if let Err(error) = sent {
            let ids: Vec<_> = targets.keys().collect();
            let record = json!({"session": self.session, "window": self.pane, "request_ids": ids,
                                "status": "capture-handoff-unconfirmed", "error": format!("{error:#}")});
            log(&config::state_folder(), &record)?;
        }
        Ok(())
    }
}
