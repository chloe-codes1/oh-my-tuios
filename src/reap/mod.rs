mod relay;
#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, HashSet},
    env, fs,
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use clap::{Args, ValueEnum};
use jiff::ZonedDateTime;
use rustix::process::{Pid, test_kill_process};
use serde::Serialize;

pub(crate) use self::relay::CaptureRelay;
use crate::{
    config::{self, Settings},
    ledger::{self, CaptureStatus, Ledger, PaneId, Place, ReportId, RequestId, Store},
    lock, time,
    tuios::{self, Agent, Tuios, Window},
};

const MINIMUM_HOURS: u32 = 12;

#[derive(Debug, Args)]
pub(crate) struct Options {
    /// How long a pane must have been at rest
    #[arg(long, default_value_t = MINIMUM_HOURS, value_parser = clap::value_parser!(u32).range(i64::from(MINIMUM_HOURS)..))]
    hours: u32,
    /// Close the panes. Without it, only report them
    #[arg(long)]
    close: bool,
    /// Look only at the panes of this acknowledged request, however recent
    #[arg(long)]
    request: Option<RequestId>,
}

type FirstSeen = BTreeMap<PaneId, i64>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Status {
    AgentExited,
    PaneNotReady,
    CapturePending,
    WouldRequestCapture,
    CaptureRequested,
    WouldClose,
    Closing,
    Closed,
    CloseFailed,
}

#[derive(Debug, Clone, Serialize)]
struct Record {
    at: String,
    mode: &'static str,
    session: String,
    window: PaneId,
    name: String,
    reason: String,
    request_ids: Vec<RequestId>,
    harness: Option<String>,
    agent_session_id: Option<String>,
    cwd: String,
    status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

struct Candidate {
    place: Place,
    name: String,
    cwd: String,
    reason: Option<String>,
    agent: Option<Agent>,
}

pub(crate) fn run(options: &Options, settings: &Settings, store: &Store, tuios: &dyn Tuios) -> Result<()> {
    let state = config::state_folder();
    let _lock = lock::exclusive(&state.join("reap.lock"))?;
    let now = time::now(&settings.zone)?;
    let reaper = Reaper { options, store, tuios, now, keep: Keep::load()?, state };
    let records = reaper.run()?;
    let eligible = records.iter().filter(|record| matches!(record.status, Status::WouldClose | Status::Closed)).count();
    println!("{} {}: {eligible} eligible to close, {} listed", time::stamp(&reaper.now), reaper.mode(), records.len());
    for record in &records {
        println!("{}", serde_json::to_string(record)?);
    }
    Ok(())
}

struct Reaper<'run> {
    options: &'run Options,
    store: &'run Store,
    tuios: &'run dyn Tuios,
    now: ZonedDateTime,
    keep: Keep,
    state: PathBuf,
}

impl Reaper<'_> {
    fn mode(&self) -> &'static str {
        if self.options.close { "close" } else { "dry-run" }
    }

    fn rule(&self) -> Rule<'_> {
        let hours = if self.options.request.is_some() { 0 } else { self.options.hours };
        Rule { now: self.now.timestamp().as_second(), hours, keep: &self.keep }
    }

    fn run(&self) -> Result<Vec<Record>> {
        let seen_path = self.state.join("exited-first-seen.json");
        let seen = fs::read(&seen_path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let mut seen: FirstSeen = seen.unwrap_or_default();
        let mut records = Vec::new();
        for candidate in self.candidates(&mut seen)? {
            let Some(record) = self.settle(candidate)? else { continue };
            self.log(&record)?;
            records.push(record);
        }
        fs::write(&seen_path, serde_json::to_vec(&seen)?)?;
        Ok(records)
    }

    fn candidates(&self, seen: &mut FirstSeen) -> Result<Vec<Candidate>> {
        let selected: Option<HashSet<Place>> = match &self.options.request {
            Some(id) => {
                let ledger = self.store.read()?;
                let request = ledger.get(id).with_context(|| format!("unknown request {id}"))?;
                Some(request.places().collect())
            }
            None => None,
        };
        let wanted = |place: &Place, reason: &Option<String>| match &selected {
            Some(selected) => selected.contains(place),
            None => reason.is_some(),
        };
        let mut found = Vec::new();
        let mut with_agent = HashSet::new();
        for agent in tuios::running_agents(self.tuios)? {
            let place = Place { session: agent.session.clone(), pane: agent.window_id.clone() };
            with_agent.insert(place.clone());
            let reason = self.rule().at_rest(&agent);
            if wanted(&place, &reason) {
                let (name, cwd) = (agent.name.clone(), agent.cwd.clone());
                found.push(Candidate { place, name, cwd, reason, agent: Some(agent) });
            }
        }
        let mut live = HashSet::new();
        for session in tuios::sessions(self.tuios)? {
            for window in tuios::windows(self.tuios, &session.name)? {
                live.insert(window.window_id.clone());
                let place = Place { session: session.name.clone(), pane: window.window_id.clone() };
                if with_agent.contains(&place) {
                    continue;
                }
                let reason = self.rule().exited(&window, seen);
                if wanted(&place, &reason) {
                    let Window { display_name: name, cwd, .. } = window;
                    found.push(Candidate { place, name, cwd, reason, agent: None });
                }
            }
        }
        seen.retain(|pane, _| live.contains(pane));
        Ok(found)
    }

    /// Looks at the pane and the ledger again, because both can change while other panes are checked.
    fn settle(&self, candidate: Candidate) -> Result<Option<Record>> {
        let Candidate { place, name, cwd, reason, agent } = candidate;
        if self.acknowledged(&self.store.read()?, &place).is_none() {
            return Ok(None);
        }
        let status = if agent.is_some() {
            let Some(window) = window(self.tuios, &place)? else { return Ok(None) };
            let current = tuios::agents(self.tuios, &place.session)?.into_iter().find(|a| a.window_id == place.pane);
            match current {
                Some(agent) if runs_in(&agent, &window) => {
                    if window.focused || self.rule().at_rest(&agent).is_none() {
                        Status::PaneNotReady
                    } else {
                        Status::WouldClose
                    }
                }
                _ => Status::AgentExited,
            }
        } else {
            Status::AgentExited
        };
        if status == Status::PaneNotReady && self.options.request.is_none() {
            return Ok(None);
        }
        let ledger = self.store.read()?;
        let Some(results) = self.acknowledged(&ledger, &place) else { return Ok(None) };
        let mut record = Record {
            at: time::stamp(&self.now),
            mode: self.mode(),
            session: place.session.clone(),
            window: place.pane.clone(),
            name,
            reason: reason.into_iter().chain(["latest results acknowledged".to_owned()]).collect::<Vec<_>>().join("; "),
            request_ids: results.iter().map(|(id, _)| id.clone()).collect(),
            harness: agent.as_ref().map(|agent| agent.harness_id.clone()),
            agent_session_id: agent.map(|agent| agent.agent_session_id),
            cwd,
            status,
            error: None,
        };
        if status == Status::WouldClose {
            self.finish(&mut record, &place, captured(&ledger, &results, &place.pane))?;
        }
        Ok(Some(record))
    }

    fn finish(&self, record: &mut Record, place: &Place, captured: Captured) -> Result<()> {
        record.status = match (captured, self.options.close) {
            (Captured::Waiting, _) => Status::CapturePending,
            (Captured::Missing, false) => Status::WouldRequestCapture,
            (Captured::All, false) => Status::WouldClose,
            (Captured::Missing, true) => {
                relay::launch(self.tuios, self.store, place, self.rule().hours)?;
                Status::CaptureRequested
            }
            (Captured::All, true) => {
                record.status = Status::Closing;
                self.log(record)?;
                match self.tuios.run(&["close-window", "-s", &place.session, place.pane.as_str()]) {
                    Ok(_) => Status::Closed,
                    Err(error) => {
                        record.error = Some(format!("{error:#}"));
                        Status::CloseFailed
                    }
                }
            }
        };
        Ok(())
    }

    fn acknowledged(&self, ledger: &Ledger, place: &Place) -> Option<Vec<(RequestId, ReportId)>> {
        let results: Vec<_> = ledger::capture_targets(ledger, place).into_iter().collect();
        let asked = self.options.request.as_ref().is_none_or(|id| results.iter().any(|(known, _)| known == id));
        (!results.is_empty() && asked).then_some(results)
    }

    fn log(&self, record: &Record) -> Result<()> {
        log(&self.state, record)
    }
}

fn log(state: &Path, record: &impl Serialize) -> Result<()> {
    lock::private_folder(state)?;
    let mut line = serde_json::to_vec(record)?;
    line.push(b'\n');
    let mut file = OpenOptions::new().append(true).create(true).open(state.join("reap.log"))?;
    file.write_all(&line)?;
    file.sync_all()?;
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum Captured {
    All,
    Waiting,
    Missing,
}

fn captured(ledger: &Ledger, results: &[(RequestId, ReportId)], pane: &PaneId) -> Captured {
    let statuses: Vec<Option<CaptureStatus>> = results
        .iter()
        .map(|(id, result)| Some(ledger.get(id)?.report(Some(result))?.captures.get(pane)?.status))
        .collect();
    if statuses.contains(&None) {
        Captured::Missing
    } else if statuses.contains(&Some(CaptureStatus::Pending)) {
        Captured::Waiting
    } else {
        Captured::All
    }
}

/// Panes to leave alone, one name or pane ID per line.
struct Keep(Vec<String>);

impl Keep {
    fn load() -> Result<Self> {
        let path = config::folder().join("keep");
        if !path.is_file() {
            return Ok(Self(Vec::new()));
        }
        let text = fs::read_to_string(path)?;
        let entries = text.lines().filter_map(|line| line.split('#').next()).map(str::trim);
        Ok(Self(entries.filter(|entry| !entry.is_empty()).map(ToOwned::to_owned).collect()))
    }

    fn contains(&self, pane: &PaneId, name: &str) -> bool {
        self.0.iter().any(|entry| pane.as_str().starts_with(entry) || name == entry)
    }
}

struct Rule<'run> {
    now: i64,
    hours: u32,
    keep: &'run Keep,
}

impl Rule<'_> {
    fn hours_since(&self, then: i64) -> Option<i64> {
        let seconds = self.now - then;
        (seconds > i64::from(self.hours) * 3600).then_some(seconds / 3600)
    }

    fn at_rest(&self, agent: &Agent) -> Option<String> {
        let busy = agent.finished_unread || agent.needs_you || agent.focused || agent.draft_held;
        let busy = busy || agent.queued > 0 || agent.subagents > 0 || agent.agent_state_at == 0;
        if busy || !matches!(agent.state.as_str(), "done" | "idle") || self.keep.contains(&agent.window_id, &agent.name)
        {
            return None;
        }
        let hours = self.hours_since(agent.agent_state_at / 1_000_000_000)?;
        Some(format!("agent {} {hours}h", agent.state))
    }

    /// tuios does not say when a program ended, so the first sighting counts.
    fn exited(&self, window: &Window, seen: &mut FirstSeen) -> Option<String> {
        if window.focused || self.keep.contains(&window.window_id, &window.display_name) {
            return None;
        }
        if window.has_agent() || is_alive(window.pid) {
            seen.remove(&window.window_id);
            return None;
        }
        let first = *seen.entry(window.window_id.clone()).or_insert(self.now);
        Some(format!("exited, seen dead {}h", self.hours_since(first)?))
    }
}

fn is_alive(pid: i32) -> bool {
    let Some(pid) = Pid::from_raw(pid) else { return false };
    !matches!(test_kill_process(pid), Err(rustix::io::Errno::SRCH))
}

fn runs_in(agent: &Agent, window: &Window) -> bool {
    let Some(known) = config::Agent::value_variants().iter().find(|known| known.harness() == agent.harness_id) else {
        return false;
    };
    let foreground = if window.foreground_cmd.is_empty() { &agent.foreground } else { &window.foreground_cmd };
    Path::new(foreground).file_name().is_some_and(|name| known.processes().iter().any(|process| name == *process))
        && is_alive(window.pid)
}

fn window(tuios: &dyn Tuios, place: &Place) -> Result<Option<Window>> {
    Ok(tuios::windows(tuios, &place.session)?.into_iter().find(|window| window.window_id == place.pane))
}

fn own_program() -> Result<String> {
    env::current_exe()?.into_os_string().into_string().ok().context("the path of omt must be UTF-8")
}
