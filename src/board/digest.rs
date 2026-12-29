use jiff::ZonedDateTime;

use super::{Signal, signals, text::clean, untracked::label};
use crate::{
    ledger::{Request, Status, short},
    tuios::{Agent, LivePanes},
};

pub(crate) fn digest(
    requests: &[Request],
    live: Option<&LivePanes>,
    untracked: &[Agent],
    now: &ZonedDateTime,
) -> Vec<String> {
    let open: Vec<&Request> = requests.iter().filter(|request| request.status != Status::Done).collect();
    let mut lines = vec![format!("Open requests: {}", open.len())];
    if live.is_none() && open.iter().any(|request| request.place().is_some()) {
        lines.push("Owner liveness unknown (tuios unavailable)".to_owned());
    }
    let mut items: Vec<(Signal, String)> = requests
        .iter()
        .filter_map(|request| {
            let found = signals(request, live, now);
            let labels: Vec<&str> = found.iter().map(|signal| signal.label()).collect();
            let text = format!("{} | {} | {}", labels.join(", "), short(&request.id), details(request, &found));
            Some((*found.first()?, text))
        })
        .collect();
    items.sort_by_key(|(signal, _)| *signal);
    lines.extend(items.into_iter().map(|(_, text)| text));
    if !untracked.is_empty() {
        let names: Vec<String> =
            untracked.iter().map(|agent| format!("{}/{}", clean(&agent.session), label(agent))).collect();
        lines.push(format!("Not in the ledger: {} | Register: press a on the board, or /adopt", names.join(", ")));
    }
    lines
}

fn details(request: &Request, found: &[Signal]) -> String {
    let has = |signals: &[Signal]| signals.iter().any(|signal| found.contains(signal));
    let mut parts = vec![request.ask.clone()];
    parts.extend(request.unseen().map(|result| result.summary.clone()));
    if request.status != Status::Done {
        for (label, value) in [("next", &request.next_action), ("actor", &request.actor)] {
            if !value.is_empty() {
                parts.push(format!("{label}: {value}"));
            }
        }
    }
    if has(&[Signal::Overdue, Signal::DueToday]) {
        parts.push(format!("due {}", request.due));
    }
    if has(&[Signal::FollowUp, Signal::LaterToday]) {
        parts.push(format!("follow-up {}", request.follow_up));
    }
    parts.iter().map(|part| clean(part)).collect::<Vec<_>>().join(" | ")
}
