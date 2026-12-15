"""Check an installation and say how to fix each problem."""
import json
import os
import shutil
import subprocess
import sys

from .modules import boss_commands, jobs, loaded
from .paths import AGENTS, BIN, BOSS_BIN, MACOS, TUIOS, bossconfig


def output(*command):
    """Return (succeeded, text) for a command that may be missing."""
    try:
        result = subprocess.run(command, capture_output=True, text=True, timeout=30)
    except (OSError, subprocess.TimeoutExpired) as error:
        return False, str(error)
    return result.returncode == 0, result.stdout + result.stderr


def boss_windows():
    good, text = output("tuios", "list-windows", "-s", bossconfig.BOSS[0], "--json")
    return json.loads(text)["windows"] if good else []


def doctor(settings, installed):
    failed = False

    def check(passed, good, bad, required=True):
        nonlocal failed
        failed |= required and not passed
        print(f"{'ok  ' if passed else 'FAIL' if required else 'warn'}  {good if passed else bad}")

    print(f"Modules: {', '.join(installed) or 'none. Run omt setup'}")
    check(shutil.which("tuios"), "tuios is installed", "tuios is missing. Run brew install tuios")
    check(str(BIN) in os.environ.get("PATH", "").split(os.pathsep), f"{BIN} is on PATH",
          f"{BIN} is not on PATH. Open a new terminal, or run omt install shell")
    for module in ("look", "keys", "boss"):
        if module in installed:
            check((TUIOS / f"config.d/50-oh-my-tuios-{module}.toml").is_file(), f"tuios settings for {module} are in place",
                  f"tuios settings for {module} are missing. Run omt install")

    for agent in settings["agents"]:
        check(shutil.which(agent), f"{agent} is installed", f"{agent} is missing. Run omt setup")
        if shutil.which(agent):
            check(output(*AGENTS[agent]["status"])[0], f"{agent} is logged in",
                  f"{agent} is not logged in. Run {AGENTS[agent]['login']}")
    if "codex" in settings["agents"] and shutil.which("codex"):
        check(output("codex", "--ask-for-approval", "untrusted", "--version")[0], "Agents can start Codex panes",
              "This Codex version rejects an option that tuios can add when an agent starts Codex. "
              "Open Codex panes yourself. See docs/troubleshooting.md", required=False)

    if "boss" in installed:
        broken = [c.name for c in boss_commands() if (BIN / c.name).resolve() != BOSS_BIN / c.name]
        check(not broken, "Boss commands link to this clone", f"Not linked: {', '.join(broken)}. Run omt install")
        pane = next((w for w in boss_windows() if w.get("custom_name") == bossconfig.BOSS[1]), None)
        check(pane, "The boss pane exists", "No boss pane. Run omt boss", required=False)
        if pane:
            check(pane.get("agent_state") not in (None, "none"), "An agent runs in the boss pane",
                  "No agent runs in the boss pane. Start claude or codex there", required=False)
        if MACOS:
            check(all(loaded(label) for label, _ in jobs(settings)), "The schedule is loaded",
                  "No schedule. Run omt install --schedule for a morning digest", required=False)
    sys.exit(1 if failed else 0)
