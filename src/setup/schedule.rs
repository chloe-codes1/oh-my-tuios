use std::{fs, path::PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use super::{
    agent::{omt, run},
    files::{Existing, Files},
};
use crate::config::{self, Settings};

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Job {
    label: &'static str,
    program_arguments: Vec<String>,
    start_interval: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_calendar_interval: Option<Daily>,
    run_at_load: bool,
    environment_variables: Environment,
    standard_out_path: String,
    standard_error_path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Daily {
    hour: i8,
    minute: i8,
}

#[derive(Serialize)]
#[serde(rename_all = "UPPERCASE")]
struct Environment {
    path: String,
}

const LABELS: [&str; 2] = ["oh-my-tuios.digest", "oh-my-tuios.reap"];

fn search_path() -> String {
    format!("{}/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin", config::home().display())
}

/// The reaper runs without `--close`, so the schedule never closes a pane.
fn jobs(settings: &Settings) -> Result<[Job; 2]> {
    let omt = omt()?.display().to_string();
    let job = |label: &'static str, arguments: &[&str], start_interval, start_calendar_interval| {
        let log = config::state_folder().join(format!("{}.log", label.rsplit('.').next().unwrap_or(label)));
        let log = log.display().to_string();
        Job {
            label,
            program_arguments: std::iter::once(omt.as_str())
                .chain(arguments.iter().copied())
                .map(ToOwned::to_owned)
                .collect(),
            start_interval,
            start_calendar_interval,
            run_at_load: true,
            environment_variables: Environment { path: search_path() },
            standard_out_path: log.clone(),
            standard_error_path: log,
        }
    };
    Ok([
        job(LABELS[0], &["notify", "tick"], 300, Some(Daily { hour: settings.digest_hour, minute: 0 })),
        job(LABELS[1], &["reap"], 1800, None),
    ])
}

fn domain() -> String {
    format!("gui/{}", rustix::process::getuid().as_raw())
}

fn path(label: &str) -> PathBuf {
    config::home().join("Library/LaunchAgents").join(format!("{label}.plist"))
}

fn is_loaded(label: &str) -> bool {
    run("launchctl", &["print", &format!("{}/{label}", domain())]).is_ok()
}

pub(super) fn all_loaded() -> bool {
    LABELS.into_iter().all(is_loaded)
}

pub(super) fn install(files: &mut Files, settings: &Settings) -> Result<()> {
    println!("schedule:");
    if !cfg!(target_os = "macos") {
        let (path, omt) = (search_path(), omt()?);
        println!("  The schedule is macOS only. The same jobs for cron:");
        println!("    */5 * * * * PATH={path} {} notify tick", omt.display());
        println!("    */30 * * * * PATH={path} {} reap", omt.display());
        return Ok(());
    }
    for job in jobs(settings)? {
        let path = path(job.label);
        let mut text = Vec::new();
        plist::to_writer_xml(&mut text, &job)?;
        files.manifest.jobs.insert(job.label.to_owned());
        let changed = files.write(&path, &text, Existing::Replace)?;
        if files.only_remove || (!changed && is_loaded(job.label)) {
            continue;
        }
        files.say("load", job.label);
        if files.dry_run {
            continue;
        }
        fs::create_dir_all(config::state_folder())?;
        run("launchctl", &["bootout", &format!("{}/{}", domain(), job.label)]).ok();
        let path = path.to_str().context("the home folder must be UTF-8")?;
        run("launchctl", &["bootstrap", &domain(), path]).with_context(|| format!("loading {}", job.label))?;
    }
    Ok(())
}

pub(super) fn uninstall(files: &mut Files) {
    for label in std::mem::take(&mut files.manifest.jobs) {
        files.say("unload", &label);
        if !files.dry_run {
            run("launchctl", &["bootout", &format!("{}/{label}", domain())]).ok();
        }
    }
}
