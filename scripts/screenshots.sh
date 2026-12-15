#!/bin/bash
# Draws docs/images from made-up data, in a temporary home with its own tuios daemons.
# Nothing is read from your home folder, your sessions or your ledger.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
tuios=$(command -v tuios)
root=$(mktemp -d /tmp/omt-demo.XXXXXX)
home=$root/alex
mkdir -p "$home/app/src" "$home/app/tests" "$root/bin"
touch "$home/app/Cargo.toml" "$home/app/README.md"
stage() { demo env HOME="$root/stage" "$tuios" --server omt-stage "$@"; }
demo() {
  env -i HOME="$home" USER=alex LOGNAME=alex SHELL=/bin/zsh TERM=xterm-256color COLORTERM=truecolor LANG=en_US.UTF-8 TZ=UTC \
    PATH="$root/bin:/usr/bin:/bin" TUIOS_ALLOW_NESTED=1 "$@"
}
cleanup() {
  stage kill-server >/dev/null 2>&1 || true
  demo tuios kill-server >/dev/null 2>&1 || true
  rm -rf "$root"
}
trap cleanup EXIT

cargo build --quiet --release --manifest-path "$repo/Cargo.toml"
cp "$repo/target/release/omt" "$root/bin/omt"
cat > "$root/bin/tuios" <<SH
#!/bin/sh
exec "$tuios" --server omt-demo "\$@"
SH
cat > "$root/bin/claude" <<'SH'
#!/bin/bash
clear
case "${BOSS_REQUEST_ID:-$1}" in
  audit) printf '\n  \033[1mWorker: audit\033[0m\n\n  Checking each package against the\n  list of known problems.\n\n  9 of 14 checked\n' ;;
  tests) printf '\n  \033[1mWorker: tests\033[0m\n\n  \033[2m$\033[0m cargo test\n  running 212 tests\n' ;;
  R-003) printf '\n  \033[1mTask boss R-003\033[0m\n\n  Goal: no known security problems.\n  Must not change: the public API.\n\n  \033[32m1\033[0m  Agree on the outcome     done\n  \033[32m2\033[0m  List the packages        done\n  \033[33m3\033[0m  Update and run the tests now\n  4  Review by a fresh worker\n\n  Helping: audit and tests\n' ;;
  R-001) printf '\n  \033[1mTask boss R-001\033[0m\n\n  Reproduced the failure: two logins share a cookie.\n  Added a test that fails before the fix.\n\n  \033[32mok\033[0m  login::keeps_sessions_apart\n  \033[32mok\033[0m  login::expires_after_an_hour\n' ;;
  *) printf '\n  \033[1mBoss\033[0m\n\n  \033[2m>\033[0m What needs me?\n\n  One decision: \033[1mchoose the retry policy\033[0m (R-002).\n  I suggest three tries with a short wait.\n\n  One new result: \033[32mthe login test is fixed\033[0m (R-001).\n  Type /done R-001 when you have read it.\n' ;;
esac
while tuios set-agent-state "$2" -m "$3" >/dev/null; do sleep 2; done
SH
printf '#!/bin/sh\nexit 0\n' > "$root/bin/launchctl"
chmod +x "$root/bin/"*
cat > "$home/.zshrc" <<'SH'
PROMPT='%F{green}~/app%f $ '
SH

demo omt install look keys boss --user Alex --agents claude --timezone UTC --workspace "$home/app" >/dev/null
printf '%s\n' '[startup]' 'show_welcome = false' >> "$home/Library/Application Support/tuios/config.toml"

request() { demo omt request "$@"; }
request add "Fix the login test that fails now and then" --title "Fix the flaky login test" --requester Alex \
  --next-action "Read the result" >/dev/null
request add "Calls to the payment service sometimes time out" --title "Choose a retry policy" --requester Alex \
  --next-action "Three tries with a short wait, or fail at once? I suggest three tries." >/dev/null
request add "Update the packages with known security problems" --title "Update old packages" --next-action "Run the full tests" >/dev/null
request add "Ask the design team for the new icons" --title "Get the new icons" --next-action "Check for a reply" >/dev/null
request add "Write the notes for version 2.0" --title "Release notes for 2.0" --next-action "Draft the summary" >/dev/null

demo tuios new boss --detach --cwd "$home/app"
demo tuios new requests --detach --cwd "$home/app"
pane() { demo tuios new-window -s "$1" --workspace "$2" --no-focus --print-id "$3" -- "$root/bin/claude" "$4" "$5" "$6" | tail -1; }
pane boss 1 boss boss idle "1 decision, 1 new result" >/dev/null
task() { # NUMBER STATE MESSAGE
  request assign "R-00$1" --session requests --pane "$(pane requests "$1" "r-00$1" "R-00$1" "$2" "$3")"
}
task 1 "done" "login test fixed"
task 2 needs_input "choose a policy"
task 3 working "updating packages"
task 5 working "drafting the notes"
request worker R-003 --name audit --session requests --pane "$(pane requests 3 audit audit working "9 of 14 checked")" --progress "checking 14 packages"
request worker R-003 --name tests --session requests --pane "$(pane requests 3 tests tests working "running 212 tests")" --progress "running the full suite"
request update R-002 --status waiting_on_me --actor Alex --due "$(date -u +%F)"
request update R-004 --status waiting_external --actor "design team" --follow-up "$(date -u -v+2d +%F)"
request step R-001 add "Reproduce it" --state "done" >/dev/null
request report R-001 --summary "Fixed. Two logins shared one cookie, so the second one ended the first." \
  --evidence "cargo test login: 12 passed. The new test fails without the fix." >/dev/null
request deliver R-001

# A new session starts with a shell. The demo needs only its own panes.
for session in boss requests; do
  shell=$(demo tuios list-windows -s "$session" --json | /usr/bin/sed -nE 's/.*"window_id": *"([^"]+)".*/\1/p' | head -1)
  demo tuios close-window -s "$session" "$shell" >/dev/null
done
demo tuios new-window -s boss --workspace 1 --no-focus board -- "$root/bin/omt" board
demo tuios set-workspace-name -s boss 1 boss
for name in "1 R-001 Fix the flaky…" "2 R-002 Choose a retr…" "3 R-003 Update old pa…" "5 R-005 Release notes…"; do
  demo tuios set-workspace-name -s requests "${name%% *}" "${name#* }"
done

# The outer tuios has no frame of its own, so a picture holds only the demo.
settings="$root/stage/Library/Application Support/tuios/config.toml"
mkdir -p "$(dirname "$settings")"
ln -s "$HOME/Library/Fonts" "$root/stage/Library/Fonts"
cat > "$settings" <<'TOML'
[startup]
show_welcome = false
tiled = true
[appearance]
dockbar_position = "hidden"
border_style = "hidden"
window_title_position = "hidden"
[screenshot]
font_family = "JetBrainsMono Nerd Font Mono"
TOML
shot() { # NAME COLUMNS ROWS COMMAND...
  local name=$1 columns=$2 rows=$3
  shift 3
  stage new "$name" --detach --cwd "$home/app" >/dev/null
  (tail -f /dev/null | script -q /dev/null /bin/sh -c "stty cols $columns rows $rows; $(declare -f demo stage); home='$home' root='$root' tuios='$tuios'; stage attach $name" >/dev/null 2>&1) &
  sleep 2
  shell=$(stage list-windows -s "$name" --json | /usr/bin/sed -nE 's/.*"window_id": *"([^"]+)".*/\1/p' | head -1)
  stage new-window -s "$name" --print-id "$name" -- /usr/bin/env HOME="$home" "$@" >/dev/null
  stage close-window -s "$name" "$shell" >/dev/null
  sleep 4
  for key in $keys; do
    stage send-keys -s "$name" -w "$name" "$key" >/dev/null
    sleep 1
  done
  stage screenshot -s "$name" -w "$name" --theme one_dark --no-copy --out "$repo/docs/images/$name.png" >/dev/null
  stage kill-session "$name" >/dev/null 2>&1 || true
}
keys="" shot overview 168 34 "$root/bin/tuios" attach boss
keys="j j" shot board 92 20 "$root/bin/omt" board
keys="j d e" shot result 92 26 "$root/bin/omt" board
demo tuios select-workspace -s requests 3 >/dev/null 2>&1 || true
keys="" shot delegation 150 32 "$root/bin/tuios" attach requests
