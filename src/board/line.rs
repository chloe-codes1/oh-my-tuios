use super::text::{cells, prefix};
use crate::ledger::{PaneId, Place};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Group {
    Decisions,
    UnreadResults,
    Due,
    InProgress,
    Waiting,
    Done,
}

impl Group {
    pub(super) const ALL: [Self; 6] =
        [Self::Decisions, Self::UnreadResults, Self::Due, Self::InProgress, Self::Waiting, Self::Done];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Decisions => "Decisions",
            Self::UnreadResults => "Unread Results",
            Self::Due => "Due",
            Self::InProgress => "In Progress",
            Self::Waiting => "Waiting",
            Self::Done => "Done",
        }
    }

    pub(super) fn badge(self) -> &'static str {
        match self {
            Self::Decisions => "! decide",
            Self::UnreadResults => "✓ result",
            Self::Due => "◷ due",
            Self::InProgress => "● active",
            Self::Waiting => "~ wait",
            Self::Done => "· done",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    Plain,
    Dim,
    Heading,
    Section(Group),
    Badge(Group),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Span {
    pub(super) text: String,
    pub(super) style: Style,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Key {
    Request(String),
    Worker { request: String, name: String },
    Untracked(PaneId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Row {
    pub(super) key: Key,
    /// Empty for an agent that works on no request, like `family`.
    pub(super) request: String,
    /// The top request that expands and folds together with this row.
    pub(super) family: String,
    pub(super) place: Option<Place>,
    pub(super) group: Option<Group>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Line {
    pub(super) spans: Vec<Span>,
    pub(super) row: Option<Row>,
}

impl Line {
    pub(super) fn new(text: impl Into<String>, style: Style) -> Self {
        Self { spans: vec![Span { text: text.into(), style }], row: None }
    }

    pub(super) fn text(&self) -> String {
        self.spans.iter().map(|span| span.text.as_str()).collect()
    }

    pub(super) fn clip(mut self, width: usize) -> Self {
        let mut free = width;
        for span in &mut self.spans {
            let kept = prefix(&span.text, free).len();
            span.text.truncate(kept);
            free -= cells(&span.text);
        }
        self
    }
}
