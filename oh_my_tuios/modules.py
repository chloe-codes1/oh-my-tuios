"""What each module installs."""
import os
import plistlib
import re
import shutil
import subprocess
import sys

from .files import without_block
from .paths import AGENTS, BIN, BOSS_BIN, CONFIG_DIR, HOME, LAUNCH_AGENTS, MACOS, MODULES, STATE, TUIOS

JOB_PATH = f"{BIN}:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"
BOSS_RULES = f"""
## tuios boss flow

- In the tuios session `boss`, in the pane named `boss`, you are the boss. Read `{CONFIG_DIR}/boss-flow.md` before your first reply.
- When your first prompt gives you a request ID such as `R-001`, read `{CONFIG_DIR}/task-brief.md` first.
- Otherwise, ignore this section.
"""


def render(path, settings):
    text = path.read_text(encoding="utf-8")
    for token, value in (("USER", settings["user_name"]), ("LANGUAGE", settings["language"]), ("HOME", str(HOME))):
        text = text.replace("{{" + token + "}}", value)
    return text.encode()


def tuios_config(files, settings, module):
    # tuios reads config.d only when config.toml exists, and config.toml wins over it.
    if not (TUIOS / "config.toml").exists():
        files.write(TUIOS / "config.toml", b"# Your own tuios settings. They win over config.d.\n")
    files.write(TUIOS / f"config.d/50-oh-my-tuios-{module}.toml", render(MODULES / module / "tuios.toml", settings))


def skills(files, settings, module):
    for agent in settings["agents"]:
        for source in sorted((MODULES / module / "skills").glob("*/SKILL.md")):
            files.write(AGENTS[agent]["skills"] / source.parent.name / "SKILL.md", render(source, settings),
                        keep_existing=True)


def look(files, settings):
    theme = MODULES / "look/one-dark-green.json"
    files.write(TUIOS / "themes" / theme.name, theme.read_bytes())
    tuios_config(files, settings, "look")


def keys(files, settings):
    tuios_config(files, settings, "keys")


def shell(files, settings):
    script = CONFIG_DIR / "oh-my-tuios.zsh"
    files.write(script, (MODULES / "shell/oh-my-tuios.zsh").read_bytes())
    files.block(HOME / ".zshrc", f'[ -f "{script}" ] && source "{script}"')


def agents(files, settings):
    skills(files, settings, "agents")
    for agent in settings["agents"]:
        name = AGENTS[agent]["integration"]
        if not (shutil.which("tuios") and shutil.which(agent)):
            print(f"  skip the {name} integration: tuios or {agent} is not installed yet")
            continue
        files.say("run", f"tuios integration install {name}")
        if not files.dry_run:
            result = subprocess.run(["tuios", "integration", "install", name], capture_output=True, text=True)
            if result.returncode:
                print(f"  warning: {(result.stderr or result.stdout).strip()}")
    if "codex" in settings["agents"]:
        codex(files)


def codex(files):
    """Stop the two Codex start screens that keep tuios from seeing a ready prompt."""
    path = HOME / ".codex/config.toml"
    text = without_block(path.read_text(encoding="utf-8")) if path.is_file() else ""
    if not re.search(r"^\s*check_for_update_on_startup\s*=", text, re.M):
        files.block(path, "check_for_update_on_startup = false", top=True)
    if shutil.which("codex"):
        features = subprocess.run(["codex", "features", "list"], capture_output=True, text=True).stdout
        if re.search(r"^daemon_auto_start\s.*\btrue\s*$", features, re.M):
            files.say("run", "codex features disable daemon_auto_start")
            if not files.dry_run:
                subprocess.run(["codex", "features", "disable", "daemon_auto_start"], capture_output=True)


def boss(files, settings):
    for command in boss_commands():
        files.link(BIN / command.name, command)
    for source in sorted((MODULES / "boss/flow").glob("*.md")):
        files.write(CONFIG_DIR / source.name, render(source, settings))
    skills(files, settings, "boss")
    tuios_config(files, settings, "boss")
    for agent in settings["agents"]:
        files.block(AGENTS[agent]["rules"], BOSS_RULES, comment="<!--")


def boss_commands():
    return sorted(p for p in BOSS_BIN.iterdir() if p.is_file() and p.suffix != ".py")


ALL = {"look": look, "keys": keys, "shell": shell, "agents": agents, "boss": boss}


def jobs(settings):
    """LaunchAgents, by label. The reaper only reports: it runs without --close."""
    notify = {"ProgramArguments": [str(BIN / "boss-notify"), "tick"], "StartInterval": 300,
              "StartCalendarInterval": {"Hour": settings["digest_hour"], "Minute": 0}}
    reap = {"ProgramArguments": [str(BIN / "tuios-reap"), "--hours", "12"], "StartInterval": 1800}
    for name, job in (("digest", notify), ("reap", reap)):
        label = f"oh-my-tuios.{name}"
        log = str(STATE / f"{name}.log")
        yield label, dict(job, Label=label, RunAtLoad=True, EnvironmentVariables={"PATH": JOB_PATH},
                          StandardOutPath=log, StandardErrorPath=log)


def launchctl(*args):
    return subprocess.run(["launchctl", *args], capture_output=True, text=True)


def loaded(label):
    return launchctl("print", f"gui/{os.getuid()}/{label}").returncode == 0


def schedule(files, settings):
    if not MACOS:
        print("  The schedule is macOS only. The same jobs for cron:\n"
              f"    */5 * * * * PATH={JOB_PATH} {BIN}/boss-notify tick\n"
              f"    */30 * * * * PATH={JOB_PATH} {BIN}/tuios-reap --hours 12")
        return
    for label, job in jobs(settings):
        path = LAUNCH_AGENTS / f"{label}.plist"
        changed = files.write(path, plistlib.dumps(job))
        if label not in files.manifest["jobs"]:
            files.manifest["jobs"].append(label)
        if not changed and loaded(label):
            continue
        files.say("load", label)
        if not files.dry_run:
            STATE.mkdir(parents=True, exist_ok=True)
            launchctl("bootout", f"gui/{os.getuid()}/{label}")
            result = launchctl("bootstrap", f"gui/{os.getuid()}", str(path))
            if result.returncode:
                files.save()
                sys.exit(f"launchctl could not load {label}: {result.stderr.strip()}")
