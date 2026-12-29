use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow};
use clap::{Args, ValueEnum};
use jiff::ZonedDateTime;
use serde::{Deserialize, Serialize};

use crate::{
    board::digest,
    config::{self, Settings},
    ledger::{self, PaneId, Place, Request, Status, Store},
    lock, pulls,
    time::{self, When},
    tuios::{self, LivePanes, Tuios},
};

#[derive(Debug, Args)]
pub(crate) struct Options {
    mode: Mode,
    /// Print the mail instead of sending it
    #[arg(long)]
    dry_run: bool,
    /// Use this time instead of the current time
    #[arg(long)]
    now: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Mode {
    /// Everything below, as the schedule runs it
    Tick,
    /// The digest, once a day after the configured hour
    Morning,
    /// Decisions that are due
    Check,
    /// Pull requests that need you, on GitHub
    Pulls,
    /// One pane's new state, from the tuios hook
    Observe,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Sent {
    #[serde(skip_serializing_if = "String::is_empty")]
    morning: String,
    #[serde(rename = "sent")]
    decisions: BTreeMap<String, (String, String, String)>,
    results: BTreeSet<String>,
    followups: BTreeSet<(String, String)>,
    pulls: BTreeSet<(String, String)>,
}

type History = BTreeMap<String, Sent>;

pub(crate) fn run(options: &Options, settings: &Settings, store: &Store, tuios: &dyn Tuios) -> Result<()> {
    let now = match &options.now {
        Some(text) => When::parse(text, &settings.zone)?.start(&settings.zone)?,
        None => time::now(&settings.zone)?,
    };
    let (session, pane) = config::boss();
    let key = format!("[{}, {}]", serde_json::to_string(&session)?, serde_json::to_string(&pane)?);
    let history_path = history_path();
    let _lock = if options.dry_run { None } else { Some(lock::exclusive(&lock_path(&history_path))?) };
    let mut history: History = match fs::read_to_string(&history_path) {
        Ok(text) => serde_json::from_str(&text).with_context(|| format!("reading {}", history_path.display()))?,
        Err(_) => History::default(),
    };
    let sent = history.remove(&key).unwrap_or_default();
    let mut notifier = Notifier {
        dry_run: options.dry_run,
        now,
        settings,
        store,
        tuios,
        boss: (session, pane),
        live: LivePanes::new(),
        sent,
        save: |sent: &Sent| {
            history.insert(key.clone(), sent.clone());
            save(&history_path, &history)
        },
    };
    notifier.run(options.mode)
}

fn history_path() -> PathBuf {
    let variable = |name| env::var(name).ok().filter(|value| !value.is_empty());
    if let Some(path) = variable("BOSS_NOTIFY_STATE") {
        return config::expand_home(&path);
    }
    if let Some(ledger) = variable("BOSS_LEDGER") {
        return config::expand_home(&format!("{ledger}.notify.json"));
    }
    config::home().join(".local/state/boss-notify/state.json")
}

fn lock_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".lock");
    PathBuf::from(name)
}

fn save(path: &Path, history: &History) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().context("the history needs a folder")?)?;
    file.write_all(&serde_json::to_vec(history)?)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

struct Notifier<'run, Save> {
    dry_run: bool,
    now: ZonedDateTime,
    settings: &'run Settings,
    store: &'run Store,
    tuios: &'run dyn Tuios,
    boss: (String, String),
    live: LivePanes,
    sent: Sent,
    save: Save,
}

impl<Save: FnMut(&Sent) -> Result<()>> Notifier<'_, Save> {
    /// One failed step must not stop the others, so errors are collected and reported at the end.
    fn run(&mut self, mode: Mode) -> Result<()> {
        let steps: &[fn(&mut Self) -> Result<()>] = match mode {
            Mode::Tick => &[
                Self::observe_all,
                Self::answers,
                Self::morning,
                Self::all_decisions,
                Self::news_at_rest,
                Self::pulls_at_rest,
            ],
            Mode::Morning => &[Self::morning],
            Mode::Check => &[Self::all_decisions],
            Mode::Pulls => &[Self::pulls],
            Mode::Observe => &[Self::observe_caller, Self::caller_decisions],
        };
        let failures: Vec<String> =
            steps.iter().filter_map(|step| step(self).err()).map(|error| format!("{error:#}")).collect();
        if failures.is_empty() { Ok(()) } else { Err(anyhow!(failures.join("\n"))) }
    }

    fn requests(&self) -> Result<Vec<Request>> {
        Ok(self.store.read()?.into_requests())
    }

    fn remember(&mut self) -> Result<()> {
        if self.dry_run { Ok(()) } else { (self.save)(&self.sent) }
    }

    fn owners(&self) -> Result<BTreeSet<Place>> {
        Ok(self.requests()?.iter().filter(|r| r.status != Status::Done).filter_map(Request::place).collect())
    }

    fn mail(&self, message: &str) -> Result<()> {
        self.mail_to(&self.boss.0, &self.boss.1, message)
    }

    fn mail_to(&self, session: &str, pane: &str, message: &str) -> Result<()> {
        let message = tuios::fit(message, tuios::MAIL_LIMIT, "\nMore items and full details: omt digest");
        if self.dry_run {
            println!("{message}");
            return Ok(());
        }
        tuios::mail(self.tuios, session, pane, &message)
    }

    fn observe_all(&mut self) -> Result<()> {
        self.live = tuios::live_panes(self.tuios)?;
        let states: HashMap<Place, String> =
            self.live.iter().map(|(place, agent)| (place.clone(), agent.state.clone())).collect();
        self.observe(&states)
    }

    fn observe_caller(&mut self) -> Result<()> {
        let states = caller().into_iter().zip(env::var("TUIOS_AGENT_STATE")).collect();
        self.observe(&states)
    }

    fn observe(&self, states: &HashMap<Place, String>) -> Result<()> {
        if self.dry_run {
            return Ok(());
        }
        for place in self.owners()? {
            let Some(state) = states.get(&place).filter(|state| !state.is_empty()) else { continue };
            self.store.transact(&self.now, |ledger| Ok(ledger::observe(ledger, &place, state)))?;
        }
        Ok(())
    }

    /// tuios wakes an agent at rest for a message, but not for the answer to its question. So the answer gets a message.
    fn answers(&mut self) -> Result<()> {
        for place in self.owners()? {
            if self.live.get(&place).is_some_and(|agent| agent.rests() && agent.unread > 0)
                && tuios::has_only_answers(self.tuios, &place)?
            {
                self.mail_to(
                    &place.session,
                    place.pane.as_str(),
                    "Your question has an answer. It is in this mailbox.",
                )?;
            }
        }
        Ok(())
    }

    fn morning(&mut self) -> Result<()> {
        let today = self.now.date().to_string();
        if self.now.hour() < self.settings.digest_hour || self.sent.morning == today {
            return Ok(());
        }
        let live = tuios::live_panes(self.tuios).ok();
        let lines = digest(&self.requests()?, live.as_ref(), &self.now);
        self.mail(&format!("Morning digest | {today}\n{}", lines.join("\n")))?;
        self.sent.morning = today;
        self.remember()
    }

    fn all_decisions(&mut self) -> Result<()> {
        self.decisions(|_| true)
    }

    fn caller_decisions(&mut self) -> Result<()> {
        let Some(place) = caller() else { return Ok(()) };
        self.decisions(|request| request.place().as_ref() == Some(&place))
    }

    fn decisions(&mut self, concerns: impl Fn(&Request) -> bool) -> Result<()> {
        let before = self.sent.decisions.clone();
        let open: Vec<Request> = self.requests()?.into_iter().filter(|r| r.status != Status::Done).collect();
        self.sent.decisions.retain(|id, _| open.iter().any(|request| request.id == *id));
        let next_digest = next_digest(&self.now, self.settings.digest_hour)?;
        let mut messages = Vec::new();
        let mut keys = Vec::new();
        for request in open.iter().filter(|request| concerns(request)) {
            let Some(message) = due_decision(request, &self.now, &next_digest) else {
                self.sent.decisions.remove(&request.id);
                continue;
            };
            let key = (request.action().to_owned(), request.due.clone(), request.follow_up.clone());
            if self.sent.decisions.get(&request.id) != Some(&key) {
                messages.push(message);
                keys.push((request.id.clone(), key));
            }
        }
        if !messages.is_empty() {
            self.mail(&messages.join("\n\n"))?;
            self.sent.decisions.extend(keys);
        }
        if self.sent.decisions == before { Ok(()) } else { self.remember() }
    }

    fn boss_rests(&self) -> bool {
        self.live.values().any(|agent| {
            agent.session == self.boss.0
                && (agent.name == self.boss.1 || agent.window_id == PaneId::new(self.boss.1.as_str()))
                && agent.rests()
        })
    }

    fn news_at_rest(&mut self) -> Result<()> {
        if !self.boss_rests() {
            return Ok(());
        }
        let requests = self.requests()?;
        let mut waiting = BTreeSet::new();
        let mut results = Vec::new();
        let mut followups = Vec::new();
        for request in &requests {
            if matches!(request.status, Status::Open | Status::WaitingExternal)
                && let Ok(when) = When::parse(&request.follow_up, &self.settings.zone)
                && when.has_come(&self.now)
            {
                let at = when.start(&self.settings.zone)?.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string();
                if self.sent.followups.insert((request.id.clone(), at)) {
                    let owner = [request.actor.as_str(), request.session.as_str()]
                        .into_iter()
                        .find(|name| !name.is_empty())
                        .unwrap_or("boss");
                    followups.push(format!(
                        "[{}] {} | Owner: {owner} | Follow-up: {}",
                        request.id,
                        request.action(),
                        request.follow_up
                    ));
                }
            }
            for result in request.results.iter().filter(|result| !result.is_delivered()) {
                let id = result.id.to_string();
                if !self.sent.results.contains(&id) {
                    results.push(format!("[{}] {} | {}", request.id, result.summary, result.evidence));
                }
                waiting.insert(id);
            }
        }
        let sections: Vec<String> =
            [("Results ready for delivery", results), ("Scheduled follow-ups for the boss", followups)]
                .into_iter()
                .filter(|(_, lines)| !lines.is_empty())
                .map(|(title, lines)| format!("{title}\n{}", lines.join("\n")))
                .collect();
        if !sections.is_empty() {
            self.mail(&sections.join("\n\n"))?;
        }
        if self.sent.results != waiting || !sections.is_empty() {
            self.sent.results = waiting;
            self.remember()?;
        }
        Ok(())
    }

    fn pulls_at_rest(&mut self) -> Result<()> {
        if self.settings.pr_watch && self.boss_rests() { self.pulls() } else { Ok(()) }
    }

    fn pulls(&mut self) -> Result<()> {
        let waiting = pulls::waiting()?;
        let new: Vec<_> = waiting.iter().filter(|pull| !self.sent.pulls.contains(&pull.key)).collect();
        if !new.is_empty() {
            let lines: Vec<_> = new.iter().map(|pull| pull.line.as_str()).collect();
            self.mail(&format!("Pull requests that need {}\n{}", self.settings.user_name, lines.join("\n")))?;
        }
        let waiting = waiting.into_iter().map(|pull| pull.key).collect();
        if self.sent.pulls != waiting {
            self.sent.pulls = waiting;
            self.remember()?;
        }
        Ok(())
    }
}

fn caller() -> Option<Place> {
    let session = env::var("TUIOS_SESSION_ID").ok().filter(|session| !session.is_empty())?;
    let pane = env::var("TUIOS_WINDOW_ID").ok().filter(|pane| !pane.is_empty())?;
    Some(Place { session, pane: PaneId::new(pane) })
}

fn next_digest(now: &ZonedDateTime, hour: i8) -> Result<ZonedDateTime> {
    let today = now.date().at(hour, 0, 0, 0).to_zoned_datetime(now.time_zone().clone())?;
    if today > *now {
        return Ok(today);
    }
    Ok(now.date().tomorrow()?.at(hour, 0, 0, 0).to_zoned_datetime(now.time_zone().clone())?)
}

fn due_decision(request: &Request, now: &ZonedDateTime, next_digest: &ZonedDateTime) -> Option<String> {
    if request.status != Status::WaitingOnMe {
        return None;
    }
    let zone = now.time_zone();
    let title = if let Ok(follow_up) = When::parse(&request.follow_up, zone) {
        follow_up.has_come(now).then_some("Decision reminder")?
    } else {
        let due = When::parse(&request.due, zone).ok()?.end(zone).ok()?;
        (due < *next_digest).then_some("Urgent decision")?
    };
    let mut lines = vec![format!("{title} [{}] {}", request.id, request.action())];
    for (label, value) in [("Due", &request.due), ("Follow-up", &request.follow_up)] {
        if !value.is_empty() {
            lines.push(format!("{label}: {value}"));
        }
    }
    Some(lines.join("\n"))
}
