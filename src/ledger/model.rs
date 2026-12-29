use std::{collections::BTreeMap, fmt};

use anyhow::{Context as _, Result};
use clap::ValueEnum;
use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const RECENT_EVENTS: usize = 10;

macro_rules! text_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub(crate) struct $name(String);

        impl $name {
            pub(crate) fn new(text: impl Into<String>) -> Self {
                Self(text.into())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

text_id!(RequestId);
text_id!(PaneId);
text_id!(ReportId);

impl RequestId {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl PaneId {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn short(&self) -> &str {
        short(&self.0)
    }
}

pub(crate) fn short(id: &str) -> &str {
    if uuid::Uuid::parse_str(id).is_ok() { &id[..8] } else { id }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Place {
    pub(crate) session: String,
    pub(crate) pane: PaneId,
}

impl Place {
    fn from_parts(session: &str, pane: Option<&PaneId>) -> Option<Self> {
        let pane = pane?.clone();
        (!session.is_empty()).then(|| Self { session: session.to_owned(), pane })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    #[default]
    Open,
    WaitingOnMe,
    WaitingExternal,
    Done,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Open => "open",
            Self::WaitingOnMe => "waiting_on_me",
            Self::WaitingExternal => "waiting_external",
            Self::Done => "done",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub(crate) enum StepState {
    #[default]
    Todo,
    Doing,
    Waiting,
    Done,
}

impl fmt::Display for StepState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Todo => "todo",
            Self::Doing => "doing",
            Self::Waiting => "waiting",
            Self::Done => "done",
        })
    }
}

/// The ledger writes a missing pane as an empty string.
mod empty_as_none {
    use super::{Deserialize, Deserializer, PaneId, Serialize, Serializer};

    #[expect(clippy::ref_option, reason = "serde passes the field by reference")]
    pub(super) fn serialize<S: Serializer>(pane: &Option<PaneId>, out: S) -> Result<S::Ok, S::Error> {
        pane.as_ref().map_or("", PaneId::as_str).serialize(out)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<Option<PaneId>, D::Error> {
        let text = String::deserialize(input)?;
        Ok((!text.is_empty()).then(|| PaneId::new(text)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Worker {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) session: String,
    #[serde(default, with = "empty_as_none")]
    pub(crate) pane: Option<PaneId>,
    #[serde(default)]
    pub(crate) progress: String,
}

impl Worker {
    pub(crate) fn place(&self) -> Option<Place> {
        Place::from_parts(&self.session, self.pane.as_ref())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Step {
    pub(crate) key: String,
    pub(crate) text: String,
    pub(crate) state: StepState,
    #[serde(default)]
    pub(crate) owner: String,
    #[serde(default)]
    pub(crate) note: String,
    #[serde(default)]
    pub(crate) updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum CaptureStatus {
    Pending,
    Captured,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Capture {
    pub(crate) status: CaptureStatus,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) note: String,
    pub(crate) at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Report {
    pub(crate) id: ReportId,
    pub(crate) summary: String,
    #[serde(rename = "summary_ko", default, skip_serializing_if = "String::is_empty")]
    pub(crate) summary_local: String,
    pub(crate) evidence: String,
    #[serde(default)]
    pub(crate) reported_at: String,
    #[serde(default)]
    pub(crate) delivered_at: String,
    #[serde(default)]
    pub(crate) seen_at: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) captures: BTreeMap<PaneId, Capture>,
}

impl Report {
    pub(crate) fn is_seen(&self) -> bool {
        !self.seen_at.is_empty()
    }

    pub(crate) fn is_delivered(&self) -> bool {
        !self.delivered_at.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Telemetry {
    pub(crate) session: String,
    pub(crate) state: String,
    pub(crate) at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct RecentEvent {
    pub(crate) at: String,
    pub(crate) action: &'static str,
}

#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct Request {
    pub(crate) id: String,
    pub(crate) ask: String,
    pub(crate) title: String,
    #[serde(rename = "title_ko")]
    pub(crate) title_local: String,
    pub(crate) requester: String,
    pub(crate) status: Status,
    pub(crate) session: String,
    #[serde(with = "empty_as_none")]
    pub(crate) pane: Option<PaneId>,
    pub(crate) parent: String,
    pub(crate) actor: String,
    pub(crate) next_action: String,
    pub(crate) due: String,
    pub(crate) follow_up: String,
    pub(crate) snoozed_until: String,
    pub(crate) workers: Vec<Worker>,
    pub(crate) results: Vec<Report>,
    pub(crate) telemetry: BTreeMap<PaneId, Telemetry>,
    pub(crate) recent_events: Vec<RecentEvent>,
    pub(crate) steps: Vec<Step>,
    /// How many steps were ever added, so that a key is never used twice.
    pub(crate) step_count: usize,
}

impl Request {
    pub(crate) fn place(&self) -> Option<Place> {
        Place::from_parts(&self.session, self.pane.as_ref())
    }

    pub(crate) fn places(&self) -> impl Iterator<Item = Place> {
        self.place().into_iter().chain(self.workers.iter().filter_map(Worker::place))
    }

    pub(crate) fn heading(&self) -> &str {
        [&self.title, &self.title_local, &self.ask].into_iter().find(|text| !text.is_empty()).map_or("", |text| text)
    }

    pub(crate) fn action(&self) -> &str {
        if self.next_action.is_empty() { &self.ask } else { &self.next_action }
    }

    pub(crate) fn latest(&self) -> Option<&Report> {
        self.results.last()
    }

    pub(crate) fn unseen(&self) -> impl Iterator<Item = &Report> {
        self.results.iter().filter(|result| !result.is_seen())
    }

    pub(crate) fn report(&self, id: Option<&ReportId>) -> Option<&Report> {
        match id {
            Some(id) => self.results.iter().find(|result| result.id == *id),
            None => self.latest(),
        }
    }

    pub(crate) fn is_settled(&self) -> bool {
        self.status == Status::Done && self.latest().is_some_and(Report::is_seen)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Fields {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) ask: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) title: Option<String>,
    #[serde(rename = "title_ko", skip_serializing_if = "Option::is_none")]
    pub(crate) title_local: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) requester: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) status: Option<Status>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) session: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) pane: Option<PaneId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) actor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) next_action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) due: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) follow_up: Option<String>,
}

impl Fields {
    fn only_titles(&self) -> bool {
        Self { title: None, title_local: None, ..self.clone() } == Self::default()
    }

    fn apply(self, request: &mut Request) {
        fn set<T>(target: &mut T, value: Option<T>) {
            if let Some(value) = value {
                *target = value;
            }
        }
        set(&mut request.ask, self.ask);
        set(&mut request.title, self.title);
        set(&mut request.title_local, self.title_local);
        set(&mut request.requester, self.requester);
        set(&mut request.status, self.status);
        set(&mut request.session, self.session);
        if let Some(pane) = self.pane {
            request.pane = Some(pane);
        }
        set(&mut request.parent, self.parent);
        set(&mut request.actor, self.actor);
        set(&mut request.next_action, self.next_action);
        set(&mut request.due, self.due);
        set(&mut request.follow_up, self.follow_up);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StepChange {
    pub(crate) key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) state: Option<StepState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) note: Option<String>,
    pub(crate) updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum StepVerb {
    Add,
    Set,
    Done,
    Rm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Event {
    #[serde(flatten)]
    pub(crate) change: Change,
    pub(crate) at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
pub(crate) enum Change {
    Add { id: RequestId, fields: Fields },
    Update { id: RequestId, fields: Fields },
    Assign { id: RequestId, fields: Fields },
    Reopen { id: RequestId, fields: Fields },
    Snooze { id: RequestId, fields: Fields },
    Cancel { id: RequestId, result_id: ReportId, reason: String },
    Worker { id: RequestId, worker: Worker },
    Step { id: RequestId, verb: StepVerb, step: StepChange },
    Report { id: RequestId, result: Report },
    Caption { id: RequestId, result_id: ReportId, summary_ko: String },
    Deliver { id: RequestId, result_id: ReportId },
    Seen { id: RequestId, result_id: ReportId },
    Capture { id: RequestId, pane: PaneId, result_id: ReportId, status: CaptureStatus, note: String },
    CapturePrompt { pane: PaneId, targets: IndexMap<RequestId, ReportId> },
    Observe { ids: Vec<RequestId>, session: String, pane: PaneId, state: String },
}

impl Change {
    fn history_name(&self) -> Option<&'static str> {
        match self {
            Self::Update { fields, .. } if fields.only_titles() => None,
            Self::Add { .. } => Some("add"),
            Self::Update { .. } => Some("update"),
            Self::Assign { .. } => Some("assign"),
            Self::Reopen { .. } => Some("reopen"),
            Self::Snooze { .. } => Some("snooze"),
            Self::Cancel { .. } => Some("cancel"),
            Self::Worker { .. } => Some("worker"),
            Self::Report { .. } => Some("report"),
            Self::Deliver { .. } => Some("deliver"),
            Self::Seen { .. } => Some("seen"),
            Self::Capture { .. } => Some("capture"),
            Self::Step { .. } | Self::Caption { .. } | Self::CapturePrompt { .. } | Self::Observe { .. } => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReplayError {
    DuplicateRequest(RequestId),
    UnknownRequest(RequestId),
    UnknownReport,
    UnknownStep(String),
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateRequest(id) => write!(f, "duplicate request {id}"),
            Self::UnknownRequest(id) => write!(f, "unknown request {id}"),
            Self::UnknownReport => f.write_str("no matching result"),
            Self::UnknownStep(key) => write!(f, "unknown step {key}"),
        }
    }
}

impl std::error::Error for ReplayError {}

#[derive(Debug, Clone, Default)]
pub(crate) struct Ledger {
    requests: IndexMap<RequestId, Request>,
}

impl Ledger {
    pub(crate) fn requests(&self) -> impl Iterator<Item = &Request> {
        self.requests.values()
    }

    pub(crate) fn into_requests(self) -> Vec<Request> {
        self.requests.into_values().collect()
    }

    pub(crate) fn get(&self, id: &RequestId) -> Option<&Request> {
        self.requests.get(id)
    }

    pub(crate) fn known(&self, id: &RequestId) -> Result<&Request> {
        self.get(id).with_context(|| {
            let open = self.requests().filter(|request| request.status != Status::Done);
            let open: Vec<&str> = open.map(|request| request.id.as_str()).collect();
            let open = if open.is_empty() { "none".to_owned() } else { open.join(", ") };
            format!("unknown request {id}. Open requests: {open}. See all of them with: omt request list")
        })
    }

    pub(crate) fn ids(&self) -> impl Iterator<Item = &RequestId> {
        self.requests.keys()
    }

    fn get_mut(&mut self, id: &RequestId) -> Result<&mut Request, ReplayError> {
        self.requests.get_mut(id).ok_or_else(|| ReplayError::UnknownRequest(id.clone()))
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each change")]
    pub(crate) fn apply(&mut self, event: Event) -> Result<(), ReplayError> {
        let Event { change, at } = event;
        let history = change.history_name();
        let id = match change {
            Change::CapturePrompt { pane, targets } => {
                for (id, result_id) in targets {
                    let pending = Capture { status: CaptureStatus::Pending, note: String::new(), at: at.clone() };
                    report_mut(self.get_mut(&id)?, &result_id)?.captures.insert(pane.clone(), pending);
                }
                return Ok(());
            }
            Change::Observe { ids, session, pane, state } => {
                for id in ids {
                    let seen = Telemetry { session: session.clone(), state: state.clone(), at: at.clone() };
                    self.get_mut(&id)?.telemetry.insert(pane.clone(), seen);
                }
                return Ok(());
            }
            Change::Add { id, fields } => {
                if self.requests.contains_key(&id) {
                    return Err(ReplayError::DuplicateRequest(id));
                }
                let mut request = Request { id: id.to_string(), ..Request::default() };
                fields.apply(&mut request);
                self.requests.insert(id.clone(), request);
                id
            }
            Change::Update { id, fields } => {
                let request = self.get_mut(&id)?;
                if fields.follow_up.is_some() {
                    request.snoozed_until.clear();
                }
                fields.apply(request);
                id
            }
            Change::Assign { id, fields } => {
                let request = self.get_mut(&id)?;
                fields.apply(request);
                forget_former_panes(request);
                id
            }
            Change::Reopen { id, fields } => {
                let request = self.get_mut(&id)?;
                fields.apply(request);
                request.snoozed_until.clear();
                id
            }
            Change::Snooze { id, fields } => {
                let request = self.get_mut(&id)?;
                fields.apply(request);
                request.snoozed_until.clone_from(&request.follow_up);
                id
            }
            Change::Cancel { id, result_id, reason } => {
                let request = self.get_mut(&id)?;
                request.status = Status::Done;
                request.results.push(Report {
                    id: result_id,
                    summary: format!("Cancelled: {reason}"),
                    summary_local: String::new(),
                    evidence: String::new(),
                    reported_at: at.clone(),
                    delivered_at: String::new(),
                    seen_at: String::new(),
                    captures: BTreeMap::new(),
                });
                for result in &mut request.results {
                    for receipt in [&mut result.delivered_at, &mut result.seen_at] {
                        if receipt.is_empty() {
                            receipt.clone_from(&at);
                        }
                    }
                }
                id
            }
            Change::Worker { id, worker } => {
                let request = self.get_mut(&id)?;
                match request.workers.iter_mut().find(|known| known.name == worker.name) {
                    Some(known) => *known = worker,
                    None => request.workers.push(worker),
                }
                forget_former_panes(request);
                id
            }
            Change::Step { id, verb, step } => {
                apply_step(self.get_mut(&id)?, verb, step)?;
                id
            }
            Change::Report { id, result } => {
                let request = self.get_mut(&id)?;
                request.results.push(result);
                if request.status == Status::Done {
                    request.status = Status::Open;
                }
                id
            }
            Change::Caption { id, result_id, summary_ko } => {
                report_mut(self.get_mut(&id)?, &result_id)?.summary_local = summary_ko;
                id
            }
            Change::Deliver { id, result_id } => {
                let request = self.get_mut(&id)?;
                report_mut(request, &result_id)?.delivered_at.clone_from(&at);
                if request.latest().is_some_and(|latest| latest.id == result_id) {
                    request.status = Status::Done;
                }
                id
            }
            Change::Seen { id, result_id } => {
                report_mut(self.get_mut(&id)?, &result_id)?.seen_at.clone_from(&at);
                id
            }
            Change::Capture { id, pane, result_id, status, note } => {
                let capture = Capture { status, note, at: at.clone() };
                report_mut(self.get_mut(&id)?, &result_id)?.captures.insert(pane, capture);
                id
            }
        };
        if let Some(action) = history {
            let events = &mut self.get_mut(&id)?.recent_events;
            events.push(RecentEvent { at, action });
            if events.len() > RECENT_EVENTS {
                events.remove(0);
            }
        }
        Ok(())
    }
}

fn report_mut<'request>(request: &'request mut Request, id: &ReportId) -> Result<&'request mut Report, ReplayError> {
    request.results.iter_mut().find(|result| result.id == *id).ok_or(ReplayError::UnknownReport)
}

fn forget_former_panes(request: &mut Request) {
    let current: Vec<Place> = request.places().collect();
    request
        .telemetry
        .retain(|pane, seen| current.iter().any(|place| place.pane == *pane && place.session == seen.session));
}

fn apply_step(request: &mut Request, verb: StepVerb, change: StepChange) -> Result<(), ReplayError> {
    let index = request.steps.iter().position(|step| step.key == change.key);
    match (verb, index) {
        (StepVerb::Add, None) => {
            request.steps.push(Step {
                key: change.key,
                text: change.text.unwrap_or_default(),
                state: change.state.unwrap_or_default(),
                owner: change.owner.unwrap_or_default(),
                note: change.note.unwrap_or_default(),
                updated_at: change.updated_at,
            });
            request.step_count += 1;
        }
        (StepVerb::Rm, Some(index)) => {
            request.steps.remove(index);
        }
        (_, Some(index)) => {
            let step = &mut request.steps[index];
            step.updated_at = change.updated_at;
            step.state = change.state.unwrap_or(step.state);
            for (target, value) in
                [(&mut step.text, change.text), (&mut step.owner, change.owner), (&mut step.note, change.note)]
            {
                if let Some(value) = value {
                    *target = value;
                }
            }
        }
        (_, None) => return Err(ReplayError::UnknownStep(change.key)),
    }
    Ok(())
}
