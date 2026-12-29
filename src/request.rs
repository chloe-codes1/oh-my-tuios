use std::{convert::Infallible, env, fmt, str::FromStr};

use anyhow::{Context as _, Result, bail};
use clap::{Args, Subcommand, ValueEnum};
use indexmap::IndexMap;
use jiff::tz::TimeZone;
use serde::Serialize;
use uuid::Uuid;

use crate::{
    ledger::{
        self, Caller, Change, Context, Fields, Ledger, PaneId, Place, Report, ReportId, Request, RequestId, Status,
        StepState, Store,
    },
    time::{self, When},
    tuios::{self, Tuios},
};

/// These fit every decision, because an agent always has to suggest something.
const ANSWERS: [&str; 2] = ["Do what you suggest", "I will answer in your pane"];

#[derive(Debug, Clone, Subcommand)]
pub(crate) enum Action {
    /// Create a request and print its ID
    Add {
        /// What was asked, in the words of the person who asked
        #[arg(value_parser = nonempty)]
        ask: String,
        /// A short title for the board
        #[arg(long)]
        title: Option<String>,
        /// The title in your language
        #[arg(long, alias = "title-ko")]
        title_local: Option<String>,
        /// Who asked
        #[arg(long, default_value = "")]
        requester: String,
        /// The deadline: 2026-12-31 or 2026-12-31T17:00
        #[arg(long, default_value = "", value_parser = deadline)]
        due: String,
        /// The next concrete step
        #[arg(long, default_value = "")]
        next_action: String,
        /// The session of the pane that already does this work
        #[arg(long, value_parser = nonempty, requires = "pane")]
        session: Option<String>,
        /// The full ID of the pane that already does this work
        #[arg(long, value_parser = pane_id, requires = "session")]
        pane: Option<PaneId>,
    },
    /// Set the owning session and pane
    Assign {
        id: RequestId,
        /// The session of the owner's pane
        #[arg(long, value_parser = nonempty)]
        session: String,
        /// The full ID of the owner's pane
        #[arg(long, value_parser = pane_id)]
        pane: PaneId,
        /// The request this one belongs to
        #[arg(long)]
        parent: Option<String>,
    },
    /// Change workflow fields. An empty date clears it
    Update {
        id: RequestId,
        /// Use deliver to close a request
        #[arg(long)]
        status: Option<ActiveStatus>,
        /// The next concrete step, or the question to answer
        #[arg(long)]
        next_action: Option<String>,
        /// An answer to pick in the Inbox. Repeat it for each answer, your suggestion first
        #[arg(short, long = "option", value_name = "ANSWER", value_parser = nonempty)]
        options: Vec<String>,
        /// A short title for the board
        #[arg(long)]
        title: Option<String>,
        /// The title in your language
        #[arg(long, alias = "title-ko")]
        title_local: Option<String>,
        /// Who acts next
        #[arg(long)]
        actor: Option<String>,
        /// When to look at it again: 2026-12-31 or 2026-12-31T17:00
        #[arg(long, value_parser = deadline)]
        follow_up: Option<String>,
        /// The deadline: 2026-12-31 or 2026-12-31T17:00
        #[arg(long, value_parser = deadline)]
        due: Option<String>,
    },
    /// Open a request again
    Reopen { id: RequestId },
    /// Close a request that nobody needs any more
    Cancel {
        id: RequestId,
        /// Why it is dropped
        #[arg(long, value_parser = nonempty, default_value = "No longer needed")]
        reason: String,
    },
    /// Hide a request until a time
    Snooze {
        id: RequestId,
        /// When to show it again: 2026-12-31 or 2026-12-31T17:00
        #[arg(long, value_parser = deadline)]
        follow_up: String,
    },
    /// Record a new result
    Report {
        id: RequestId,
        /// The conclusion and why it matters
        #[arg(long, value_parser = nonempty)]
        summary: String,
        /// A short summary in your language
        #[arg(long, alias = "summary-ko", value_parser = nonempty)]
        summary_local: Option<String>,
        /// A file, link or command output that proves it
        #[arg(long, value_parser = nonempty)]
        evidence: String,
    },
    /// Record that a result was delivered
    Deliver {
        id: RequestId,
        /// Defaults to the latest result
        #[arg(long)]
        result: Option<ReportId>,
    },
    /// Acknowledge a delivered result
    Seen {
        id: RequestId,
        /// Defaults to the latest result
        #[arg(long)]
        result: Option<ReportId>,
    },
    /// Set a worker's assignment and progress
    Worker {
        id: RequestId,
        /// The worker's name. The same name again changes that worker
        #[arg(long, value_parser = nonempty)]
        name: String,
        /// The session of the worker's pane
        #[arg(long)]
        session: String,
        /// The full pane ID, or an empty string for a worker without a pane
        #[arg(long, value_parser = optional_pane)]
        pane: OptionalPane,
        /// What it does now
        #[arg(long)]
        progress: String,
    },
    /// Track the stages of a request
    Step {
        id: RequestId,
        #[command(subcommand)]
        action: StepAction,
    },
    /// Record the tuios state of a registered pane
    Observe {
        #[arg(long, default_value_t = first_env(&["TUIOS_SESSION_ID", "TUIOS_SESSION"]))]
        session: String,
        #[arg(long, value_parser = optional_pane, default_value_t = OptionalPane::from_env(&["TUIOS_WINDOW_ID", "TUIOS_PANE_ID"]), hide_default_value = true)]
        pane: OptionalPane,
        #[arg(long, default_value_t = first_env(&["TUIOS_AGENT_STATE"]))]
        state: String,
    },
    /// Find requests by owner or worker pane
    Lookup {
        #[arg(long, default_value_t = first_env(&["TUIOS_SESSION"]))]
        session: String,
        #[arg(long, value_parser = optional_pane, default_value_t = OptionalPane::from_env(&["TUIOS_PANE_ID", "TUIOS_WINDOW_ID"]), hide_default_value = true)]
        pane: OptionalPane,
        #[arg(long)]
        json: bool,
    },
    /// Record what this pane saved before it closes
    Capture {
        id: RequestId,
        #[arg(long)]
        result: ReportId,
        /// Where the findings were saved
        #[arg(long, value_parser = nonempty, required_unless_present = "skipped")]
        captured: Option<String>,
        /// Why there was nothing to save
        #[arg(long, value_parser = nonempty, conflicts_with = "captured")]
        skipped: Option<String>,
    },
    /// Reserve one capture prompt for a pane
    #[command(hide = true)]
    CapturePrompt {
        #[arg(long)]
        session: String,
        #[arg(long, value_parser = pane_id)]
        pane: PaneId,
    },
    /// List requests
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show a request and its results
    Show {
        id: RequestId,
        #[arg(long)]
        json: bool,
    },
}

impl Action {
    pub(crate) fn add(ask: String) -> Self {
        Self::Add {
            ask,
            title: None,
            title_local: None,
            requester: String::new(),
            due: String::new(),
            next_action: String::new(),
            session: None,
            pane: None,
        }
    }

    pub(crate) fn follow_up(id: RequestId, next_action: String, at: String) -> Self {
        Self::Update {
            id,
            status: None,
            next_action: Some(next_action),
            options: Vec::new(),
            title: None,
            title_local: None,
            actor: None,
            follow_up: Some(at),
            due: None,
        }
    }
}

#[derive(Debug, Clone, Subcommand)]
pub(crate) enum StepAction {
    /// Add a step and print its key
    Add {
        #[arg(value_parser = nonempty)]
        text: String,
        #[command(flatten)]
        details: StepDetails,
    },
    /// Change a step
    Set {
        key: String,
        #[arg(long, value_parser = nonempty)]
        text: Option<String>,
        #[command(flatten)]
        details: StepDetails,
    },
    /// Mark a step done
    Done { key: String },
    /// Remove a step
    Rm { key: String },
}

#[derive(Debug, Clone, Args)]
pub(crate) struct StepDetails {
    /// How far the step is
    #[arg(long)]
    pub(crate) state: Option<StepState>,
    /// Who does it, or whom it waits for
    #[arg(long)]
    pub(crate) owner: Option<String>,
    /// A short remark
    #[arg(long)]
    pub(crate) note: Option<String>,
}

/// The statuses `update` can set. Only `deliver` closes a request.
#[derive(Debug, Clone, Copy, ValueEnum)]
#[value(rename_all = "snake_case")]
pub(crate) enum ActiveStatus {
    Open,
    WaitingOnMe,
    WaitingExternal,
}

impl From<ActiveStatus> for Status {
    fn from(status: ActiveStatus) -> Self {
        match status {
            ActiveStatus::Open => Self::Open,
            ActiveStatus::WaitingOnMe => Self::WaitingOnMe,
            ActiveStatus::WaitingExternal => Self::WaitingExternal,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct OptionalPane(pub(crate) Option<PaneId>);

impl OptionalPane {
    fn from_env(names: &[&str]) -> Self {
        let pane = first_env(names);
        Self((!pane.is_empty()).then(|| PaneId::new(pane.to_lowercase())))
    }
}

impl fmt::Display for OptionalPane {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_ref().map_or("", PaneId::as_str))
    }
}

impl FromStr for RequestId {
    type Err = Infallible;

    fn from_str(text: &str) -> Result<Self, Infallible> {
        Ok(Self::new(text))
    }
}

impl FromStr for ReportId {
    type Err = Infallible;

    fn from_str(text: &str) -> Result<Self, Infallible> {
        Ok(Self::new(text))
    }
}

pub(crate) fn nonempty(text: &str) -> Result<String, String> {
    if text.trim().is_empty() { Err("expected nonempty text".to_owned()) } else { Ok(text.to_owned()) }
}

pub(crate) fn pane_id(text: &str) -> Result<PaneId, String> {
    match Uuid::try_parse(text) {
        Ok(id) if id.to_string() == text.to_lowercase() => Ok(PaneId::new(id.to_string())),
        _ => Err("expected a full pane UUID".to_owned()),
    }
}

fn optional_pane(text: &str) -> Result<OptionalPane, String> {
    if text.is_empty() { Ok(OptionalPane(None)) } else { pane_id(text).map(|pane| OptionalPane(Some(pane))) }
}

fn deadline(text: &str) -> Result<String, String> {
    if !text.is_empty() {
        When::parse(text, &TimeZone::UTC).map_err(|error| error.to_string())?;
    }
    Ok(text.to_owned())
}

fn first_env(names: &[&str]) -> String {
    names.iter().filter_map(|name| env::var(name).ok()).find(|value| !value.is_empty()).unwrap_or_default()
}

pub(crate) fn caller() -> Option<Caller> {
    let session = first_env(&["TUIOS_SESSION"]);
    let pane = OptionalPane::from_env(&["TUIOS_PANE_ID", "TUIOS_WINDOW_ID"]).0?;
    (!session.is_empty()).then_some(Caller(Place { session, pane }))
}

pub(crate) fn run(action: Action, store: &Store, zone: &TimeZone, tuios: &dyn Tuios) -> Result<()> {
    match action {
        Action::List { json } => print_list(store.read()?.requests().collect(), json),
        Action::Lookup { session, pane, json } => {
            let pane = pane.0.context("lookup requires a pane")?;
            let ledger = store.read()?;
            print_list(ledger.requests().filter(|request| ledger::owned_by(request, &session, &pane)).collect(), json)
        }
        Action::Show { id, json } => {
            let ledger = store.read()?;
            let request = ledger.known(&id)?;
            if json {
                println!("{}", serde_json::to_string(&View::from(request))?);
            } else {
                print_request(request);
            }
            Ok(())
        }
        action => {
            let (ledger, change) = execute(action.clone(), store, zone)?;
            if let (Action::Update { options, .. }, Some(Change::Update { id, fields })) = (&action, &change) {
                ask(ledger.known(id)?, fields, options, zone, tuios)?;
            }
            print_outcome(&action, &ledger, change)
        }
    }
}

pub(crate) fn execute(action: Action, store: &Store, zone: &TimeZone) -> Result<(Ledger, Option<Change>)> {
    let now = time::now(zone)?;
    let context =
        Context { now: time::stamp(&now), new_report: ReportId::new(Uuid::new_v4().to_string()), caller: caller() };
    store.transact(&now, |ledger| ledger::decide(ledger, action, &context))
}

/// Creates a request and returns its ID.
pub(crate) fn register(action: Action, store: &Store, zone: &TimeZone) -> Result<RequestId> {
    match execute(action, store, zone)? {
        (_, Some(Change::Add { id, .. })) => Ok(id),
        _ => bail!("the request was not recorded"),
    }
}

/// The ledger has the decision already, so the command succeeds even when tuios does not take the question.
fn ask(request: &Request, update: &Fields, options: &[String], zone: &TimeZone, tuios: &dyn Tuios) -> Result<()> {
    let Some(caller) = caller() else { return Ok(()) };
    if !ledger::asks_now(request, update, &caller, &time::now(zone)?) {
        return Ok(());
    }
    let given: Vec<&str> = options.iter().map(String::as_str).collect();
    let answers = if given.is_empty() { &ANSWERS[..] } else { &given };
    if let Err(error) = tuios::ask_person(tuios, &caller.0, &request.id, request.action(), answers) {
        eprintln!("warning: {} is recorded, but its question did not reach the Inbox: {error:#}", request.id);
    }
    Ok(())
}

fn print_outcome(action: &Action, ledger: &Ledger, change: Option<Change>) -> Result<()> {
    match (action, change) {
        (_, Some(Change::Add { id, .. })) => println!("{id}"),
        (Action::Step { action: StepAction::Add { .. }, .. }, Some(Change::Step { step, .. })) => {
            println!("{}", step.key);
        }
        (Action::CapturePrompt { .. }, change) => {
            let targets = match change {
                Some(Change::CapturePrompt { targets, .. }) => targets,
                _ => IndexMap::new(),
            };
            println!("{}", serde_json::to_string(&targets)?);
        }
        (Action::Report { id, summary, evidence, .. }, _) => {
            let report = ledger.get(id).and_then(|request| ledger::matching_report(request, summary, evidence));
            println!("{}", report.context("the result was not recorded")?.id);
        }
        _ => {}
    }
    Ok(())
}

#[derive(Serialize)]
struct View<'request> {
    #[serde(flatten)]
    request: &'request Request,
    summary: &'request str,
    evidence: &'request str,
    delivered_at: &'request str,
    seen_at: &'request str,
}

impl<'request> From<&'request Request> for View<'request> {
    fn from(request: &'request Request) -> Self {
        let latest = |field: fn(&Report) -> &str| request.latest().map_or("", field);
        Self {
            request,
            summary: latest(|report| &report.summary),
            evidence: latest(|report| &report.evidence),
            delivered_at: latest(|report| &report.delivered_at),
            seen_at: latest(|report| &report.seen_at),
        }
    }
}

fn print_list(requests: Vec<&Request>, json: bool) -> Result<()> {
    if json {
        let views: Vec<View<'_>> = requests.into_iter().map(View::from).collect();
        println!("{}", serde_json::to_string(&views)?);
        return Ok(());
    }
    if requests.is_empty() {
        println!("No requests.");
    }
    for request in requests {
        println!("{} [{}] {}", request.id, request.status, request.ask);
        if !request.next_action.is_empty() {
            println!("  Next: {}", request.next_action);
        }
        if let Some(latest) = request.latest() {
            println!("  Latest: {} ({} unreviewed)", latest.summary, request.unseen().count());
        }
    }
    Ok(())
}

pub(crate) fn print_request(request: &Request) {
    let status = request.status.to_string();
    let pane = request.pane.as_ref().map_or("", PaneId::as_str);
    print_fields(
        "",
        &[
            ("id", &request.id),
            ("ask", &request.ask),
            ("requester", &request.requester),
            ("status", &status),
            ("session", &request.session),
            ("pane", pane),
            ("parent", &request.parent),
            ("actor", &request.actor),
            ("next_action", &request.next_action),
            ("due", &request.due),
            ("follow_up", &request.follow_up),
        ],
    );
    for step in &request.steps {
        let extra: String = [&step.owner, &step.note]
            .into_iter()
            .filter(|text| !text.is_empty())
            .map(|text| format!(" · {text}"))
            .collect();
        println!("step {} [{}] {}{extra}", step.key, step.state, step.text);
    }
    for worker in &request.workers {
        let pane = worker.pane.as_ref().map_or("", PaneId::as_str);
        println!("worker {}: {} ({} {pane})", worker.name, worker.progress, worker.session);
    }
    for result in &request.results {
        let receipt = match (result.is_seen(), result.is_delivered()) {
            (true, _) => "acknowledged",
            (false, true) => "delivered, awaiting review",
            (false, false) => "awaiting delivery",
        };
        println!("result {} ({receipt})", result.id);
        print_fields(
            "  ",
            &[
                ("reported_at", &result.reported_at),
                ("summary", &result.summary),
                ("evidence", &result.evidence),
                ("delivered_at", &result.delivered_at),
                ("seen_at", &result.seen_at),
            ],
        );
    }
}

fn print_fields(indent: &str, fields: &[(&str, &str)]) {
    for (name, value) in fields.iter().filter(|(_, value)| !value.is_empty()) {
        println!("{indent}{name}: {value}");
    }
}
