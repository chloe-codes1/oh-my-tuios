use std::collections::HashSet;

use jiff::tz::TimeZone;
use serde_json::json;

use super::{
    Snapshot,
    app::{App, Effect, Input},
    dashboard::View,
    detail,
    digest::digest,
    line::Line,
    text::cells,
    untracked::{register, untracked},
};
use crate::{
    config::{Choices, Settings},
    ledger::{PaneId, Place, Report, Request, Status, Store, Worker},
    time::When,
    tuios::{Agent, LivePanes, Tuios},
};

const OWNER: &str = "7f313e40-06a2-4e66-847d-2b602e44a33f";

fn request(id: &str) -> Request {
    Request {
        id: id.to_owned(),
        ask: format!("Ask {id}"),
        session: "work".to_owned(),
        pane: Some(PaneId::new(OWNER)),
        ..Request::default()
    }
}

fn report(summary: &str, seen: bool) -> Report {
    let seen = if seen { "2026-11-30" } else { "" };
    serde_json::from_value(json!({"id": summary, "summary": summary, "evidence": "/tmp/log", "seen_at": seen})).unwrap()
}

fn worker(progress: &str) -> Worker {
    let (name, session) = ("helper".to_owned(), "work".to_owned());
    Worker { name, session, pane: Some(PaneId::new(OWNER)), progress: progress.to_owned() }
}

fn live() -> LivePanes {
    let agent: Agent = serde_json::from_value(json!({"window_id": OWNER, "session": "work"})).unwrap();
    LivePanes::from([(Place { session: "work".to_owned(), pane: PaneId::new(OWNER) }, agent)])
}

fn snapshot_at(now: &str, requests: Vec<Request>, live: Option<LivePanes>) -> Snapshot {
    let zone = TimeZone::get("America/Vancouver").unwrap();
    Snapshot { requests, live, untracked: Vec::new(), now: When::parse(now, &zone).unwrap().start(&zone).unwrap() }
}

fn snapshot(requests: Vec<Request>) -> Snapshot {
    snapshot_at("2026-11-30T09:00", requests, Some(live()))
}

fn view() -> View {
    View { user: "alex".to_owned(), history: false }
}

fn board(snapshot: &Snapshot, width: usize, expanded: &[&str]) -> Vec<Line> {
    view().lines(snapshot, width, &expanded.iter().copied().collect::<HashSet<_>>())
}

fn texts(lines: &[Line]) -> Vec<String> {
    lines.iter().map(Line::text).collect()
}

fn digest_of(snapshot: &Snapshot) -> Vec<String> {
    digest(&snapshot.requests, snapshot.live.as_ref(), &snapshot.untracked, &snapshot.now)
}

#[test]
fn the_digest_puts_the_most_urgent_first() {
    let snapshot = snapshot(vec![
        Request { pane: None, ..request("owner") },
        Request { follow_up: "2026-11-30T19:00".to_owned(), ..request("later") },
        Request { status: Status::WaitingExternal, follow_up: "2026-11-30".to_owned(), ..request("follow") },
        Request { due: "2026-11-30".to_owned(), ..request("today") },
        Request { due: "2026-11-30T15:59Z".to_owned(), ..request("late") },
        Request {
            status: Status::Done,
            results: vec![report("First", false), report("Second", true)],
            next_action: "Chase a reply".to_owned(),
            ..request("result")
        },
        Request { status: Status::WaitingOnMe, next_action: "Choose a plan".to_owned(), ..request("decide") },
        Request { status: Status::WaitingOnMe, follow_up: "2026-12-01".to_owned(), ..request("deferred") },
        Request { status: Status::Done, results: vec![report("Old", true)], ..request("seen") },
    ]);
    assert_eq!(
        digest_of(&snapshot),
        [
            "Open requests: 7",
            "Decision | decide | Ask decide | next: Choose a plan",
            "Unseen result | result | Ask result | First",
            "Overdue | late | Ask late | due 2026-11-30T15:59Z",
            "Due today | today | Ask today | due 2026-11-30",
            "Follow-up | follow | Ask follow | follow-up 2026-11-30",
            "Later today | later | Ask later | follow-up 2026-11-30T19:00",
            "Assign owner | owner | Ask owner",
        ]
    );
}

#[test]
fn a_snoozed_request_is_silent_until_its_time() {
    let until = "2026-11-30T09:30".to_owned();
    let paused = Request {
        status: Status::WaitingOnMe,
        follow_up: until.clone(),
        snoozed_until: until.clone(),
        due: "2026-11-29".to_owned(),
        pane: Some(PaneId::new("gone")),
        ..request("paused")
    };
    assert_eq!(digest_of(&snapshot(vec![paused.clone()])), ["Open requests: 1"]);
    let later = digest_of(&snapshot_at(&until, vec![paused], Some(live())));
    assert!(later[1].starts_with("Decision, Overdue, Follow-up, Reassign owner | paused"), "{later:?}");
}

#[test]
fn an_unreachable_tuios_does_not_mean_a_missing_owner() {
    let lines = digest_of(&snapshot_at("2026-11-30T09:00", vec![request("one")], None));
    assert_eq!(lines, ["Open requests: 1", "Owner liveness unknown (tuios unavailable)"]);
}

#[test]
fn rows_are_grouped_by_what_they_wait_for_and_fill_the_width() {
    let title = "한국어 제목 길이 확인 ".repeat(8);
    let mut requests = vec![
        Request { status: Status::WaitingExternal, ..request("external") },
        request("open"),
        Request { due: "2026-11-30".to_owned(), ..request("today") },
        Request { results: vec![report("ready", false)], ..request("result") },
        Request { status: Status::WaitingOnMe, results: vec![report("ready", false)], ..request("choose") },
        Request { status: Status::Done, results: vec![report("old", true)], ..request("finished") },
    ];
    for request in &mut requests {
        request.title_local.clone_from(&title);
    }
    let snapshot = snapshot(requests);
    for width in [1, 12, 32, 64] {
        let lines = board(&snapshot, width, &[]);
        let rows: Vec<&Line> = lines.iter().filter(|line| line.row.is_some()).collect();
        let order: Vec<&str> = rows.iter().map(|line| line.row.as_ref().unwrap().request.as_str()).collect();
        assert_eq!(order, ["choose", "result", "today", "open", "external"]);
        assert!(rows.iter().all(|line| cells(&line.text()) == width), "{width}: {:?}", texts(&lines));
    }
    let lines = texts(&board(&snapshot, 64, &[]));
    assert_eq!(lines[0], "Decisions (1)");
    assert!(lines[1].starts_with("choose ! decide 한국어") && lines[1].contains('…'), "{}", lines[1]);
    assert!(lines[1].ends_with("work · next: me"), "{}", lines[1]);
}

#[test]
fn a_closed_owner_and_a_snooze_are_visible_on_the_row() {
    let mut paused = Request {
        status: Status::WaitingOnMe,
        follow_up: "2026-12-01".to_owned(),
        pane: Some(PaneId::new("gone")),
        ..request("R-006")
    };
    let row = |request: &Request| board(&snapshot(vec![request.clone()]), 60, &[])[1].text();
    assert!(row(&paused).ends_with("work closed · next: me"));
    paused.snoozed_until.clone_from(&paused.follow_up);
    assert!(row(&paused).contains("◷ snoozed"));
}

#[test]
fn a_result_names_the_next_actor_only_when_it_is_someone_else() {
    let result = |actor: &str| Request { actor: actor.to_owned(), results: vec![report("x", false)], ..request("R-1") };
    let row = |request| board(&snapshot(vec![request]), 64, &[])[1].text();
    assert!(!row(result("Alex")).contains("next:"));
    assert!(row(result("Sam")).contains("next: Sam"));
}

#[test]
fn sub_tasks_show_only_when_their_parent_is_expanded() {
    let requests = vec![
        Request {
            status: Status::Done,
            parent: "R-9".to_owned(),
            results: vec![report("Done", false)],
            workers: vec![worker("checking logs")],
            ..request("R-10")
        },
        Request { status: Status::Done, results: vec![report("Old", true)], ..request("R-9") },
        Request { parent: "R-10".to_owned(), ..request("R-11") },
    ];
    let snapshot = snapshot(requests);
    let folded = texts(&board(&snapshot, 64, &[]));
    assert_eq!(folded.iter().filter(|text| text.contains("R-10") || text.contains("helper")).count(), 0);
    assert!(folded[1].starts_with("R-9 ✓ result"), "{folded:?}");
    let open = texts(&board(&snapshot, 64, &["R-9"]));
    assert!(open[2].starts_with("  └ R-10 ✓ result"), "{open:?}");
    assert!(open[3].starts_with("    + helper  checking logs"), "{open:?}");
    assert!(open.iter().any(|text| text.starts_with("R-11 ")), "a deeper child must not disappear");
}

#[test]
fn details_lead_with_the_outcome_and_hide_internal_ids() {
    let mut result = report("Seven verified", false);
    let capture = json!({"status": "captured", "note": "/tmp/notes.md", "at": ""});
    result.captures.insert(PaneId::new("pane-id"), serde_json::from_value(capture).unwrap());
    let request = Request {
        status: Status::Done,
        title_local: "온콜 교대 등록".to_owned(),
        follow_up: "2026-12-01".to_owned(),
        results: vec![result],
        ..request("R-006")
    };
    let now = snapshot(Vec::new()).now;
    let page = |width, expanded| texts(&detail::lines(&view(), &request, &now, width, expanded));
    let short = page(64, false);
    assert_eq!(short[0], "온콜 교대 등록");
    assert!(short.contains(&"Seven verified".to_owned()) && short.contains(&"Saved /tmp/notes.md".to_owned()));
    let short = short.join("\n");
    assert!(["pane-id", "/tmp/log", "Follow up"].iter().all(|hidden| !short.contains(hidden)), "{short}");
    assert!(page(64, true).contains(&"Evidence: /tmp/log".to_owned()));
    for width in [2, 16, 60] {
        assert!(page(width, true).iter().all(|line| cells(line) <= width));
    }
}

fn app(requests: Vec<Request>) -> App {
    let mut app = App::new(view());
    app.resize(70, 12);
    app.show(snapshot(requests));
    app
}

fn screen(app: &App) -> String {
    texts(&app.frame().lines).join("\n")
}

#[test]
fn keys_reach_a_worker_and_open_its_pane() {
    let mut app = app(vec![Request { workers: vec![worker("testing")], ..request("R-1") }]);
    assert!(!screen(&app).contains("helper"));
    app.handle(Input::Down);
    app.handle(Input::Down);
    assert!(screen(&app).contains("helper"));
    assert!(matches!(app.handle(Input::Enter), Effect::Open(place) if place.pane.as_str() == OWNER));
    assert_eq!(app.handle(Input::Quit), Effect::Quit);
}

#[test]
fn a_click_opens_a_live_pane_or_the_details_of_a_closed_one() {
    let closed = Request { pane: Some(PaneId::new("gone")), next_action: "Read it".to_owned(), ..request("R-1") };
    let mut app = app(vec![closed, request("R-2")]);
    let click = |line, pressed| Input::Pointer { column: 3, line, pressed };
    assert_eq!(app.handle(click(2, false)), Effect::None);
    assert!(matches!(app.handle(click(2, true)), Effect::Open(_)));
    assert_eq!(app.handle(click(1, true)), Effect::None);
    assert!(screen(&app).contains("Read it"));
    assert_eq!(app.handle(Input::Escape), Effect::Refresh);
    assert!(screen(&app).contains("R-2"));
    assert_eq!(app.handle(Input::Enter), Effect::None);
    assert!(screen(&app).contains("Pane already closed"));
}

#[test]
fn a_pinned_request_stays_open_while_another_is_selected() {
    let parent = |id| Request { workers: vec![worker(&format!("for {id}"))], ..request(id) };
    let mut app = app(vec![parent("R-1"), parent("R-2")]);
    app.handle(Input::Space);
    app.handle(Input::Down);
    app.handle(Input::Down);
    assert!(screen(&app).contains("for R-1") && screen(&app).contains("for R-2"));
}

#[test]
fn the_selected_row_stays_on_a_small_screen() {
    let mut app = app((1..30).map(|number| request(&format!("R-{number}"))).collect());
    app.resize(70, 6);
    for _ in 0..25 {
        app.handle(Input::Down);
    }
    let frame = app.frame();
    assert_eq!(frame.lines.len(), 6);
    assert!(frame.lines[frame.highlight.unwrap()].text().starts_with("R-26 "));
}

#[test]
fn a_failed_refresh_shows_the_error_instead_of_old_rows() {
    let mut app = app(vec![request("R-1")]);
    app.fail("invalid ledger record at line 3");
    assert!(screen(&app).contains("line 3") && !screen(&app).contains("R-1"));
}

fn agent(name: &str, more: &serde_json::Value) -> (Place, Agent) {
    let mut record =
        json!({"window_id": name, "session": "work", "name": name, "harness_id": "codex", "state": "idle"});
    record.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let agent: Agent = serde_json::from_value(record).unwrap();
    (Place { session: agent.session.clone(), pane: agent.window_id.clone() }, agent)
}

#[test]
fn only_agents_that_nobody_tracks_are_listed() {
    let live = LivePanes::from([
        agent(OWNER, &json!({})),
        agent("free", &json!({"cwd": "/code/app"})),
        agent("nameless", &json!({"name": "", "cwd": "/code/api"})),
        agent("helper", &json!({"parent": {"window": "free"}})),
        agent("orphan", &json!({"parent": {"window": "closed"}})),
        agent("shell", &json!({"harness_id": "", "state": "none"})),
        agent("boss", &json!({"session": "boss"})),
    ]);
    let names = |requests: &[Request]| -> Vec<String> {
        untracked(requests, &live).iter().map(|agent| agent.window_id.as_str().to_owned()).collect()
    };
    assert_eq!(names(&[request("R-1")]), ["nameless", "free", "orphan"]);
    let helps = Request { pane: None, workers: vec![worker("testing")], ..request("R-1") };
    assert!(!names(&[helps]).contains(&OWNER.to_owned()));
}

#[test]
fn an_untracked_agent_can_be_opened_and_registered_from_the_board() {
    let live = LivePanes::from([agent(OWNER, &json!({})), agent("free", &json!({}))]);
    let mut snapshot = snapshot_at("2026-11-30T09:00", vec![request("R-1")], Some(live));
    snapshot.untracked = untracked(&snapshot.requests, snapshot.live.as_ref().unwrap());
    assert!(digest_of(&snapshot)[1].starts_with("Not in the ledger: work/free"));
    let mut app = App::new(view());
    app.resize(70, 12);
    app.show(snapshot);
    assert_eq!(app.handle(Input::Register), Effect::None, "the selected request is in the ledger");
    app.handle(Input::Down);
    app.handle(Input::Space);
    let free = Place { session: "work".to_owned(), pane: PaneId::new("free") };
    assert_eq!(app.handle(Input::Register), Effect::Register(free.clone()));
    assert_eq!(app.handle(Input::Enter), Effect::Open(free));
}

struct OneAgent;

impl Tuios for OneAgent {
    fn run(&self, _: &[&str]) -> anyhow::Result<String> {
        let agent =
            json!({"window_id": "free", "session": "work", "name": "api", "harness_id": "codex", "state": "idle"});
        Ok(json!({"agents": [agent]}).to_string())
    }
}

#[test]
fn registering_an_agent_records_it_once_with_its_pane() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::new(folder.path().join("requests.jsonl"));
    let settings = Settings::resolve(Choices::default()).unwrap();
    let place = |pane| Place { session: "work".to_owned(), pane: PaneId::new(pane) };
    let register = |pane| register(&place(pane), &store, &OneAgent, &settings);
    assert_eq!(register("free").unwrap(), "Registered api as R-001");
    assert!(register("free").is_err() && register("gone").is_err());
    let requests = store.read().unwrap().into_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!((requests[0].title.as_str(), requests[0].place()), ("api", Some(place("free"))));
}
