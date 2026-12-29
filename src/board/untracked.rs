use std::path::Path;

use anyhow::{Context, Result};

use super::text::clean;
use crate::{
    config::{self, Settings},
    ledger::{Place, Request, Store},
    request::{self, Action},
    tuios::{self, Agent, LivePanes, Tuios},
};

/// Agents that work on no request. A helper is left out, because it answers to the agent that opened it.
pub(crate) fn untracked(requests: &[Request], live: &LivePanes) -> Vec<Agent> {
    let known: Vec<_> = requests.iter().flat_map(Request::places).map(|place| place.pane).collect();
    let (session, name) = config::boss();
    let is_boss =
        |agent: &Agent| agent.session == session && (agent.name == name || agent.window_id.as_str() == name.as_str());
    let is_helper = |agent: &Agent| live.keys().any(|place| place.pane.as_str() == agent.parent.window);
    let mut agents: Vec<Agent> = live
        .values()
        .filter(|agent| !agent.harness_id.is_empty() && !matches!(agent.state.as_str(), "" | "none"))
        .filter(|agent| !known.contains(&agent.window_id) && !is_boss(agent) && !is_helper(agent))
        .cloned()
        .collect();
    agents.sort_by_key(|agent| (agent.session.clone(), label(agent), agent.window_id.clone()));
    agents
}

pub(super) fn label(agent: &Agent) -> String {
    let folder = Path::new(&agent.cwd).file_name().and_then(|name| name.to_str()).unwrap_or_default();
    let name = [agent.name.as_str(), folder].into_iter().map(clean).find(|name| !name.is_empty());
    name.unwrap_or_else(|| agent.window_id.short().to_owned())
}

/// Returns what to tell the user.
pub(super) fn register(place: &Place, store: &Store, tuios: &dyn Tuios, settings: &Settings) -> Result<String> {
    let agents = untracked(&store.read()?.into_requests(), &tuios::live_panes(tuios)?);
    let agent = agents.iter().find(|agent| agent.session == place.session && agent.window_id == place.pane);
    let agent = agent.context("That pane is closed or already in the ledger")?;
    let label = label(agent);
    let mut action = Action::add(format!("Work that already ran in {}/{label}", clean(&agent.session)));
    if let Action::Add { title, requester, next_action, session, pane, .. } = &mut action {
        *title = Some(label.clone());
        requester.clone_from(&settings.user_name);
        "Read the pane, then record its goal and next step".clone_into(next_action);
        *session = Some(place.session.clone());
        *pane = Some(place.pane.clone());
    }
    let id = request::register(action, store, &settings.zone)?;
    Ok(format!("Registered {label} as {id}"))
}
