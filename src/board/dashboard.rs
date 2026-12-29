use std::collections::{HashMap, HashSet};

use jiff::ZonedDateTime;

use super::{
    Signal, Snapshot, is_snoozed,
    line::{Group, Key, Line, Row, Span, Style},
    signals,
    text::{cells, clean, fit, pad},
    untracked::label,
};
use crate::{
    ledger::{Place, Request, Status, short},
    tuios::{Agent, LivePanes},
};

pub(super) struct View {
    pub(super) user: String,
    pub(super) history: bool,
}

impl View {
    pub(super) fn next_actor(&self, request: &Request) -> String {
        let actor = clean(&request.actor);
        match (actor.to_lowercase().as_str(), request.status) {
            ("", Status::WaitingOnMe) => "me".to_owned(),
            ("", Status::WaitingExternal) => "external".to_owned(),
            ("" | "task boss", _) => "owner".to_owned(),
            ("pr reviewer", _) => "reviewer".to_owned(),
            (name, _) if name == self.user => "me".to_owned(),
            _ => actor,
        }
    }

    /// A new result is for the user to read, so naming the user or a boss next to it says nothing.
    fn actor_is_implied(&self, request: &Request) -> bool {
        let actor = clean(&request.actor).to_lowercase();
        matches!(actor.as_str(), "" | "me" | "task boss" | "boss") || actor == self.user
    }

    pub(super) fn lines(&self, snapshot: &Snapshot, width: usize, expanded: &HashSet<&str>) -> Vec<Line> {
        let canvas = Canvas { view: self, live: snapshot.live.as_ref(), now: &snapshot.now, width };
        let children = children(&snapshot.requests);
        let nested: HashSet<&str> = children.values().flatten().map(|child| child.id.as_str()).collect();
        let children_of = |request: &Request| children.get(request.id.as_str()).map_or(&[][..], Vec::as_slice);

        let mut groups: HashMap<Group, Vec<&Request>> = HashMap::new();
        for request in snapshot.requests.iter().filter(|request| !nested.contains(request.id.as_str())) {
            let group = std::iter::once(request)
                .chain(children_of(request).iter().copied())
                .map(|member| group(member, canvas.live, canvas.now))
                .filter(|group| self.history || *group != Group::Done)
                .min();
            if let Some(group) = group {
                groups.entry(group).or_default().push(request);
            }
        }

        let mut lines = Vec::new();
        for group in Group::ALL {
            let Some(members) = groups.get(&group) else { continue };
            lines.push(Line::new(format!("{} ({})", group.title(), members.len()), Style::Section(group)));
            for request in members {
                lines.push(canvas.request(request, group, None));
                if !expanded.contains(request.id.as_str()) {
                    continue;
                }
                lines.extend(canvas.workers(request, None));
                for child in children_of(request) {
                    lines.push(canvas.request(child, self::group(child, canvas.live, canvas.now), Some(request)));
                    lines.extend(canvas.workers(child, Some(request)));
                }
            }
        }
        if !snapshot.untracked.is_empty() {
            let title = format!("Not In The Ledger ({})  a register", snapshot.untracked.len());
            lines.push(Line::new(fit(&title, width), Style::Heading));
            lines.extend(snapshot.untracked.iter().map(|agent| canvas.untracked(agent)));
        }
        if canvas.live.is_none() {
            lines.push(Line::new("Pane status unavailable", Style::Plain));
        }
        if groups.is_empty() && snapshot.untracked.is_empty() {
            lines.push(Line::new("No requests to show", Style::Plain));
        }
        lines
    }
}

/// Only one level nests, so a cycle of parents cannot hide a request.
fn children(requests: &[Request]) -> HashMap<&str, Vec<&Request>> {
    let parents: HashMap<&str, &str> =
        requests.iter().map(|request| (request.id.as_str(), request.parent.as_str())).collect();
    let mut children: HashMap<&str, Vec<&Request>> = HashMap::new();
    for request in requests.iter().filter(|request| request.parent != request.id) {
        let parent = request.parent.as_str();
        if parents.get(parent).is_some_and(|grandparent| !parents.contains_key(grandparent)) {
            children.entry(parent).or_default().push(request);
        }
    }
    children
}

fn group(request: &Request, live: Option<&LivePanes>, now: &ZonedDateTime) -> Group {
    let found = signals(request, live, now);
    let has = |signal| found.contains(&signal);
    if request.status == Status::WaitingOnMe && !is_snoozed(request, now) {
        Group::Decisions
    } else if has(Signal::UnseenResult) {
        Group::UnreadResults
    } else if [Signal::Overdue, Signal::DueToday, Signal::FollowUp, Signal::LaterToday].into_iter().any(has) {
        Group::Due
    } else {
        match request.status {
            Status::Done => Group::Done,
            Status::WaitingExternal => Group::Waiting,
            Status::Open | Status::WaitingOnMe => Group::InProgress,
        }
    }
}

fn absence(place: Option<&Place>, live: Option<&LivePanes>) -> Option<&'static str> {
    match (place, live) {
        (None, _) => Some("unassigned"),
        (Some(place), Some(live)) if !live.contains_key(place) => Some("closed"),
        _ => None,
    }
}

struct Canvas<'board> {
    view: &'board View,
    live: Option<&'board LivePanes>,
    now: &'board ZonedDateTime,
    width: usize,
}

impl Canvas<'_> {
    fn untracked(&self, agent: &Agent) -> Line {
        let text = format!("{}  {} {}  {}", label(agent), agent.harness_id, agent.state, clean(&agent.session));
        let mut line = Line::new(fit(&clean(&text), self.width), Style::Plain);
        line.row = Some(Row {
            key: Key::Untracked(agent.window_id.clone()),
            request: String::new(),
            family: String::new(),
            place: Some(Place { session: agent.session.clone(), pane: agent.window_id.clone() }),
            group: None,
        });
        line
    }

    fn request(&self, request: &Request, group: Group, parent: Option<&Request>) -> Line {
        let place = request.place();
        let absent = absence(place.as_ref(), self.live);
        let session = fit(&clean(&request.session), (self.width / 5).max(5));
        let mut right = [session.as_str(), absent.unwrap_or_default()].join(" ").trim().to_owned();
        if group != Group::Done && !(group == Group::UnreadResults && self.view.actor_is_implied(request)) {
            let actor = fit(&self.view.next_actor(request), (self.width / 6).max(4));
            right = format!("{right} · next: {actor}");
        }
        let tone = match (group, request.status) {
            (Group::Due, Status::WaitingExternal) => Group::Waiting,
            _ => group,
        };
        let badge = match (group, request.status) {
            (Group::InProgress, Status::WaitingOnMe) => "◷ snoozed",
            _ => tone.badge(),
        };

        let name = format!("{}{} ", if parent.is_some() { "  └ " } else { "" }, short(&request.id));
        let free = self.width.saturating_sub(cells(&name) + cells(badge) + 1);
        let right = fit(&right, free.saturating_sub(5));
        let space = free.saturating_sub(cells(&right) + 1);
        let words = clean(request.heading());
        let mut title = fit(&words, space);
        if title.ends_with('…') && words.split(' ').next().is_some_and(|word| cells(word) >= space) {
            title = fit("……", space.min(1));
        }
        let plain = if tone == Group::Done { Style::Dim } else { Style::Plain };
        let span = |text: String, style| Span { text, style };
        let mut line = Line {
            spans: vec![
                span(name, plain),
                span(badge.to_owned(), Style::Badge(tone)),
                span(format!(" {}", pad(&title, free - cells(&right))), plain),
                span(right, if absent.is_some() { Style::Dim } else { plain }),
            ],
            row: None,
        }
        .clip(self.width);
        line.row = Some(Row {
            key: Key::Request(request.id.clone()),
            request: request.id.clone(),
            family: parent.unwrap_or(request).id.clone(),
            place,
            group: Some(tone),
        });
        line
    }

    fn workers(&self, request: &Request, parent: Option<&Request>) -> impl Iterator<Item = Line> {
        let indent = if parent.is_some() { "    " } else { "  " };
        request.workers.iter().map(move |worker| {
            let place = worker.place();
            let absent = absence(place.as_ref(), self.live);
            let name = clean(&worker.name);
            let progress = clean(&worker.progress);
            let doing = if progress.is_empty() { progress } else { format!("{progress}  · ") };
            let session = clean(&worker.session);
            let location = [session.as_str(), absent.unwrap_or_default()].join(" ");
            let text = format!("{indent}+ {name}  {doing}{}", location.trim());
            let style = if absent.is_some() { Style::Dim } else { Style::Plain };
            let mut line = Line::new(fit(&text, self.width), style);
            line.row = Some(Row {
                key: Key::Worker { request: request.id.clone(), name: worker.name.clone() },
                request: request.id.clone(),
                family: parent.unwrap_or(request).id.clone(),
                place,
                group: None,
            });
            line
        })
    }
}
