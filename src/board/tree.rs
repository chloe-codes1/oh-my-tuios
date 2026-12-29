use super::{Snapshot, signals, text::clean, untracked::label};
use crate::{
    config,
    ledger::{PaneId, Place, Status, short},
    tuios::LivePanes,
};

pub(super) fn tree(snapshot: &Snapshot, history: bool) -> Vec<String> {
    let live = snapshot.live.as_ref();
    let (session, name) = config::boss();
    let boss = live
        .and_then(|live| live.iter().find(|(place, agent)| place.session == session && agent.name == name))
        .map_or_else(|| PaneId::new(name.as_str()), |(place, _)| place.pane.clone());
    let mut lines = vec![format!("Boss{}", location(&session, Some(&boss), live))];
    for request in &snapshot.requests {
        let done = request.status == Status::Done;
        if done && !history && signals(request, live, &snapshot.now).is_empty() {
            continue;
        }
        let result = request.latest().map_or("", |report| report.summary.as_str());
        let progress = if done || request.next_action.is_empty() { result } else { &request.next_action };
        let progress = if progress.is_empty() { String::new() } else { format!(" | {}", clean(progress)) };
        lines.push(format!(
            "  {} {} ({}){}{progress}",
            short(&request.id),
            clean(&request.ask),
            request.status,
            location(&request.session, request.pane.as_ref(), live)
        ));
        lines.extend(request.workers.iter().map(|worker| {
            let location = location(&worker.session, worker.pane.as_ref(), live);
            format!("    {} | {}{location}", clean(&worker.name), clean(&worker.progress))
        }));
    }
    lines.extend(snapshot.untracked.iter().map(|agent| {
        format!("  Not in the ledger: {}{}", label(agent), location(&agent.session, Some(&agent.window_id), live))
    }));
    lines
}

fn location(session: &str, pane: Option<&PaneId>, live: Option<&LivePanes>) -> String {
    let Some(pane) = pane else {
        return if session.is_empty() { String::new() } else { format!(" [{}]", clean(session)) };
    };
    let agent = live.and_then(|live| live.get(&Place { session: session.to_owned(), pane: pane.clone() }));
    let state = match (live, agent) {
        (None, _) => "unknown",
        (Some(_), None) => "missing",
        (_, Some(agent)) if agent.state.is_empty() => "live",
        (_, Some(agent)) => &agent.state,
    };
    let name = agent.map_or("", |agent| agent.name.as_str());
    let name = if name.is_empty() || name == pane.as_str() { String::new() } else { format!(" {}", clean(name)) };
    format!(" [{}/{}{name}, {}]", clean(session), pane.short(), clean(state))
}
