use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Stdio,
};

use serde_json::{Value, json};

use crate::home::{Home, succeed, text};

const MACOS: bool = cfg!(target_os = "macos");

fn tuios(path: &str) -> String {
    format!("{}/{path}", if MACOS { "Library/Application Support/tuios" } else { ".config/tuios" })
}

struct Mac {
    home: Home,
}

impl Mac {
    fn new() -> Self {
        let home = Home::new();
        for name in ["launchctl", "claude", "codex", "brew"] {
            home.tool(name, "");
        }
        home.tool("tuios", r#"echo '{"windows": []}'"#);
        symlink(env!("CARGO_BIN_EXE_omt"), home.tools().join("omt")).unwrap();
        Self { home }
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.home.run(args);
        succeed(&output);
        text(&output)
    }

    fn fails(&self, args: &[&str]) -> String {
        let output = self.home.run(args);
        assert!(!output.status.success(), "{args:?}");
        text(&output)
    }

    /// Answers questions in a real terminal.
    #[cfg(target_os = "macos")]
    fn type_into(&self, command: &str, answers: &[&str]) -> String {
        let script = r#"
            set timeout 20
            spawn $env(OMT) {*}$env(COMMAND)
            foreach answer [split $env(ANSWERS) "|"] {
                expect "\\] "
                send "$answer\r"
            }
            expect eof
            exit [lindex [wait] 3]
        "#;
        let mut expect = self.home.command("/usr/bin/expect");
        expect.envs([("OMT", env!("CARGO_BIN_EXE_omt")), ("COMMAND", command), ("ANSWERS", &answers.join("|"))]);
        text(&expect.args(["-c", script]).output().unwrap())
    }

    fn path(&self, path: &str) -> PathBuf {
        self.home.path.join(path)
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.path(path)).unwrap()
    }

    fn write(&self, path: &str, text: &str) {
        fs::create_dir_all(self.path(path).parent().unwrap()).unwrap();
        fs::write(self.path(path), text).unwrap();
    }

    fn files(&self) -> BTreeMap<PathBuf, String> {
        fn visit(folder: &Path, found: &mut BTreeMap<PathBuf, String>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() && !path.is_symlink() {
                    visit(&path, found);
                } else {
                    let content = if path.is_symlink() {
                        fs::read_link(&path).unwrap().display().to_string()
                    } else {
                        fs::read_to_string(&path).unwrap()
                    };
                    found.insert(path, content);
                }
            }
        }
        let mut found = BTreeMap::new();
        visit(&self.home.path, &mut found);
        found
    }
}

#[test]
fn install_fills_in_the_settings_for_every_agent() {
    let mac = Mac::new();
    mac.ok(&["install", "--user", "Alex", "--language", "Korean"]);
    assert!(mac.read(".config/oh-my-tuios/boss-flow.md").contains("Use Korean when talking with Alex"));
    for folder in [".claude/skills", ".agents/skills"] {
        assert!(mac.read(&format!("{folder}/spin/SKILL.md")).contains("Alex's request"));
        assert!(mac.path(&format!("{folder}/handoff/SKILL.md")).is_file());
    }
    assert!(mac.read(".codex/AGENTS.md").contains("/.config/oh-my-tuios/boss-flow.md"));
    let calls = mac.home.calls();
    assert!(
        calls.contains("tuios integration install claude-code\n")
            && calls.contains("tuios integration install codex\n")
    );
    let unfilled: Vec<_> = mac.files().into_iter().filter(|(_, content)| content.contains("{{")).collect();
    assert!(unfilled.is_empty(), "{unfilled:?}");
}

#[test]
fn only_the_chosen_modules_and_agents_are_installed() {
    let mac = Mac::new();
    mac.ok(&["install", "look", "--agents", "claude"]);
    assert!(mac.path(&tuios("config.d/50-oh-my-tuios-look.toml")).is_file());
    assert!(!mac.path(&tuios("config.d/50-oh-my-tuios-keys.toml")).exists());
    assert!(!mac.path(".claude").exists());
    mac.ok(&["install", "boss"]);
    assert!(mac.path(".claude/skills/spin/SKILL.md").is_file());
    assert!(!mac.path(".agents").exists() && !mac.path(".codex").exists());
    let settings: Value = serde_json::from_str(&mac.read(".config/oh-my-tuios/config.json")).unwrap();
    assert_eq!(settings["modules"], json!(["look", "boss"]));
}

#[test]
fn a_second_install_changes_nothing() {
    let mac = Mac::new();
    mac.ok(&["install", "look", "keys", "shell", "agents", "boss", "rules", "guards", "--digest-hour", "7"]);
    let before = mac.files();
    mac.ok(&["install"]);
    assert_eq!(mac.files(), before);
}

#[test]
fn a_dry_run_changes_nothing() {
    let mac = Mac::new();
    assert!(
        mac.ok(&["install", "boss", "agents", "plugins", "guards", "--dry-run", "--schedule"]).contains("would write")
    );
    assert!(mac.files().is_empty());
    for change in ["integration install", "bootstrap", "plugin"] {
        assert!(!mac.home.calls().contains(change), "{change}");
    }
    mac.ok(&["install"]);
    let before = mac.files();
    assert!(mac.ok(&["uninstall", "--dry-run"]).contains("would remove"));
    assert_eq!(mac.files(), before);
}

#[test]
fn uninstall_gives_back_the_files_you_had() {
    let mac = Mac::new();
    let theme = tuios("themes/one-dark-green.json");
    let own_config = tuios("config.toml");
    let settings = "{\n  \"model\": \"x\",\n  \"permissions\": {\n    \"allow\": [\n      \"Read\"\n    ]\n  }\n}\n";
    for (path, text) in [
        (".zshrc", "alias ll='ls -l'\n"),
        (".claude/CLAUDE.md", "# Mine\n\n- Be brief.\n"),
        (".claude/settings.json", settings),
        (".codex/config.toml", "model = \"x\"\n\n[tui]\nanimations = false\n"),
        (".agents/skills/handoff/SKILL.md", "my own handoff\n"),
        (&theme, "my own theme"),
        (&own_config, "[startup]\ntiled = false\n"),
    ] {
        mac.write(path, text);
    }
    let before = mac.files();
    mac.ok(&["install", "look", "keys", "shell", "agents", "boss", "rules", "guards"]);
    for path in [".zshrc", ".claude/CLAUDE.md", ".codex/config.toml"] {
        let own = &before[&mac.path(path)];
        assert!(mac.read(path) != *own && mac.read(path).contains(own), "{path}");
    }
    assert!(mac.read(".claude/settings.json").contains("git push"));
    assert_eq!(mac.read(".agents/skills/handoff/SKILL.md"), "my own handoff\n");
    assert_eq!(mac.read(&own_config), "[startup]\ntiled = false\n");
    mac.ok(&["uninstall"]);
    let mut after = mac.files();
    assert!(after.remove(&mac.path(".config/oh-my-tuios/config.json")).is_some(), "the settings stay");
    assert_eq!(after, before);
    assert!(!mac.path(".claude/skills/spin").exists(), "a skill leaves no empty folder");
    assert!(mac.path(".agents/skills/handoff").is_dir());
}

#[test]
fn edits_outside_the_marked_block_survive() {
    let mac = Mac::new();
    mac.write(".zshrc", "one=1\n");
    mac.ok(&["install", "shell"]);
    mac.write(".zshrc", &format!("{}two=2\n", mac.read(".zshrc")));
    mac.ok(&["install"]);
    assert_eq!(mac.read(".zshrc").matches(">>> oh-my-tuios >>>").count(), 1);
    mac.ok(&["uninstall"]);
    assert_eq!(mac.read(".zshrc").split_whitespace().collect::<Vec<_>>(), ["one=1", "two=2"]);
}

#[test]
fn a_linked_dotfile_stays_a_link() {
    let mac = Mac::new();
    mac.write("dotfiles/zshrc", "one=1\n");
    symlink(mac.path("dotfiles/zshrc"), mac.path(".zshrc")).unwrap();
    mac.ok(&["install", "shell"]);
    assert!(mac.path(".zshrc").is_symlink());
    assert!(mac.read("dotfiles/zshrc").contains("oh-my-tuios"));
}

#[test]
fn an_edited_skill_is_backed_up_on_update_and_kept_on_uninstall() {
    let mac = Mac::new();
    mac.ok(&["install"]);
    mac.write(".claude/skills/spin/SKILL.md", "edited once");
    mac.ok(&["install"]);
    let copies: Vec<String> =
        mac.files().into_iter().filter(|(p, _)| p.display().to_string().contains(".bak-")).map(|(_, t)| t).collect();
    assert_eq!(copies, ["edited once"]);
    mac.write(".claude/skills/spin/SKILL.md", "edited twice");
    mac.ok(&["uninstall"]);
    assert_eq!(mac.read(".claude/skills/spin/SKILL.md"), "edited twice");
}

#[test]
fn files_for_an_agent_you_dropped_are_removed() {
    let mac = Mac::new();
    mac.ok(&["install", "--agents", "claude,codex"]);
    mac.ok(&["install", "--agents", "claude"]);
    assert!(mac.path(".claude/skills/spin/SKILL.md").is_file());
    assert!(!mac.path(".agents/skills/spin/SKILL.md").exists() && !mac.path(".codex/AGENTS.md").exists());
}

#[test]
fn your_choice_about_codex_updates_is_respected() {
    let mac = Mac::new();
    mac.write(".codex/config.toml", "check_for_update_on_startup = true\n");
    mac.ok(&["install"]);
    assert_eq!(mac.read(".codex/config.toml"), "check_for_update_on_startup = true\n");
}

#[test]
fn only_our_line_leaves_with_the_old_codex_block() {
    let mac = Mac::new();
    mac.ok(&["install", "agents", "--agents", "codex"]);
    let yours = "[profiles.quiet]\ncheck_for_update_on_startup = false\n";
    let block = "# >>> oh-my-tuios >>>\ncheck_for_update_on_startup = false\n# <<< oh-my-tuios <<<\n";
    mac.write(".codex/config.toml", &format!("{block}{yours}"));
    mac.ok(&["uninstall"]);
    assert_eq!(mac.read(".codex/config.toml"), yours);
}

#[test]
fn a_codex_table_with_the_same_key_is_not_the_setting() {
    let line = "check_for_update_on_startup = false";
    let table = format!("[profiles.quiet]\n{line}\n");
    let old_block = |inside: &str| format!("# >>> oh-my-tuios >>>\n{inside}# <<< oh-my-tuios <<<\n{table}");
    for before in [table.clone(), old_block(&format!("{line}\n")), old_block("")] {
        let mac = Mac::new();
        mac.write(".codex/config.toml", &before);
        mac.ok(&["install", "agents", "--agents", "codex"]);
        let now = mac.read(".codex/config.toml");
        assert!(now.starts_with(line) && now.ends_with(&table) && now.matches(line).count() == 2, "{before}\n{now}");
        mac.ok(&["uninstall"]);
        assert_eq!(mac.read(".codex/config.toml"), table, "{before}");
    }
}

#[test]
fn a_line_that_only_looks_like_a_codex_table_hides_nothing() {
    let yours = "check_for_update_on_startup = true\n";
    for before in ["developer_instructions = \"\"\"\n[Rules]\nBe brief.\n\"\"\"\n", "pairs = [\n  [1, 2],\n]\n"] {
        let mac = Mac::new();
        let config = format!("{before}{yours}[tui]\nnotifications = true\n");
        mac.write(".codex/config.toml", &config);
        mac.ok(&["install", "agents", "--agents", "codex"]);
        assert_eq!(mac.read(".codex/config.toml"), config);
    }
}

#[test]
fn only_missing_plugins_are_added() {
    let mac = Mac::new();
    mac.write(".claude/settings.json", r#"{"enabledPlugins": {"pstack@cursor-plugins": true}}"#);
    mac.write(".codex/config.toml", "[plugins.\"ponytail@ponytail\"]\nenabled = true\n");
    mac.ok(&["install", "plugins"]);
    let calls = mac.home.calls();
    assert!(!calls.contains("claude plugin install pstack@") && !calls.contains("codex plugin add ponytail@"));
    assert!(
        calls
            .contains("claude plugin marketplace add DietrichGebert/ponytail\nclaude plugin install ponytail@ponytail")
    );
    assert!(calls.contains("codex plugin add pstack@cursor-plugins") && !calls.contains("codex plugin add codex@"));
}

#[test]
fn a_plugin_that_fails_does_not_stop_the_install() {
    let mac = Mac::new();
    mac.home.tool("claude", "echo offline >&2; exit 1");
    assert!(mac.ok(&["install", "plugins", "boss"]).contains("was not added to claude: offline"));
    assert!(mac.path(".claude/skills/spin/SKILL.md").is_file());
}

#[test]
fn the_guard_hook_stops_an_unreviewed_codex_pane() {
    let mac = Mac::new();
    mac.ok(&["install", "guards"]);
    let settings: Value = serde_json::from_str(&mac.read(".claude/settings.json")).unwrap();
    let hook = settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap().to_owned();
    let answer = |command: &str| {
        let mut shell = mac.home.command("/bin/sh");
        let mut shell = shell.args(["-c", &hook]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let call = json!({"tool_name": "Bash", "tool_input": {"command": command}});
        shell.stdin.take().unwrap().write_all(call.to_string().as_bytes()).unwrap();
        succeed(&shell.wait_with_output().unwrap())
    };
    let denied: Value = serde_json::from_str(&answer("tuios start-agent codex -s work")).unwrap();
    assert_eq!(denied["hookSpecificOutput"]["permissionDecision"], "deny");
    assert_eq!(answer("tuios start-agent 'codex --approve-for-me' -s work"), "");
}

#[test]
fn the_shell_function_hides_warp_from_tuios() {
    let mac = Mac::new();
    if !Path::new("/bin/zsh").exists() {
        return;
    }
    mac.ok(&["install", "shell"]);
    mac.home.tool("tuios", "env");
    let mut shell = mac.home.command("/bin/zsh");
    shell.envs([("WARP_SESSION", "1"), ("TERM_PROGRAM", "WarpTerminal"), ("KEEP_ME", "yes")]);
    let seen = succeed(&shell.args(["-c", "source ~/.zshrc; tuios ls"]).output().unwrap());
    assert!(seen.contains("KEEP_ME=yes") && !seen.contains("WARP_") && !seen.contains("TERM_PROGRAM"), "{seen}");
}

#[test]
#[cfg(target_os = "macos")]
fn the_schedule_is_reloaded_only_when_it_changes_and_never_closes_panes() {
    let mac = Mac::new();
    let loads = || mac.home.calls().matches("launchctl bootstrap").count();
    mac.ok(&["install", "--schedule", "--digest-hour", "7"]);
    let digest = mac.read("Library/LaunchAgents/oh-my-tuios.digest.plist");
    assert!(digest.contains("<string>tick</string>") && digest.contains("<integer>7</integer>"), "{digest}");
    assert!(digest.contains(&format!("<string>{}/omt</string>", mac.home.tools().display())), "{digest}");
    assert!(!mac.read("Library/LaunchAgents/oh-my-tuios.reap.plist").contains("--close"));
    assert_eq!(loads(), 2);
    mac.ok(&["install"]);
    assert_eq!(loads(), 2);
    mac.ok(&["install", "--digest-hour", "8"]);
    assert_eq!(loads(), 3);
    mac.ok(&["uninstall"]);
    assert_eq!(fs::read_dir(mac.path("Library/LaunchAgents")).unwrap().count(), 0);
}

#[test]
fn doctor_says_what_is_missing_and_how_to_fix_it() {
    let mac = Mac::new();
    mac.ok(&["install"]);
    fs::remove_file(mac.home.tools().join("tuios")).unwrap();
    assert!(mac.fails(&["doctor"]).contains("FAIL  tuios is missing. Run brew install tuios"));
    mac.home.tool("tuios", r#"echo '{"windows": [{"window_id": "a", "custom_name": "boss", "agent_state": "idle"}]}'"#);
    mac.home.tool("codex", r#"case "$*" in *untrusted*) exit 2;; esac"#);
    let report = mac.ok(&["doctor"]);
    assert!(
        report.contains("ok    An agent runs in the boss pane") && report.contains("warn  The boss cannot open Codex")
    );
}

#[test]
#[cfg(target_os = "macos")]
fn setup_installs_only_the_programs_that_are_missing() {
    let mac = Mac::new();
    let tuios = mac.home.tools().join("tuios");
    fs::remove_file(&tuios).unwrap();
    let tuios = tuios.display();
    let script = format!(
        r#"[ -n "$HOMEBREW_NO_ASK" ] || [ "$1" = list ] || exit 1
case "$*" in "list "*) exit 1;; "install tuios") printf '#!/bin/sh\n' > '{tuios}'; chmod +x '{tuios}';; esac"#
    );
    mac.home.tool("brew", &script);
    mac.ok(&["setup", "--yes", "--user", "Alex"]);
    let calls = mac.home.calls();
    assert!(calls.contains("brew install tuios\n") && calls.contains("--cask font-jetbrains-mono-nerd-font\n"));
    assert!(!calls.contains("--cask claude-code"));
    assert!(mac.path(".claude/skills/spin/SKILL.md").is_file());
    assert!(!mac.path(".claude/settings.json").exists(), "the guards are never added without a yes");
}

#[test]
fn setup_needs_a_person_or_yes() {
    let mac = Mac::new();
    mac.fails(&["setup"]);
    assert!(mac.files().is_empty());
}

#[test]
fn the_boss_is_opened_once() {
    let mac = Mac::new();
    assert!(mac.fails(&["boss"]).contains("omt install boss"));
    mac.ok(&["install"]);
    mac.ok(&["boss"]);
    let calls = mac.home.calls();
    assert!(calls.contains("tuios start-agent claude -s boss --name boss") && calls.contains("board -- "), "{calls}");
    fs::remove_file(mac.home.log()).unwrap();
    let windows = json!({"windows": [{"window_id": "a", "custom_name": "boss", "agent_state": "idle"},
                                     {"window_id": "b", "custom_name": "board"}]});
    mac.home.tool("tuios", &format!("echo '{windows}'"));
    mac.ok(&["boss"]);
    assert!(!mac.home.calls().contains("start-agent") && !mac.home.calls().contains("new-window"));
}

#[test]
fn wrong_settings_are_refused_before_anything_changes() {
    let mac = Mac::new();
    for wrong in [["--digest-hour", "24"], ["--timezone", "Mars/Base"], ["--agents", "nonsense"], ["nonsense", "look"]]
    {
        mac.fails(&["install", wrong[0], wrong[1]]);
    }
    assert!(mac.files().is_empty());
}

#[test]
fn any_supported_agent_can_run_the_boss_and_do_the_work() {
    let mac = Mac::new();
    mac.home.tool("opencode", "");
    mac.home.tool("cursor-agent", "echo Not logged in");
    let output = mac.ok(&["install", "boss", "agents", "rules", "plugins", "guards", "--agents", "opencode,cursor"]);
    assert_eq!(output.matches(".agents/skills/spin/SKILL.md").count(), 1, "{output}");
    assert!(mac.read(".config/opencode/AGENTS.md").contains("boss-flow.md"));
    assert!(!mac.path(".claude").exists() && !mac.path(".codex").exists());
    mac.ok(&["boss"]);
    let calls = mac.home.calls();
    for call in [
        "tuios integration install opencode\n",
        "tuios integration install cursor-agent\n",
        "tuios start-agent opencode -s boss",
    ] {
        assert!(calls.contains(call), "{call}: {calls}");
    }
    assert!(calls.contains("--no-wait -- --prompt You are the boss."), "{calls}");
    assert!(!calls.contains("plugin"), "{calls}");
    let report = mac.fails(&["doctor"]);
    assert!(report.contains("FAIL  cursor-agent is not logged in"), "{report}");
    assert!(!report.contains("opencode is logged in") && !report.contains("opencode is not logged in"), "{report}");
}

/// `OpenCode` reads the Claude instructions only while it has no global file of its own.
#[test]
fn opencode_keeps_reading_the_claude_instructions_you_have() {
    let mac = Mac::new();
    mac.write(".claude/CLAUDE.md", "# Mine\n");
    mac.ok(&["install", "boss", "--agents", "opencode"]);
    assert!(mac.read(".claude/CLAUDE.md").contains("boss-flow.md"));
    assert!(!mac.path(".config/opencode/AGENTS.md").exists());
    let before = mac.files();
    mac.ok(&["install", "--agents", "claude,opencode"]);
    assert_eq!(mac.read(".claude/CLAUDE.md").matches("boss-flow.md").count(), 1);
    mac.ok(&["install", "--agents", "opencode"]);
    assert_eq!(mac.files(), before);
}

#[test]
#[cfg(target_os = "macos")]
fn setup_asks_which_agent_runs_the_boss_and_which_does_the_work() {
    let mac = Mac::new();
    mac.home.tool("pi", "");
    mac.type_into("setup", &["", "", "pi, claude", "claude --model sonnet", "n", "n", "n", "n"]);
    let settings: Value = serde_json::from_str(&mac.read(".config/oh-my-tuios/config.json")).unwrap();
    assert_eq!(settings["agents"], json!(["pi", "claude"]));
    assert_eq!(settings["agent_command"], "claude --model sonnet");
}

#[test]
#[cfg(target_os = "macos")]
fn setup_asks_again_after_a_typo() {
    let mac = Mac::new();
    mac.type_into("setup", &["Alex", "", "claude, gemini", "claude", "", "n", "n", "n", "n"]);
    let settings: Value = serde_json::from_str(&mac.read(".config/oh-my-tuios/config.json")).unwrap();
    assert_eq!((&settings["user_name"], &settings["agents"]), (&json!("Alex"), &json!(["claude"])));
}

#[test]
#[cfg(target_os = "macos")]
fn setup_remembers_your_answers_when_a_program_cannot_be_installed() {
    let mac = Mac::new();
    mac.home.tool("brew", "exit 1");
    mac.fails(&["setup", "--yes", "--user", "Alex", "--language", "Korean"]);
    mac.home.tool("brew", "");
    mac.ok(&["setup", "--yes"]);
    assert!(mac.read(".config/oh-my-tuios/boss-flow.md").contains("Use Korean when talking with Alex"));
}

#[test]
#[cfg(target_os = "macos")]
fn setup_does_not_add_a_module_you_said_no_to_before() {
    let mac = Mac::new();
    mac.ok(&["install", "look"]);
    mac.ok(&["setup", "--yes"]);
    assert!(!mac.home.calls().contains("plugin"));
}

#[test]
fn one_module_can_be_removed() {
    let mac = Mac::new();
    mac.write(".claude/settings.json", "{}\n");
    mac.ok(&["install", "look", "boss", "--schedule"]);
    let without = mac.files();
    mac.ok(&["install", "keys", "guards", "rules"]);
    let with = mac.files();
    assert!(mac.ok(&["uninstall", "keys", "guards", "rules", "--dry-run"]).contains("would remove"));
    assert_eq!(mac.files(), with);
    mac.ok(&["uninstall", "keys", "guards", "rules"]);
    assert_eq!(mac.files(), without);
    assert!(mac.fails(&["uninstall", "keys"]).contains("keys is not installed"));
    mac.ok(&["uninstall", "boss"]);
    assert!(!mac.path("Library/LaunchAgents/oh-my-tuios.digest.plist").exists());
    assert!(!mac.path(".claude/skills/spin").join("SKILL.md").exists());
    mac.ok(&["uninstall", "look"]);
    assert!(!mac.path(".config/oh-my-tuios/manifest.json").exists());
}

#[test]
fn doctor_names_a_skill_of_yours_that_hides_ours() {
    let mac = Mac::new();
    mac.write(".claude/skills/done/SKILL.md", "my own done\n");
    mac.ok(&["install", "boss", "--agents", "claude"]);
    let report = mac.ok(&["doctor"]);
    assert!(report.contains("warn") && report.contains(".claude/skills/done/SKILL.md"), "{report}");
    assert!(!report.contains("skills/spin"), "{report}");
}

#[test]
fn variables_from_warp_do_not_reach_tuios() {
    let mac = Mac::new();
    mac.ok(&["install"]);
    mac.home.tool("tuios", &format!("env >> '{}'\necho '{{\"windows\": []}}'", mac.path("seen").display()));
    let variables = [("WARP_SESSION", "1"), ("TERM_PROGRAM", "WarpTerminal"), ("KEEP_ME", "yes")];
    succeed(&mac.home.omt().arg("boss").envs(variables).output().unwrap());
    succeed(&mac.home.omt().args(["install", "agents"]).envs(variables).output().unwrap());
    let seen = mac.read("seen");
    assert!(seen.contains("KEEP_ME=yes") && !seen.contains("WARP_") && !seen.contains("TERM_PROGRAM"), "{seen}");
}

#[test]
#[cfg(target_os = "macos")]
fn the_boss_opens_at_once_in_a_terminal() {
    let mac = Mac::new();
    mac.ok(&["install"]);
    mac.ok(&["boss"]);
    assert!(!mac.home.calls().contains("tuios attach"));
    let mut expect = mac.home.command("/usr/bin/expect");
    expect.env("OMT", env!("CARGO_BIN_EXE_omt")).args(["-c", "spawn $env(OMT) boss; expect eof"]);
    succeed(&expect.output().unwrap());
    assert!(mac.home.calls().ends_with("tuios attach boss\n"), "{}", mac.home.calls());
}

#[test]
fn the_boss_starts_with_the_permissions_you_chose() {
    let mac = Mac::new();
    mac.home.tool("codex", r#"case "$*" in *untrusted*) exit 2;; esac"#);
    mac.ok(&["install"]);
    assert!(mac.ok(&["doctor"]).contains("warn  The boss cannot open Codex"));
    mac.ok(&["install", "--boss-command", "claude --permission-mode acceptEdits"]);
    assert!(!mac.ok(&["doctor"]).contains("cannot open Codex"));
    mac.ok(&["boss"]);
    assert!(mac.home.calls().contains("start-agent claude --permission-mode acceptEdits -s boss"));
    mac.ok(&["install", "--agents", "codex"]);
    mac.ok(&["boss"]);
    assert!(mac.home.calls().contains("start-agent codex -s boss"), "a command for another agent is not used");
}

#[test]
fn a_claude_boss_may_read_its_instructions_but_not_change_them() {
    let mac = Mac::new();
    mac.ok(&["install"]);
    mac.ok(&["boss"]);
    let calls = mac.home.calls();
    assert!(calls.contains(" -- --allowedTools=Read(//") && calls.contains("/.config/oh-my-tuios/**)"), "{calls}");
    assert!(!calls.contains("--add-dir"), "{calls}");
    fs::remove_file(mac.home.log()).unwrap();
    mac.ok(&["install", "--agents", "codex"]);
    mac.ok(&["boss"]);
    assert!(!mac.home.calls().contains("--allowedTools"), "only Claude has this option");
}

#[test]
#[cfg(target_os = "macos")]
fn setup_widens_the_boss_only_after_a_yes() {
    for (answer, command) in [("", Value::Null), ("y", json!("claude --permission-mode acceptEdits"))] {
        let mac = Mac::new();
        mac.type_into("setup", &["", "", "claude, codex", "", answer, "n", "n", "n", "n"]);
        let settings: Value = serde_json::from_str(&mac.read(".config/oh-my-tuios/config.json")).unwrap();
        assert_eq!(settings["boss_command"], command);
    }
}

#[test]
fn removing_one_module_leaves_the_others_alone() {
    let mac = Mac::new();
    mac.ok(&["install", "shell", "look", "agents", "plugins", "guards", "boss", "--schedule"]);
    mac.write(".config/oh-my-tuios/oh-my-tuios.zsh", "edited\n");
    fs::remove_file(mac.home.log()).unwrap();
    mac.ok(&["uninstall", "look"]);
    assert_eq!(mac.read(".config/oh-my-tuios/oh-my-tuios.zsh"), "edited\n");
    assert!(!mac.path(&tuios("config.d/50-oh-my-tuios-look.toml")).exists());
    assert_eq!(mac.home.calls(), "", "removing a module starts nothing");
}

#[test]
fn uninstall_works_without_readable_settings() {
    let mac = Mac::new();
    mac.ok(&["install", "shell"]);
    mac.write(".config/oh-my-tuios/config.json", "{\n");
    mac.ok(&["uninstall"]);
    assert!(!mac.path(".zshrc").exists());
}

#[test]
fn uninstall_gives_back_the_same_bytes() {
    for own in ["mine", "mine\n", "mine\n\n\n", "\nmine"] {
        let mac = Mac::new();
        mac.write(".zshrc", own);
        mac.write(".codex/config.toml", own);
        mac.ok(&["install"]);
        mac.ok(&["install", "--user", "Alex"]);
        mac.ok(&["uninstall"]);
        assert_eq!((mac.read(".zshrc").as_str(), mac.read(".codex/config.toml").as_str()), (own, own));
    }
    let mac = Mac::new();
    mac.write(".zshrc", "one=1");
    mac.ok(&["install", "shell"]);
    mac.write(".zshrc", &format!("{}two=2\n", mac.read(".zshrc")));
    mac.ok(&["uninstall"]);
    assert_eq!(mac.read(".zshrc"), "one=1\ntwo=2\n");
}

#[test]
#[cfg(target_os = "macos")]
fn setup_remembers_whether_you_wanted_the_schedule() {
    for (answer, jobs) in [("n", false), ("y", true)] {
        let mac = Mac::new();
        mac.home.tool("brew", "exit 1");
        mac.type_into("setup --agents pi --agent-command pi", &["", "", "n", answer, "y"]);
        mac.home.tool("brew", "");
        mac.ok(&["setup", "--yes"]);
        assert_eq!(mac.path("Library/LaunchAgents/oh-my-tuios.digest.plist").exists(), jobs, "{answer}");
    }
}

#[test]
fn a_hook_you_added_next_to_ours_survives_uninstall() {
    let mac = Mac::new();
    mac.ok(&["install", "guards"]);
    let mut settings: Value = serde_json::from_str(&mac.read(".claude/settings.json")).unwrap();
    let own = json!({"type": "command", "command": "echo mine"});
    settings["hooks"]["PreToolUse"][0]["hooks"].as_array_mut().unwrap().push(own.clone());
    mac.write(".claude/settings.json", &settings.to_string());
    mac.ok(&["install"]);
    mac.ok(&["uninstall"]);
    let settings: Value = serde_json::from_str(&mac.read(".claude/settings.json")).unwrap();
    assert_eq!(settings, json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [own]}]}}));
}

#[test]
fn the_shell_module_works_in_a_home_folder_with_special_characters() {
    if !Path::new("/bin/zsh").exists() {
        return;
    }
    let mac = Mac::new();
    let home = mac.path("cash$box it's");
    fs::create_dir(&home).unwrap();
    succeed(&mac.home.omt().env("HOME", &home).args(["install", "shell"]).output().unwrap());
    let mut shell = mac.home.command("/bin/zsh");
    succeed(&shell.env("HOME", &home).args(["-fc", "source ~/.zshrc && whence -f tuios"]).output().unwrap());
}

#[test]
fn doctor_does_not_call_the_boss_missing_when_tuios_cannot_answer() {
    let mac = Mac::new();
    mac.ok(&["install", "boss"]);
    mac.home.tool("tuios", "echo 'no daemon' >&2; exit 1");
    let report = mac.ok(&["doctor"]);
    assert!(report.contains("warn  Could not check the boss pane"), "{report}");
    assert!(!report.contains("No boss pane"), "{report}");
}

#[test]
fn the_working_rules_name_you_and_your_language() {
    let mac = Mac::new();
    mac.ok(&["install", "rules", "--agents", "claude", "--user", "Alex", "--language", "Korean"]);
    let rules = mac.read(".claude/CLAUDE.md");
    assert!(rules.contains("Talk to Alex in Korean"), "{rules}");
    assert!(!rules.contains("{{"), "{rules}");
}

#[test]
fn settings_that_codex_adds_later_are_never_removed() {
    let theirs = "\n[plugins.\"a@b\"]\nenabled = true\n";
    let line = "check_for_update_on_startup = false";
    let by_an_older_version = format!("# >>> oh-my-tuios >>>\n{line}\n{theirs}# <<< oh-my-tuios <<<\n");
    for older in [false, true] {
        let mac = Mac::new();
        let path = mac.path(".codex/config.toml");
        mac.ok(&["install", "agents", "--agents", "codex"]);
        let ours = mac.read(".codex/config.toml");
        assert!(ours.starts_with(line), "{ours}");
        fs::write(&path, if older { by_an_older_version.clone() } else { format!("{ours}{theirs}") }).unwrap();
        mac.ok(&["install"]);
        assert_eq!(mac.read(".codex/config.toml"), format!("{ours}{theirs}"));
        assert!(!mac.ok(&["install", "--dry-run"]).contains("config.toml"), "a second run changes nothing");
        mac.ok(&["uninstall"]);
        assert_eq!(mac.read(".codex/config.toml"), theirs);
    }
}

#[test]
fn a_new_agent_gets_its_integration_before_its_first_run() {
    let mac = Mac::new();
    let script =
        r#"case "$3" in codex) ls "$HOME/.codex";; cursor-agent) ls "$HOME/.cursor";; pi) ls "$HOME/.pi/agent";; esac"#;
    mac.home.tool("tuios", script);
    for program in ["cursor-agent", "pi"] {
        mac.home.tool(program, "");
    }
    let output = mac.ok(&["install", "agents", "--agents", "codex,cursor,pi"]);
    assert!(!output.contains("warning"), "{output}");
}
