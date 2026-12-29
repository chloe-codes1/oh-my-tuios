use std::fs;

use crate::home::{Home, succeed};

const AGENT: &str = "01234567-0000-4111-8111-000000000001";

#[test]
fn a_handoff_that_fails_leaves_its_reason_in_the_request() {
    let home = Home::new();
    let settings = home.path.join(".config/oh-my-tuios");
    fs::create_dir_all(&settings).unwrap();
    fs::write(settings.join("task-brief.md"), "Rules").unwrap();
    home.tool(
        "tuios",
        r#"relay=01234567-0000-4111-8111-000000000002
case "$1" in
  list-agents) echo '{"agents": [{"window_id": "01234567-0000-4111-8111-000000000001"}]}';;
  list-windows) echo "{\"windows\": [{\"window_id\": \"$relay\", \"custom_name\": \"handoff-r-001\"}]}";;
  new-window)
    while [ "$1" != -- ]; do shift; done
    shift
    TUIOS_PANE_ID=$relay "$@" > /dev/null 2>&1
    echo "$relay";;
  ask-agent)
    echo 'ask-agent failed: the target agent is waiting on an approval, and text typed now would answer it: approve Bash: make.' >&2
    echo 'Most likely cause: Nothing was typed. Read the prompt with peek-prompt.' >&2
    exit 1;;
esac"#,
    );
    let id = succeed(&home.run(&["request", "add", "Fix the login", "--next-action", "Fix it"]));
    succeed(&home.run(&["spin", &id, "--session", "work", "--reuse-pane", AGENT]));
    let request = succeed(&home.run(&["request", "show", &id]));
    let next = "next_action: Check the handoff to work/01234567: ask-agent failed: \
                the target agent is waiting on an approval, and text typed now would answer it: approve Bash: make. \
                Fix it\n";
    assert!(request.contains(next), "{request}");
}
