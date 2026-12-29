use std::{fs, process::Output};

use serde_json::json;

use crate::home::{Home, succeed, text};

const OWNER: &str = "01234567-0000-4111-8111-000000000001";
const BOSS: &str = "01234567-0000-4111-8111-000000000002";
const QUESTION: &str = "Retry or fix the race? I suggest the fix.";

/// An agent that owns requests. What reaches the person is kept in a file, one call on each line.
struct Agent {
    home: Home,
}

impl Agent {
    fn new() -> Self {
        let home = Home::new();
        home.tool(
            "tuios",
            r#"[ -n "$OFFLINE" ] && { echo "no server" >&2; exit 1; }
case "$1" in
  list-attention) echo "{\"items\": [$WAITING]}";;
  *) { printf '[%s]' "$@"; echo; } >> "$HOME/sent";;
esac
case "$*" in
  *--json*) ;;
  ask-human*) echo "No answer yet" >&2; exit 2;;
esac"#,
        );
        Self { home }
    }

    fn owner_of(&self, ask: &str) -> String {
        succeed(&self.home.run(&["request", "add", ask, "--session", "task", "--pane", OWNER]))
    }

    fn update_with(&self, variables: &[(&str, &str)], id: &str, args: &[&str]) -> Output {
        let mut command = self.home.omt();
        command.env("TUIOS_SESSION", "task").env("TUIOS_PANE_ID", OWNER).env("BOSS_NOW", "2026-12-04T10:00");
        command.envs(variables.iter().copied()).args(["request", "update", id]).args(args).output().unwrap()
    }

    fn update(&self, id: &str, args: &[&str]) {
        let output = self.update_with(&[], id, args);
        succeed(&output);
        assert!(!text(&output).contains("warning"), "{}", text(&output));
    }

    fn sent(&self) -> Vec<String> {
        let file = self.home.path.join("sent");
        let sent = fs::read_to_string(&file).unwrap_or_default();
        fs::remove_file(file).ok();
        sent.lines().map(ToOwned::to_owned).collect()
    }
}

fn decision<'a>(more: &[&'a str]) -> Vec<&'a str> {
    [&["--status", "waiting_on_me", "--next-action", QUESTION], more].concat()
}

#[test]
fn a_decision_reaches_the_inbox_with_the_answers_to_pick() {
    let agent = Agent::new();
    let id = agent.owner_of("Fix the login test");
    agent.update(&id, &decision(&["--option", "Fix it", "-o", "Retry"]));
    let ask = "[ask-human][--no-wait][--json]";
    assert_eq!(agent.sent(), [format!("{ask}[-o][Fix it][-o][Retry][R-001: {QUESTION}]")]);
    agent.update(&id, &["--next-action", "Merge it now?\nI suggest yes."]);
    let answers = "[-o][Do what you suggest][-o][I will answer in your pane]";
    assert_eq!(agent.sent(), [format!("{ask}{answers}[R-001: Merge it now? I suggest yes.]")]);
}

#[test]
fn nobody_is_asked_about_anything_else() {
    let agent = Agent::new();
    let id = agent.owner_of("Fix the login test");
    agent.update(&id, &["--next-action", "Reproduce it"]);
    agent.update(&id, &decision(&["--follow-up", "2026-12-04T16:00"]));
    succeed(&agent.home.run(&["request", "snooze", &id, "--follow-up", "2026-12-05"]));
    agent.update(&id, &decision(&[]));
    assert_eq!(agent.sent(), [""; 0], "it was put off");

    agent.update(&id, &["--follow-up", ""]);
    agent.update(&id, &["--title", "Login test", "--due", "2026-12-04"]);
    succeed(&agent.update_with(&[("TUIOS_PANE_ID", BOSS)], &id, &decision(&[])));
    succeed(&agent.home.run(&[&["request", "update", &id], &decision(&[])[..]].concat()));
    assert_eq!(agent.sent(), [""; 0], "only the pane that waits for the answer asks");

    agent.update(&id, &decision(&["--follow-up", "2026-12-04T09:00"]));
    assert_eq!(agent.sent().len(), 1, "its time has come");
}

#[test]
fn a_question_that_is_too_long_comes_with_its_full_text() {
    let agent = Agent::new();
    let id = agent.owner_of("Fix the login test");
    let question = format!("{}다시 시도할까요, 원인을 고칠까요?", "로그인 테스트가 가끔 실패합니다. ".repeat(5));
    agent.update(&id, &["--status", "waiting_on_me", "--next-action", &question, "-o", "고치기", "-o", "다시 시도"]);
    let sent = agent.sent();
    let short = sent[0].rsplit('[').next().unwrap().trim_end_matches(']');
    assert!(short.starts_with("R-001: 로그인") && short.ends_with('…') && short.len() <= 160, "{short}");
    let message = format!("[send-agent-message][-s][task][-w][human][R-001: {question}");
    assert_eq!(sent[1..], [message, String::new(), "Answers: 고치기 | 다시 시도]".to_owned()]);

    agent.update(&id, &["--next-action", &"가".repeat(3000)]);
    let sent = agent.sent();
    assert!(sent[1].len() < 8000 && sent[2] == "The whole question: omt request show R-001]", "{}", sent[2]);
}

#[test]
fn a_second_decision_does_not_take_the_place_of_the_first() {
    let agent = Agent::new();
    let (first, second) = (agent.owner_of("Fix the login test"), agent.owner_of("Update the packages"));
    let sent = |id: &str, waiting_pane: &str| {
        let waiting = json!({"window": waiting_pane, "summary": format!("{first}: {QUESTION}")}).to_string();
        succeed(&agent.update_with(&[("WAITING", &waiting)], id, &decision(&["-o", "Fix it", "-o", "Retry"])));
        agent.sent().join("\n")
    };
    let question = |id: &str| format!("[ask-human][--no-wait][--json][-o][Fix it][-o][Retry][{id}: {QUESTION}]");
    let message = format!("[send-agent-message][-s][task][-w][human][{second}: {QUESTION}\n\nAnswers: Fix it | Retry]");
    assert_eq!(sent(&second, OWNER), message);
    assert_eq!(sent(&second, BOSS), question(&second), "another pane has a question of its own");
    assert_eq!(sent(&first, OWNER), question(&first), "a changed question takes the place of the old one");
}

#[test]
fn a_decision_is_recorded_when_it_cannot_be_asked() {
    let agent = Agent::new();
    let id = agent.owner_of("Fix the login test");
    let output = agent.update_with(&[("OFFLINE", "1")], &id, &decision(&[]));
    assert!(output.status.success() && text(&output).contains("no server"), "{}", text(&output));
    assert!(
        succeed(&agent.home.run(&["request", "list"]))
            .contains(&format!("[waiting_on_me] Fix the login test\n  Next: {QUESTION}"))
    );
    agent.update(&id, &decision(&[]));
    assert_eq!(agent.sent().len(), 1, "the same command asks again");
}

#[test]
fn answers_without_a_decision_are_refused() {
    let agent = Agent::new();
    let id = agent.owner_of("Fix the login test");
    for args in [&["--status", "open", "--option", "Fix it"][..], &["--option", "Fix it"]] {
        let output = agent.update_with(&[], &id, args);
        assert!(!output.status.success() && text(&output).contains("--status waiting_on_me"), "{}", text(&output));
    }
}
