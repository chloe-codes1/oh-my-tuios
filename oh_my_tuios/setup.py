"""Guided setup, from a Mac with nothing installed to a running boss."""
import os
import shutil
import subprocess
import sys

from .doctor import boss_windows, output
from .paths import AGENTS, CONFIG_DIR, MACOS, REPO, bossconfig

BREW = '/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"'
FONT = "font-jetbrains-mono-nerd-font"


class Guide:
    def __init__(self, yes, dry_run):
        self.yes, self.dry_run = yes, dry_run

    def confirm(self, question):
        if self.yes or self.dry_run:
            return True
        return input(f"{question} [Y/n] ").strip().lower() in ("", "y", "yes")

    def ask(self, question, default):
        if self.yes or self.dry_run:
            return default
        return input(f"{question} [{default}] ").strip() or default

    def run(self, command, shell=False):
        print(f"  $ {command if shell else ' '.join(command)}")
        if not self.dry_run and subprocess.run(command, shell=shell).returncode:
            sys.exit("That command failed. Fix it, then run omt setup again. It continues where it stopped.")


def install_programs(guide, agents):
    if not shutil.which("brew"):
        if os.path.exists("/opt/homebrew/bin/brew"):
            os.environ["PATH"] = f"/opt/homebrew/bin:{os.environ['PATH']}"
        elif guide.confirm("Homebrew is missing. Install it with its official script?"):
            guide.run(BREW, shell=True)
            os.environ["PATH"] = f"/opt/homebrew/bin:/usr/local/bin:{os.environ['PATH']}"
        else:
            sys.exit("Homebrew is needed. See https://brew.sh")
    if not shutil.which("tuios") and guide.confirm("Install tuios?"):
        guide.run(["brew", "install", "tuios"])
    if not output("brew", "list", "--cask", FONT)[0] and guide.confirm("Install a font with icons (JetBrainsMono Nerd Font)?"):
        guide.run(["brew", "install", "--cask", FONT])
    for agent in agents:
        if not shutil.which(agent) and guide.confirm(f"Install {agent}?"):
            guide.run(["brew", "install", "--cask", AGENTS[agent]["cask"]])


def setup(args, install):
    if not MACOS:
        sys.exit("omt setup supports macOS. On Linux, install tuios yourself, then run omt install.")
    if not (args.yes or args.dry_run or sys.stdin.isatty()):
        sys.exit("omt setup asks questions. Run it in a terminal, or pass --yes.")
    guide = Guide(args.yes, args.dry_run)
    settings = bossconfig.SETTINGS
    print("oh-my-tuios setup. You can stop at any time and run it again.\n")
    args.user = args.user or guide.ask("What should agents call you?", settings["user_name"])
    args.language = args.language or guide.ask("Which language should the boss use with you?", settings["language"])
    if not args.agents:
        answer = guide.ask("Which agents? claude, codex or both", "both" if len(settings["agents"]) == 2 else settings["agents"][0])
        args.agents = list(AGENTS) if answer == "both" else [answer]
        if args.agents[0] not in AGENTS:
            sys.exit(f"Unknown agent {answer}. Choose claude, codex or both.")
    install_programs(guide, args.agents)
    args.schedule = args.schedule or guide.confirm("Run a morning digest and a check every five minutes?")
    print("\nFiles")
    install(args)
    print("\nYour turn")
    steps = [f"Log in: {AGENTS[a]['login']}" for a in args.agents if not output(*AGENTS[a]["status"])[0]]
    steps += ["Choose JetBrainsMono Nerd Font Mono as your terminal font (Ghostty needs no change).",
              "Open a new terminal, then run: omt boss", "Check everything with: omt doctor"]
    if "codex" in args.agents:
        steps.insert(-1, "Approve the tuios hooks when Codex asks.")
    print(*(f"  {number}. {step}" for number, step in enumerate(steps, 1)), sep="\n")
    print(f"\nFirst five minutes: {REPO}/docs/tutorial.md")


def open_boss(settings):
    """Make sure the boss session, its agent and the request board exist."""
    session, pane = bossconfig.BOSS
    workspace = os.path.expanduser(settings["workspace"])
    windows = boss_windows()
    boss = next((w for w in windows if w.get("custom_name") == pane), None)
    if boss and boss.get("agent_state") in (None, "none"):
        print(f"The pane {session}/{pane} exists but no agent runs in it. Start {settings['agents'][0]} there.")
    elif not boss:
        agent = settings["agents"][0]
        good, text = output("tuios", "start-agent", agent, "-s", session, "--name", pane, "--cwd", workspace, "--prompt",
                            f"You are the boss. Read {CONFIG_DIR}/boss-flow.md, then say in one line that you are ready.")
        print(text.strip())
        if not good:
            print(f"{agent} may be waiting for you, for example to trust the folder. Open the session to answer.")
    if not any(w.get("custom_name") == "board" for w in windows):
        good, text = output("tuios", "new-window", "-s", session, "--workspace", "2", "--no-focus", "board", "--",
                            "boss-view", "watch")
        print("Opened the request board in tab 2." if good else text.strip())
    print(f"Open it with: tuios attach {session}")
