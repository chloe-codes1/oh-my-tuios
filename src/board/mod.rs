mod app;
mod dashboard;
mod detail;
mod digest;
mod line;
mod screen;
mod text;
mod tree;
mod untracked;

#[cfg(test)]
mod tests;

use std::io::{self, IsTerminal};

use anyhow::Result;
use clap::Args;
use jiff::ZonedDateTime;

use crate::{
    config::Settings,
    ledger::{Request, Status, Store},
    time::{self, When},
    tuios::{self, Agent, LivePanes, Tuios},
};

pub(crate) use digest::digest;
pub(crate) use untracked::untracked;

#[derive(Debug, Args)]
pub(crate) struct Options {
    /// Only requests owned or worked on in this session
    #[arg(long)]
    session: Option<String>,
    /// Include finished requests
    #[arg(long)]
    all: bool,
}

#[derive(Debug, Default, Args)]
pub(crate) struct DigestOptions {
    /// Only requests owned or worked on in this session
    #[arg(long)]
    session: Option<String>,
}

struct Snapshot {
    requests: Vec<Request>,
    live: Option<LivePanes>,
    untracked: Vec<Agent>,
    now: ZonedDateTime,
}

impl Snapshot {
    fn take(store: &Store, tuios: &dyn Tuios, settings: &Settings, session: Option<&str>) -> Result<Self> {
        let mut requests = store.read()?.into_requests();
        let live = tuios::live_panes(tuios).ok();
        let mut untracked = live.as_ref().map(|live| untracked(&requests, live)).unwrap_or_default();
        if let Some(session) = session {
            untracked.retain(|agent| agent.session == session);
            requests.retain(|request| {
                request.session == session || request.workers.iter().any(|worker| worker.session == session)
            });
        }
        Ok(Self { requests, live, untracked, now: time::now(&settings.zone)? })
    }
}

pub(crate) fn show(options: &Options, settings: &Settings, store: &Store, tuios: &dyn Tuios) -> Result<()> {
    if !io::stdout().is_terminal() {
        let snapshot = Snapshot::take(store, tuios, settings, options.session.as_deref())?;
        println!("{}", tree::tree(&snapshot, options.all).join("\n"));
        return Ok(());
    }
    let view = dashboard::View { user: settings.user_name.to_lowercase(), history: options.all };
    screen::run(
        view,
        tuios,
        || Snapshot::take(store, tuios, settings, options.session.as_deref()),
        |place| untracked::register(place, store, tuios, settings),
    )
}

pub(crate) fn print_digest(
    options: &DigestOptions,
    settings: &Settings,
    store: &Store,
    tuios: &dyn Tuios,
) -> Result<()> {
    let snapshot = Snapshot::take(store, tuios, settings, options.session.as_deref())?;
    println!("{}", digest(&snapshot.requests, snapshot.live.as_ref(), &snapshot.untracked, &snapshot.now).join("\n"));
    Ok(())
}

/// Why a request needs attention, most urgent first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Signal {
    Decision,
    UnseenResult,
    Overdue,
    DueToday,
    FollowUp,
    LaterToday,
    AssignOwner,
    ReassignOwner,
}

impl Signal {
    fn label(self) -> &'static str {
        match self {
            Self::Decision => "Decision",
            Self::UnseenResult => "Unseen result",
            Self::Overdue => "Overdue",
            Self::DueToday => "Due today",
            Self::FollowUp => "Follow-up",
            Self::LaterToday => "Later today",
            Self::AssignOwner => "Assign owner",
            Self::ReassignOwner => "Reassign owner",
        }
    }
}

fn is_snoozed(request: &Request, now: &ZonedDateTime) -> bool {
    When::parse(&request.snoozed_until, now.time_zone()).is_ok_and(|until| !until.has_come(now))
}

fn signals(request: &Request, live: Option<&LivePanes>, now: &ZonedDateTime) -> Vec<Signal> {
    let mut found = Vec::new();
    if request.unseen().next().is_some() {
        found.push(Signal::UnseenResult);
    }
    if request.status == Status::Done || is_snoozed(request, now) {
        return found;
    }
    let waiting_on_me = request.status == Status::WaitingOnMe;
    let follow_up = When::parse(&request.follow_up, now.time_zone()).ok();
    let follow_up_due = follow_up.as_ref().is_some_and(|when| when.has_come(now));
    if waiting_on_me && (follow_up.is_none() || follow_up_due) {
        found.push(Signal::Decision);
    }
    if let Ok(due) = When::parse(&request.due, now.time_zone()) {
        if due.is_over(now) {
            found.push(Signal::Overdue);
        } else if due.date() == now.date() {
            found.push(Signal::DueToday);
        }
    }
    if follow_up_due {
        found.push(Signal::FollowUp);
    } else if !waiting_on_me && follow_up.is_some_and(|when| when.date() == now.date()) {
        found.push(Signal::LaterToday);
    }
    match (request.place(), live) {
        (None, _) => found.push(Signal::AssignOwner),
        (Some(place), Some(live)) if !live.contains_key(&place) => found.push(Signal::ReassignOwner),
        _ => {}
    }
    found.sort_unstable();
    found
}
