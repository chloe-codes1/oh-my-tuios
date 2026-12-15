"""Change files in a way that can be undone."""
import hashlib
import json
import os
import time
from pathlib import Path

from .paths import MANIFEST

MARKS = {"#": ("# >>> oh-my-tuios >>>", "# <<< oh-my-tuios <<<"),
         "<!--": ("<!-- >>> oh-my-tuios >>> -->", "<!-- <<< oh-my-tuios <<< -->")}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def without_block(text):
    """The text with the managed block cut out."""
    for start, end in MARKS.values():
        if start in text and end in text:
            before, rest = text.split(start, 1)
            after = rest.split(end, 1)[1]
            return before.rstrip("\n") + ("\n" if before.strip() else "") + after.lstrip("\n")
    return text


class Files:
    """Writes files and records them, so that uninstall undoes exactly those changes."""

    def __init__(self, dry_run=False):
        self.dry_run = dry_run
        self.manifest = {"links": {}, "files": {}, "backups": {}, "blocks": {}, "jobs": []}
        if MANIFEST.is_file():
            self.manifest.update(json.loads(MANIFEST.read_text()))

    def say(self, action, detail):
        print(f"  {'would ' if self.dry_run else ''}{action} {detail}")

    def save(self):
        if not self.dry_run:
            MANIFEST.parent.mkdir(parents=True, exist_ok=True)
            MANIFEST.write_text(json.dumps(self.manifest, indent=2) + "\n")

    def owns(self, path):
        return str(path) in self.manifest["files"] or str(path) in self.manifest["links"]

    def untouched(self, path):
        """True when path is still exactly what oh-my-tuios put there."""
        key = str(path)
        if path.is_symlink():
            return self.manifest["links"].get(key) == os.readlink(path)
        return path.is_file() and self.manifest["files"].get(key) == digest(path.read_bytes())

    def make_room(self, path):
        if not os.path.lexists(path):
            return
        if self.untouched(path):
            if not self.dry_run:
                path.unlink()
            return
        backup = path.with_name(f"{path.name}.bak-{time.strftime('%Y%m%d%H%M%S')}")
        self.say("back up", f"{path} as {backup.name}")
        if not self.owns(path):
            self.manifest["backups"][str(path)] = str(backup)
        if not self.dry_run:
            path.rename(backup)

    def link(self, path, target):
        if path.is_symlink() and os.readlink(path) == str(target):
            return
        self.make_room(path)
        self.say("link", f"{path} -> {target}")
        self.manifest["links"][str(path)] = str(target)
        if not self.dry_run:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.symlink_to(target)

    def write(self, path, data, keep_existing=False):
        """Write data and return whether the file changed. A file that was already right stays the user's."""
        if not path.is_symlink() and path.is_file() and path.read_bytes() == data:
            return False
        if keep_existing and os.path.lexists(path) and not self.owns(path):
            print(f"  keep your own {path}")
            return False
        self.make_room(path)
        self.say("write", path)
        self.manifest["files"][str(path)] = digest(data)
        if not self.dry_run:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        return True

    def edit(self, path, text):
        """Replace the text of a file the user owns, in one step and through a symlink."""
        real = Path(os.path.realpath(path))
        real.parent.mkdir(parents=True, exist_ok=True)
        temp = real.with_name(f".{real.name}.oh-my-tuios")
        temp.write_text(text, encoding="utf-8")
        if real.exists():
            os.chmod(temp, real.stat().st_mode & 0o777)
        os.replace(temp, real)

    def block(self, path, body, comment="#", top=False):
        """Keep one marked block in a file the user owns. Everything outside it stays as it was."""
        current = path.read_text(encoding="utf-8") if path.is_file() else ""
        start, end = MARKS[comment]
        block = f"{start}\n{body.strip()}\n{end}\n"
        if block in current:
            return
        rest = without_block(current)
        if top:
            text = block + rest
        else:
            text = rest + ("\n" if rest and not rest.endswith("\n") else "") + ("\n" if rest else "") + block
        self.say("add a marked block to", path)
        self.manifest["blocks"].setdefault(str(path), {"created": not path.exists()})
        if not self.dry_run:
            self.edit(path, text)

    def remove_block(self, key, created):
        path = Path(key)
        if not path.is_file():
            return
        text = path.read_text(encoding="utf-8")
        rest = without_block(text)
        if rest == text:
            return
        self.say("remove the marked block from", path)
        if self.dry_run:
            return
        if created and not rest.strip():
            path.unlink()
        else:
            self.edit(path, rest.rstrip("\n") + "\n")

    def remove(self, key):
        path = Path(key)
        if os.path.lexists(path):
            if not self.untouched(path):
                print(f"  keep {path} (changed since it was installed)")
                return
            self.say("remove", path)
            if not self.dry_run:
                path.unlink()
        backup = self.manifest["backups"].get(key)
        if backup and os.path.lexists(backup):
            self.say("restore", path)
            if not self.dry_run:
                Path(backup).rename(path)
