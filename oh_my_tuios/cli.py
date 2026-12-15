"""The omt command line."""
import argparse
import json
import os
import shutil
import sys
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

from . import modules
from .doctor import doctor
from .files import Files
from .paths import AGENTS, BIN, CONFIG, MANIFEST, REPO, bossconfig
from .setup import open_boss, setup


def install(args):
    files = Files(args.dry_run)
    saved = json.loads(CONFIG.read_text(encoding="utf-8")) if CONFIG.is_file() else {}
    given = {"user_name": args.user, "language": args.language, "timezone": args.timezone, "agents": args.agents,
             "agent_command": args.agent_command, "workspace": args.workspace, "digest_hour": args.digest_hour}
    given = {key: value for key, value in given.items() if value is not None}
    if "agents" not in saved and "agents" not in given:
        given["agents"] = [agent for agent in AGENTS if shutil.which(agent)] or ["claude"]
    merged = {**saved, **given}
    if "codex" not in merged["agents"]:
        merged.setdefault("agent_command", "claude")
    chosen = set(args.modules or saved.get("modules") or modules.ALL) | set(saved.get("modules", []))
    merged["modules"] = [name for name in modules.ALL if name in chosen]
    settings = {**bossconfig.SETTINGS, **merged}
    if merged != saved:
        files.say("write", CONFIG)
        if not args.dry_run:
            CONFIG.parent.mkdir(parents=True, exist_ok=True)
            CONFIG.write_text(json.dumps(merged, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    files.link(BIN / "omt", REPO / "omt")
    for name in merged["modules"]:
        print(f"{name}:")
        modules.ALL[name](files, settings)
    if "boss" in merged["modules"] and (args.schedule or files.manifest["jobs"]):
        print("schedule:")
        modules.schedule(files, settings)
    files.save()


def uninstall(args):
    if not MANIFEST.is_file():
        sys.exit("oh-my-tuios is not installed.")
    files = Files(args.dry_run)
    for label in files.manifest["jobs"]:
        files.say("unload", label)
        if not args.dry_run:
            modules.launchctl("bootout", f"gui/{os.getuid()}/{label}")
    for key, entry in files.manifest["blocks"].items():
        files.remove_block(key, entry["created"])
    for key in [*files.manifest["links"], *files.manifest["files"]]:
        files.remove(key)
    if not args.dry_run:
        MANIFEST.unlink()
    print(f"Kept: your settings ({CONFIG}), your ledger (~/.local/state/boss), installed programs "
          "and the tuios agent integration (tuios integration uninstall removes it).")


def hour(value):
    if not (value.isdigit() and int(value) <= 23):
        raise argparse.ArgumentTypeError("expected an hour from 0 to 23")
    return int(value)


def timezone(value):
    try:
        ZoneInfo(value)
    except (ValueError, ZoneInfoNotFoundError):
        raise argparse.ArgumentTypeError(f"unknown timezone {value}") from None
    return value


def main():
    parser = argparse.ArgumentParser(prog="omt", description="Set up tuios for working with coding agents.")
    actions = parser.add_subparsers(dest="action", required=True)
    guided = actions.add_parser("setup", help="guided setup, from nothing to a running boss")
    guided.add_argument("--yes", action="store_true", help="accept every default")
    add = actions.add_parser("install", help="install or update modules, without installing programs")
    add.add_argument("modules", nargs="*", metavar="MODULE", help=f"{', '.join(modules.ALL)} (default: all)")
    drop = actions.add_parser("uninstall", help="undo what install changed")
    actions.add_parser("doctor", help="check the setup and say how to fix it")
    actions.add_parser("boss", help="open the boss session and its request board")
    for sub in (guided, add):
        sub.add_argument("--user", help="the name agents use for you")
        sub.add_argument("--language", help="the language the boss uses with you")
        sub.add_argument("--agents", type=lambda v: v.split(","), help="claude, codex or claude,codex")
        sub.add_argument("--agent-command", help="the command boss-spin starts")
        sub.add_argument("--timezone", type=timezone, help="an IANA name such as Asia/Seoul")
        sub.add_argument("--workspace", help="the folder new sessions open in")
        sub.add_argument("--digest-hour", type=hour, help="the hour of the morning digest, 0 to 23")
        sub.add_argument("--schedule", action="store_true", help="run the digest and the pane report (macOS)")
    for sub in (guided, add, drop):
        sub.add_argument("--dry-run", action="store_true", help="show the changes and make none")
    args = parser.parse_args()
    for name in getattr(args, "modules", None) or []:
        if name not in modules.ALL:
            parser.error(f"unknown module {name}. Choose from {', '.join(modules.ALL)}")
    for name in getattr(args, "agents", None) or []:
        if name not in AGENTS:
            parser.error(f"unknown agent {name}. Choose claude, codex or claude,codex")

    if args.action == "setup":
        args.modules = None
        setup(args, install)
    elif args.action == "install":
        install(args)
    elif args.action == "uninstall":
        uninstall(args)
    elif args.action == "doctor":
        doctor(bossconfig.SETTINGS, bossconfig.SETTINGS.get("modules", []))
    else:
        open_boss(bossconfig.SETTINGS)
