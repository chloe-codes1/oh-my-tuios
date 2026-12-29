use std::collections::HashSet;

use super::{
    Snapshot,
    dashboard::View,
    detail,
    line::{Key, Line, Row, Style},
    text::{cells, clean},
};
use crate::ledger::{Place, Request};

const HELP: &str = "Hover/j/k show sub-tasks  Space pin  Click/Enter open  d details  q quit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Input {
    Up,
    Down,
    PageUp,
    PageDown,
    Space,
    Enter,
    Details,
    Evidence,
    Refresh,
    Register,
    Escape,
    Quit,
    Pointer { column: usize, line: usize, pressed: bool },
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Effect {
    None,
    Refresh,
    Open(Place),
    Register(Place),
    Quit,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Frame {
    pub(super) lines: Vec<Line>,
    pub(super) highlight: Option<usize>,
    pub(super) hover: Option<usize>,
}

struct Detail {
    request: Request,
    top: usize,
    expanded: bool,
}

pub(super) struct App {
    view: View,
    snapshot: Option<Snapshot>,
    lines: Vec<Line>,
    width: usize,
    height: usize,
    selected: Option<Key>,
    pinned: HashSet<String>,
    focused: Option<String>,
    hovered: Option<String>,
    hover: Option<usize>,
    detail: Option<Detail>,
    message: String,
}

impl App {
    pub(super) fn new(view: View) -> Self {
        Self {
            view,
            snapshot: None,
            lines: Vec::new(),
            width: 0,
            height: 0,
            selected: None,
            pinned: HashSet::new(),
            focused: None,
            hovered: None,
            hover: None,
            detail: None,
            message: String::new(),
        }
    }

    pub(super) fn resize(&mut self, width: usize, height: usize) {
        (self.width, self.height) = (width, height);
        self.layout();
    }

    pub(super) fn show(&mut self, snapshot: Snapshot) {
        self.snapshot = Some(snapshot);
        self.layout();
    }

    /// Old rows could hide the problem, so a failed refresh clears the board.
    pub(super) fn fail(&mut self, error: &str) {
        self.snapshot = None;
        self.lines.clear();
        self.say(error);
    }

    pub(super) fn say(&mut self, message: &str) {
        self.message = clean(message);
    }

    fn layout(&mut self) {
        let Some(snapshot) = &self.snapshot else { return };
        let expanded: HashSet<&str> =
            self.pinned.iter().chain(&self.hovered).chain(&self.focused).map(String::as_str).collect();
        self.lines = self.view.lines(snapshot, self.width, &expanded);
        if self.position().is_none() {
            let first = self.rows().next().map(|(_, row)| row.key.clone());
            self.selected = first;
        }
    }

    fn rows(&self) -> impl DoubleEndedIterator<Item = (usize, &Row)> {
        self.lines.iter().enumerate().filter_map(|(index, line)| Some((index, line.row.as_ref()?)))
    }

    fn position(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.rows().find(|(_, row)| row.key == *selected).map(|(index, _)| index)
    }

    fn selected_row(&self) -> Option<&Row> {
        self.lines[self.position()?].row.as_ref()
    }

    fn room(&self) -> usize {
        self.height.saturating_sub(1 + usize::from(!self.message.is_empty()))
    }

    fn first_visible(&self) -> usize {
        (self.position().unwrap_or(0) + 1).saturating_sub(self.room())
    }

    pub(super) fn frame(&self) -> Frame {
        if let Some(detail) = &self.detail {
            return self.detail_frame(detail);
        }
        let start = self.first_visible();
        let room = self.room();
        let mut lines: Vec<Line> = self.lines.iter().skip(start).take(room).cloned().collect();
        lines.resize(room, Line::default());
        if !self.message.is_empty() {
            lines.push(Line::new(self.message.as_str(), Style::Plain));
        }
        lines.push(Line::new(HELP, Style::Plain));
        Frame { lines, highlight: self.position().map(|index| index - start), hover: self.hover }
    }

    fn detail_lines(&self, detail: &Detail) -> Vec<Line> {
        self.snapshot.as_ref().map_or_else(Vec::new, |snapshot| {
            detail::lines(&self.view, &detail.request, &snapshot.now, self.width, detail.expanded)
        })
    }

    fn detail_frame(&self, detail: &Detail) -> Frame {
        let lines = self.detail_lines(detail);
        let page = self.height.saturating_sub(1);
        let scrolls = if lines.len() > page { "   j/k scroll" } else { "" };
        let toggle = if detail.expanded { "e collapse" } else { "e evidence/history" };
        let mut lines: Vec<Line> = lines.into_iter().skip(detail.top).take(page).collect();
        lines.resize(page, Line::default());
        lines.push(Line::new(format!("{toggle}{scrolls}   q back"), Style::Plain));
        Frame { lines, ..Frame::default() }
    }

    pub(super) fn handle(&mut self, input: Input) -> Effect {
        if let Some(detail) = self.detail.take() {
            return self.handle_detail(detail, input);
        }
        if !matches!(input, Input::Pointer { .. }) {
            self.hover = None;
        }
        match input {
            Input::Quit => return Effect::Quit,
            Input::Refresh => return Effect::Refresh,
            Input::Down => self.step(true),
            Input::Up => self.step(false),
            Input::Space => self.toggle_pin(),
            Input::Details => self.show_details(),
            Input::Enter => return self.open(),
            Input::Register => return self.register(),
            Input::Pointer { column, line, pressed } => return self.point(column, line, pressed),
            Input::PageUp | Input::PageDown | Input::Evidence | Input::Escape => {}
        }
        Effect::None
    }

    fn handle_detail(&mut self, mut detail: Detail, input: Input) -> Effect {
        let page = self.height.saturating_sub(1).max(1);
        match input {
            Input::Quit | Input::Escape | Input::Details | Input::Enter => return Effect::Refresh,
            Input::Evidence => {
                detail.expanded = !detail.expanded;
                detail.top = 0;
            }
            Input::Down => detail.top += 1,
            Input::Up => detail.top = detail.top.saturating_sub(1),
            Input::PageDown | Input::Space => detail.top += page,
            Input::PageUp => detail.top = detail.top.saturating_sub(page),
            Input::Refresh | Input::Register | Input::Pointer { .. } => {}
        }
        detail.top = detail.top.min(self.detail_lines(&detail).len().saturating_sub(page));
        self.detail = Some(detail);
        Effect::None
    }

    fn step(&mut self, down: bool) {
        let Some(current) = self.position() else { return };
        let next = if down {
            self.rows().find(|(index, _)| *index > current)
        } else {
            self.rows().rev().find(|(index, _)| *index < current)
        };
        let Some(row) = next.map(|(_, row)| row.clone()).or_else(|| self.selected_row().cloned()) else { return };
        self.selected = Some(row.key);
        self.focused = Some(row.family);
        self.layout();
    }

    fn toggle_pin(&mut self) {
        let family = self.selected_row().map(|row| row.family.clone());
        let Some(family) = family.filter(|family| !family.is_empty()) else { return };
        if !self.pinned.remove(&family) {
            self.pinned.insert(family.clone());
        }
        self.selected = Some(Key::Request(family));
        self.layout();
    }

    fn show_details(&mut self) {
        let Some(id) = self.selected_row().map(|row| row.request.clone()) else { return };
        let requests = self.snapshot.iter().flat_map(|snapshot| &snapshot.requests);
        let request = requests.into_iter().find(|request| request.id == id).cloned();
        self.detail = request.map(|request| Detail { request, top: 0, expanded: false });
    }

    fn destination(&self) -> Option<Result<Place, &'static str>> {
        let row = self.selected_row()?;
        let live = self.snapshot.as_ref().and_then(|snapshot| snapshot.live.as_ref());
        Some(match &row.place {
            None => Err("Pane unassigned"),
            Some(place) if live.is_some_and(|live| !live.contains_key(place)) => Err("Pane already closed"),
            Some(place) => Ok(place.clone()),
        })
    }

    fn open(&mut self) -> Effect {
        match self.destination() {
            Some(Ok(place)) => Effect::Open(place),
            Some(Err(reason)) => {
                self.say(reason);
                Effect::None
            }
            None => Effect::None,
        }
    }

    fn register(&mut self) -> Effect {
        let row = self.selected_row().filter(|row| matches!(row.key, Key::Untracked(_)));
        if let Some(place) = row.and_then(|row| row.place.clone()) {
            return Effect::Register(place);
        }
        self.say("Select an agent under Not In The Ledger first");
        Effect::None
    }

    fn point(&mut self, column: usize, line: usize, pressed: bool) -> Effect {
        let target = (line < self.room()).then(|| self.lines.get(self.first_visible() + line)).flatten();
        let target = target.filter(|target| column < cells(target.text().trim_end()));
        let row = target.and_then(|target| target.row.clone());
        self.hover = row.as_ref().map(|_| line);
        let family = row.as_ref().map(|row| row.family.clone());
        let moved = family != self.hovered;
        self.hovered = family;
        if pressed && let Some(row) = row {
            self.selected = Some(row.key);
        }
        if moved {
            self.layout();
        }
        if !pressed || self.hover.is_none() {
            return Effect::None;
        }
        if let Some(Ok(place)) = self.destination() {
            return Effect::Open(place);
        }
        self.show_details();
        Effect::None
    }
}
