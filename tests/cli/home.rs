use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use serde_json::Value;

/// A temporary home with stand-ins for outside programs, so that no test touches real files or panes.
pub(crate) struct Home {
    folder: tempfile::TempDir,
    pub(crate) path: PathBuf,
}

impl Home {
    pub(crate) fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().canonicalize().unwrap().join("home");
        fs::create_dir_all(&path).unwrap();
        fs::create_dir_all(folder.path().join("tools")).unwrap();
        Self { folder, path }
    }

    pub(crate) fn tools(&self) -> PathBuf {
        self.folder.path().canonicalize().unwrap().join("tools")
    }

    pub(crate) fn log(&self) -> PathBuf {
        self.tools().join("calls")
    }

    pub(crate) fn calls(&self) -> String {
        fs::read_to_string(self.log()).unwrap_or_default()
    }

    /// A shell script that records how it was called.
    pub(crate) fn tool(&self, name: &str, script: &str) {
        let path = self.tools().join(name);
        fs::write(&path, format!("#!/bin/sh\necho \"{name} $*\" >> '{}'\n{script}\n", self.log().display())).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    pub(crate) fn command(&self, program: impl AsRef<Path>) -> Command {
        let mut command = Command::new(program.as_ref());
        command
            .env_clear()
            .env("HOME", &self.path)
            .env("PATH", format!("{}:/usr/bin:/bin", self.tools().display()))
            .env("TZ", "UTC")
            .stdin(Stdio::null());
        command
    }

    pub(crate) fn omt(&self) -> Command {
        self.command(env!("CARGO_BIN_EXE_omt"))
    }

    pub(crate) fn run(&self, args: &[&str]) -> Output {
        self.omt().args(args).output().unwrap()
    }
}

pub(crate) fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

pub(crate) fn succeed(output: &Output) -> String {
    assert!(output.status.success(), "{}", text(output));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

pub(crate) fn json(output: &Output) -> Value {
    serde_json::from_str(&succeed(output)).unwrap()
}
