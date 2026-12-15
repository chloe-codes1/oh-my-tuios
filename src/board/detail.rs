use jiff::ZonedDateTime;

use super::{
    dashboard::View,
    line::{Line, Style},
    text::{clean, readable_time, wrap},
};
use crate::{
    ledger::{CaptureStatus, Report, Request, Status, short},
    time::When,
};

struct Page {
    width: usize,
    lines: Vec<Line>,
}

impl Page {
    fn add(&mut self, text: &str, style: Style) {
        self.lines.extend(wrap(text, self.width).into_iter().map(|part| Line::new(part, style)));
    }

    fn heading(&mut self, text: &str) {
        self.add("", Style::Plain);
        self.add(text, Style::Heading);
    }

    fn fields(&mut self, fields: &[(&str, &str)]) {
        for (label, value) in fields.iter().filter(|(_, value)| !value.is_empty()) {
            self.add(&format!("{label}: {value}"), Style::Plain);
        }
    }
}

pub(super) fn lines(view: &View, request: &Request, now: &ZonedDateTime, width: usize, expanded: bool) -> Vec<Line> {
    let mut page = Page { width, lines: Vec::new() };
    page.add(request.heading(), Style::Heading);
    let status = match request.status {
        Status::Open => "In progress",
        Status::WaitingOnMe => "Decision needed",
        Status::WaitingExternal => "Waiting",
        Status::Done => "Done",
    };
    let unread = request.unseen().count();
    let unread = if unread == 0 { String::new() } else { format!("  ·  Unread: {unread}") };
    page.add(&format!("{}  ·  {status}{unread}", short(&request.id)), Style::Dim);

    if request.status != Status::Done {
        if request.status == Status::WaitingOnMe {
            page.heading("Your decision");
        } else {
            page.heading(&format!("Next action · {}", view.next_actor(request)));
        }
        page.add(if request.next_action.is_empty() { &request.ask } else { &request.next_action }, Style::Plain);
        for (label, value) in [("Due", &request.due), ("Follow up", &request.follow_up)] {
            if !value.is_empty() {
                page.add(&format!("{label}  {}", readable_time(value, now)), Style::Dim);
            }
        }
    }
    if let Some(latest) = request.latest() {
        match request.results.len() {
            1 => page.heading("Result"),
            count => page.heading(&format!("Latest result · {count} reports")),
        }
        page.add(&latest.summary, Style::Plain);
        captures(&mut page, latest);
    }
    if expanded {
        record(&mut page, request, now);
    }
    page.lines
}

fn captures(page: &mut Page, report: &Report) {
    if report.captures.is_empty() {
        return;
    }
    page.heading("Capture before close");
    for capture in report.captures.values() {
        let label = match capture.status {
            CaptureStatus::Captured => "Saved",
            CaptureStatus::Skipped => "Skipped",
            CaptureStatus::Pending => "Pending",
        };
        page.add(&format!("{label} {}", capture.note), Style::Plain);
    }
}

fn record(page: &mut Page, request: &Request, now: &ZonedDateTime) {
    page.heading("Original request");
    page.add(&request.ask, Style::Plain);
    page.fields(&[
        ("Requester", &request.requester),
        ("Session", &request.session),
        ("Due", &readable_time(&request.due, now)),
    ]);
    for (index, report) in request.results.iter().enumerate().rev() {
        page.heading(&format!("Report {} ({})", index + 1, if report.is_seen() { "Read" } else { "Unread" }));
        page.fields(&[
            ("Original summary", &report.summary),
            ("Evidence", &report.evidence),
            ("Reported", &readable_time(&report.reported_at, now)),
            ("Delivered", &readable_time(&report.delivered_at, now)),
        ]);
    }
    if request.recent_events.is_empty() {
        return;
    }
    page.heading("Recent history");
    for event in request.recent_events.iter().rev() {
        let at = match When::parse(&event.at, now.time_zone()) {
            Ok(When::At(moment)) => moment.strftime("%m/%d %H:%M").to_string(),
            _ => clean(&event.at),
        };
        page.add(&format!("{at} {}", history_label(event.action)), Style::Plain);
    }
}

fn history_label(action: &str) -> &str {
    match action {
        "add" => "Request added",
        "assign" => "Owner assigned",
        "update" => "Request updated",
        "report" => "Result reported",
        "deliver" => "Result delivered",
        "seen" => "Result acknowledged",
        "worker" => "Worker updated",
        "snooze" => "Reminder snoozed",
        "reopen" => "Reopened",
        other => other,
    }
}
