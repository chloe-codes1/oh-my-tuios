use std::{
    env,
    io::{self, IsTerminal, Write},
    time::{Duration, Instant},
};

use anyhow::{Result, bail};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
        MouseButton, MouseEventKind,
    },
    execute, queue,
    style::{Attribute, Color, Print, SetAttribute, SetBackgroundColor, SetForegroundColor, available_color_count},
    terminal::{self, BeginSynchronizedUpdate, Clear, ClearType, EndSynchronizedUpdate},
};

use super::{
    Snapshot,
    app::{App, Effect, Frame, Input},
    dashboard::View,
    line::{Group, Line, Style},
    text::clean,
};
use crate::{ledger::Place, tuios::Tuios};

const REFRESH: Duration = Duration::from_secs(3);

struct Screen;

impl Screen {
    fn open() -> Result<Self> {
        terminal::enable_raw_mode()?;
        let screen = Self;
        execute!(io::stdout(), terminal::EnterAlternateScreen, EnableMouseCapture, Hide)?;
        Ok(screen)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        execute!(io::stdout(), Show, DisableMouseCapture, terminal::LeaveAlternateScreen).ok();
        terminal::disable_raw_mode().ok();
    }
}

pub(super) fn run(
    view: View,
    tuios: &dyn Tuios,
    take: impl Fn() -> Result<Snapshot>,
    register: impl Fn(&Place) -> Result<String>,
) -> Result<()> {
    if !io::stdin().is_terminal() {
        bail!("the board needs an interactive terminal");
    }
    let paint = Paint::detect();
    let _screen = Screen::open()?;
    let mut app = App::new(view);
    let mut size = terminal::size()?;
    app.resize(size.0.into(), size.1.into());
    let mut refreshed: Option<Instant> = None;
    let mut drawn = None;
    loop {
        if refreshed.is_none_or(|at| at.elapsed() >= REFRESH) {
            match take() {
                Ok(snapshot) => app.show(snapshot),
                Err(error) => app.fail(&format!("{error:#}")),
            }
            refreshed = Some(Instant::now());
        }
        let frame = app.frame();
        if drawn.as_ref() != Some(&(size, frame.clone())) {
            paint.draw(&frame, size.0.into())?;
            drawn = Some((size, frame));
        }
        let wait = REFRESH.saturating_sub(refreshed.map_or(REFRESH, |at| at.elapsed()));
        if !event::poll(wait)? {
            continue;
        }
        let input = match event::read()? {
            Event::Resize(width, height) => {
                size = (width, height);
                app.resize(width.into(), height.into());
                continue;
            }
            event => input(&event),
        };
        match input.map(|input| app.handle(input)) {
            None | Some(Effect::None) => {}
            Some(Effect::Quit) => return Ok(()),
            Some(Effect::Refresh) => refreshed = None,
            Some(Effect::Register(place)) => {
                app.say(&register(&place).unwrap_or_else(|error| format!("{error:#}")));
                refreshed = None;
            }
            Some(Effect::Open(place)) => match open(tuios, &place) {
                Ok(()) => app.say(&format!("Opened {}", clean(&place.session))),
                Err(error) => app.say(&format!("{error:#}")),
            },
        }
    }
}

fn open(tuios: &dyn Tuios, place: &Place) -> Result<()> {
    tuios.run(&["focus-window", "-s", &place.session, "--", place.pane.as_str()])?;
    if env::var("TUIOS_SESSION").as_deref() != Ok(place.session.as_str()) {
        tuios.run(&["switch-session", "--", &place.session])?;
    }
    Ok(())
}

fn input(event: &Event) -> Option<Input> {
    match event {
        Event::Key(KeyEvent { kind: KeyEventKind::Release, .. }) => None,
        Event::Key(KeyEvent { code: KeyCode::Char('c'), modifiers: KeyModifiers::CONTROL, .. }) => Some(Input::Quit),
        Event::Key(key) => Some(match key.code {
            KeyCode::Char('j') | KeyCode::Down => Input::Down,
            KeyCode::Char('k') | KeyCode::Up => Input::Up,
            KeyCode::Char(' ') => Input::Space,
            KeyCode::Char('o') | KeyCode::Enter => Input::Enter,
            KeyCode::Char('a') => Input::Register,
            KeyCode::Char('d') => Input::Details,
            KeyCode::Char('e') => Input::Evidence,
            KeyCode::Char('r') => Input::Refresh,
            KeyCode::Char('q' | 'Q') => Input::Quit,
            KeyCode::Esc => Input::Escape,
            KeyCode::PageUp => Input::PageUp,
            KeyCode::PageDown => Input::PageDown,
            _ => return None,
        }),
        Event::Mouse(mouse) => {
            let pressed = match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => true,
                MouseEventKind::Moved => false,
                _ => return None,
            };
            Some(Input::Pointer { column: mouse.column.into(), line: mouse.row.into(), pressed })
        }
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Paint {
    Plain,
    Colors,
    Shades,
}

impl Paint {
    fn detect() -> Self {
        if env::var_os("NO_COLOR").is_some() {
            Self::Plain
        } else if available_color_count() >= 256 {
            Self::Shades
        } else {
            Self::Colors
        }
    }

    fn draw(self, frame: &Frame, width: usize) -> Result<()> {
        let mut out = Vec::new();
        queue!(out, BeginSynchronizedUpdate)?;
        for (index, line) in frame.lines.iter().enumerate() {
            let row = u16::try_from(index)?;
            let hovered = frame.hover == Some(index);
            queue!(out, MoveTo(0, row), SetAttribute(Attribute::Reset))?;
            queue!(out, Clear(ClearType::CurrentLine))?;
            self.draw_line(&mut out, &line.clone().clip(width), hovered, !hovered && frame.highlight == Some(index))?;
        }
        queue!(out, SetAttribute(Attribute::Reset), EndSynchronizedUpdate)?;
        let mut stdout = io::stdout().lock();
        stdout.write_all(&out)?;
        stdout.flush()?;
        Ok(())
    }

    fn draw_line(self, out: &mut Vec<u8>, line: &Line, hovered: bool, highlighted: bool) -> Result<()> {
        let group = line.row.as_ref().and_then(|row| row.group);
        for span in &line.spans {
            queue!(out, SetAttribute(Attribute::Reset))?;
            match span.style {
                Style::Plain => {}
                Style::Dim => queue!(out, SetAttribute(Attribute::Dim))?,
                Style::Heading => queue!(out, SetAttribute(Attribute::Bold))?,
                Style::Section(group) | Style::Badge(group) => {
                    if !matches!(self, Self::Plain) {
                        queue!(out, SetForegroundColor(color(group)))?;
                    }
                    if matches!(span.style, Style::Badge(_)) {
                        queue!(out, SetAttribute(Attribute::Bold))?;
                    }
                }
            }
            match self {
                Self::Shades if hovered => queue!(out, SetBackgroundColor(shade(group)))?,
                _ if hovered => queue!(out, SetAttribute(Attribute::Reverse))?,
                _ => {}
            }
            if highlighted {
                queue!(out, SetAttribute(Attribute::Bold), SetAttribute(Attribute::Underlined))?;
            }
            queue!(out, Print(&span.text))?;
        }
        Ok(())
    }
}

fn color(group: Group) -> Color {
    match group {
        Group::Decisions => Color::DarkRed,
        Group::UnreadResults => Color::DarkGreen,
        Group::Due | Group::InProgress => Color::DarkYellow,
        Group::Waiting => Color::DarkBlue,
        Group::Done => Color::Grey,
    }
}

fn shade(group: Option<Group>) -> Color {
    Color::AnsiValue(match group {
        Some(Group::Decisions) => 52,
        Some(Group::UnreadResults) => 22,
        _ => 236,
    })
}
