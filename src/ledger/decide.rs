use anyhow::{Context as _, Result, bail};
use indexmap::IndexMap;
use jiff::ZonedDateTime;

use super::model::{
    CaptureStatus, Change, Fields, Ledger, PaneId, Place, Report, ReportId, Request, RequestId, Status, StepChange,
    StepVerb, Worker,
};
use crate::{
    request::{Action, StepAction},
    time::When,
};

#[derive(Debug)]
pub(crate) struct Context {
    pub(crate) now: String,
    pub(crate) new_report: ReportId,
    pub(crate) caller: Option<Caller>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Caller(pub(crate) Place);

pub(crate) fn decide(ledger: &Ledger, action: Action, context: &Context) -> Result<Option<Change>> {
    let change = match action {
        Action::Add { ask, title, title_local, requester, due, next_action, session, pane } => {
            let fields = Fields {
                ask: Some(ask),
                title,
                title_local,
                requester: Some(requester),
                due: Some(due),
                next_action: Some(next_action),
                session,
                pane,
                ..Fields::default()
            };
            Change::Add { id: next_id(ledger), fields }
        }
        Action::Assign { id, session, pane, parent } => {
            ledger.known(&id)?;
            let fields = Fields { session: Some(session), pane: Some(pane), parent, ..Fields::default() };
            Change::Assign { id, fields }
        }
        Action::Update { id, status, next_action, options, title, title_local, actor, follow_up, due } => {
            ledger.known(&id)?;
            let status = status.map(Status::from);
            if !options.is_empty() && status != Some(Status::WaitingOnMe) {
                bail!("--option is an answer to a decision. Add --status waiting_on_me");
            }
            let fields = Fields { title, title_local, status, actor, next_action, due, follow_up, ..Fields::default() };
            if fields == Fields::default() {
                bail!("update requires at least one field");
            }
            Change::Update { id, fields }
        }
        Action::Reopen { id } => {
            ledger.known(&id)?;
            let fields = Fields { status: Some(Status::Open), follow_up: Some(String::new()), ..Fields::default() };
            Change::Reopen { id, fields }
        }
        Action::Cancel { id, reason } => {
            if ledger.known(&id)?.status == Status::Done {
                bail!("{id} is already done");
            }
            Change::Cancel { id, result_id: context.new_report.clone(), reason }
        }
        Action::Snooze { id, follow_up } => {
            ledger.known(&id)?;
            if follow_up.is_empty() {
                bail!("snooze requires a follow-up time");
            }
            Change::Snooze { id, fields: Fields { follow_up: Some(follow_up), ..Fields::default() } }
        }
        Action::Worker { id, name, session, pane, progress } => {
            ledger.known(&id)?;
            let pane = pane.0;
            if pane.is_some() && session.trim().is_empty() {
                bail!("a worker with a pane requires a session");
            }
            Change::Worker { id, worker: Worker { name, session, pane, progress } }
        }
        Action::Step { id, action } => {
            let step = step_change(ledger.known(&id)?, action, context)?;
            Change::Step { id, verb: step.0, step: step.1 }
        }
        Action::Report { id, summary, summary_local, evidence } => {
            return Ok(report(
                ledger.known(&id)?,
                &id,
                (summary, summary_local.unwrap_or_default(), evidence),
                context,
            ));
        }
        Action::Deliver { id, result } => {
            let result = chosen(ledger.known(&id)?, result.as_ref())?;
            if result.is_delivered() {
                return Ok(None);
            }
            Change::Deliver { id, result_id: result.id.clone() }
        }
        Action::Seen { id, result } => {
            let result = chosen(ledger.known(&id)?, result.as_ref())?;
            if result.is_seen() {
                return Ok(None);
            }
            if !result.is_delivered() {
                bail!("deliver the result before acknowledging it, with: omt request deliver {id}");
            }
            Change::Seen { id, result_id: result.id.clone() }
        }
        Action::Capture { id, result, captured, skipped } => {
            return capture(ledger, id, &result, captured, skipped, context);
        }
        Action::CapturePrompt { session, pane } => return Ok(claim_capture(ledger, Place { session, pane })),
        Action::Observe { session, pane, state } => {
            let Some(pane) = pane.0.filter(|_| !session.is_empty() && !state.is_empty()) else {
                bail!("observe requires a session, pane and state");
            };
            return Ok(observe(ledger, &Place { session, pane }, &state));
        }
        Action::Lookup { .. } | Action::List { .. } | Action::Show { .. } => return Ok(None),
    };
    Ok(Some(change))
}

/// Only the owner asks, because the answer goes to the pane that asked.
pub(crate) fn asks_now(request: &Request, update: &Fields, caller: &Caller, now: &ZonedDateTime) -> bool {
    let is_new = update.status.is_some() || update.next_action.is_some();
    let is_put_off = When::is_ahead(&request.snoozed_until, now)
        || update.follow_up.as_deref().is_some_and(|follow_up| When::is_ahead(follow_up, now));
    request.status == Status::WaitingOnMe && is_new && !is_put_off && request.pane.as_ref() == Some(&caller.0.pane)
}

pub(crate) fn owned_by(request: &Request, session: &str, pane: &PaneId) -> bool {
    request.places().any(|place| place.pane == *pane && (session.is_empty() || place.session == session))
}

pub(crate) fn capture_targets(ledger: &Ledger, place: &Place) -> IndexMap<RequestId, ReportId> {
    let linked: Vec<&Request> =
        ledger.requests().filter(|request| owned_by(request, &place.session, &place.pane)).collect();
    if !linked.iter().all(|request| request.is_settled()) {
        return IndexMap::new();
    }
    linked
        .iter()
        .filter_map(|request| Some((RequestId::new(request.id.as_str()), request.latest()?.id.clone())))
        .collect()
}

fn chosen<'request>(request: &'request Request, id: Option<&ReportId>) -> Result<&'request Report> {
    request.report(id).with_context(|| {
        let known: Vec<String> = request.results.iter().map(|result| result.id.to_string()).collect();
        if known.is_empty() {
            format!(
                "{0} has no result yet. Record one with: omt request report {0} --summary TEXT --evidence TEXT",
                request.id
            )
        } else {
            format!("{} has no such result. Its results: {}", request.id, known.join(", "))
        }
    })
}

fn next_id(ledger: &Ledger) -> RequestId {
    let highest: u64 =
        ledger.ids().filter_map(|id| id.as_str().strip_prefix("R-")?.parse().ok()).max().unwrap_or_default();
    RequestId::new(format!("R-{:03}", highest + 1))
}

fn step_change(request: &Request, action: StepAction, context: &Context) -> Result<(StepVerb, StepChange)> {
    let empty =
        |key| StepChange { key, text: None, state: None, owner: None, note: None, updated_at: context.now.clone() };
    let existing = |key: String| {
        if request.steps.iter().any(|step| step.key == key) {
            Ok(key)
        } else {
            let known: Vec<&str> = request.steps.iter().map(|step| step.key.as_str()).collect();
            let known = if known.is_empty() { "none".to_owned() } else { known.join(", ") };
            bail!("unknown step {key} on {}. Its steps: {known}", request.id)
        }
    };
    Ok(match action {
        StepAction::Add { text, details } => {
            let key = format!("s{}", request.step_count + 1);
            let change = StepChange {
                text: Some(text),
                state: Some(details.state.unwrap_or_default()),
                owner: Some(details.owner.unwrap_or_default()),
                note: Some(details.note.unwrap_or_default()),
                ..empty(key)
            };
            (StepVerb::Add, change)
        }
        StepAction::Set { key, text, details } => {
            let key = existing(key)?;
            if text.is_none() && details.state.is_none() && details.owner.is_none() && details.note.is_none() {
                bail!("step set requires at least one field");
            }
            let change =
                StepChange { text, state: details.state, owner: details.owner, note: details.note, ..empty(key) };
            (StepVerb::Set, change)
        }
        StepAction::Done { key } => {
            let state = Some(super::model::StepState::Done);
            (StepVerb::Done, StepChange { state, ..empty(existing(key)?) })
        }
        StepAction::Rm { key } => (StepVerb::Rm, empty(existing(key)?)),
    })
}

/// Reporting the same summary and evidence again is a retry, not a new result.
fn report(
    request: &Request,
    id: &RequestId,
    (summary, summary_local, evidence): (String, String, String),
    context: &Context,
) -> Option<Change> {
    if let Some(known) = matching_report(request, &summary, &evidence) {
        let caption = !summary_local.is_empty() && summary_local != known.summary_local;
        return caption.then(|| Change::Caption {
            id: id.clone(),
            result_id: known.id.clone(),
            summary_ko: summary_local,
        });
    }
    let result = Report {
        id: context.new_report.clone(),
        summary,
        summary_local,
        evidence,
        reported_at: context.now.clone(),
        delivered_at: String::new(),
        seen_at: String::new(),
        captures: std::collections::BTreeMap::new(),
    };
    Some(Change::Report { id: id.clone(), result })
}

pub(crate) fn matching_report<'request>(
    request: &'request Request,
    summary: &str,
    evidence: &str,
) -> Option<&'request Report> {
    request.results.iter().rev().find(|result| result.summary == summary && result.evidence == evidence)
}

fn capture(
    ledger: &Ledger,
    id: RequestId,
    result: &ReportId,
    captured: Option<String>,
    skipped: Option<String>,
    context: &Context,
) -> Result<Option<Change>> {
    let request = ledger.known(&id)?;
    let Some(Caller(place)) = &context.caller else { bail!("record the capture from the assigned pane") };
    if capture_targets(ledger, place).get(&id) != Some(result) {
        bail!("a capture needs the latest acknowledged result and its assigned pane");
    }
    let (status, note) = match (captured, skipped) {
        (Some(note), _) => (CaptureStatus::Captured, note),
        (None, note) => (CaptureStatus::Skipped, note.unwrap_or_default()),
    };
    let current = chosen(request, Some(result))?.captures.get(&place.pane);
    if current.is_some_and(|current| current.status == status && current.note == note) {
        return Ok(None);
    }
    Ok(Some(Change::Capture { id, pane: place.pane.clone(), result_id: result.clone(), status, note }))
}

fn claim_capture(ledger: &Ledger, place: Place) -> Option<Change> {
    let mut targets = capture_targets(ledger, &place);
    targets.retain(|id, result| {
        let report = ledger.get(id).and_then(|request| request.report(Some(result)));
        report.is_some_and(|report| !report.captures.contains_key(&place.pane))
    });
    (!targets.is_empty()).then_some(Change::CapturePrompt { pane: place.pane, targets })
}

pub(crate) fn observe(ledger: &Ledger, place: &Place, state: &str) -> Option<Change> {
    let ids: Vec<RequestId> = ledger
        .requests()
        .filter(|request| owned_by(request, &place.session, &place.pane))
        .filter(|request| request.telemetry.get(&place.pane).is_none_or(|seen| seen.state != state))
        .map(|request| RequestId::new(request.id.as_str()))
        .collect();
    let Place { session, pane } = place.clone();
    (!ids.is_empty()).then(|| Change::Observe { ids, session, pane, state: state.to_owned() })
}
