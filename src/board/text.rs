use jiff::ZonedDateTime;
use unicode_width::UnicodeWidthChar;

use crate::time::When;

pub(super) fn clean(text: &str) -> String {
    let printable: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    printable.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn cells(text: &str) -> usize {
    text.chars().map(|c| c.width().unwrap_or(0)).sum()
}

pub(super) fn prefix(text: &str, width: usize) -> &str {
    let mut used = 0;
    for (index, c) in text.char_indices() {
        used += c.width().unwrap_or(0);
        if used > width {
            return &text[..index];
        }
    }
    text
}

/// Shortens text to a width, at a word boundary when there is one.
pub(super) fn fit(text: &str, width: usize) -> String {
    if cells(text) <= width {
        return text.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let mut head = prefix(text, width - 1);
    let cuts_word = text[head.len()..].chars().next().is_some_and(|c| !c.is_whitespace());
    if cuts_word && let Some((words, _)) = head.trim_start().rsplit_once(' ') {
        head = words;
    }
    format!("{}…", head.trim_end())
}

pub(super) fn pad(text: &str, width: usize) -> String {
    let text = prefix(text, width);
    format!("{text}{}", " ".repeat(width - cells(text)))
}

pub(super) fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(2);
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in clean(text).split(' ') {
        let mut word = word;
        let gap = usize::from(!current.is_empty());
        if cells(&current) + gap + cells(word) <= width {
            current.push_str(&" ".repeat(gap));
            current.push_str(word);
            continue;
        }
        if !current.is_empty() {
            lines.push(std::mem::take(&mut current));
        }
        while cells(word) > width {
            let part = prefix(word, width);
            lines.push(part.to_owned());
            word = &word[part.len()..];
        }
        word.clone_into(&mut current);
    }
    lines.push(current);
    lines
}

pub(super) fn readable_time(text: &str, now: &ZonedDateTime) -> String {
    match When::parse(text, now.time_zone()) {
        Ok(When::At(moment)) => moment.strftime("%Y-%m-%d %H:%M %Z").to_string(),
        _ => clean(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_at_words_and_counts_wide_characters() {
        assert_eq!(wrap("교대 일정 holiday overrides", 16), ["교대 일정", "holiday", "overrides"]);
        assert_eq!(wrap("abcdef", 4), ["abcd", "ef"]);
        assert_eq!(cells("교대 a"), 6);
    }

    #[test]
    fn fit_keeps_whole_words_when_it_can() {
        assert_eq!(fit("Review the release", 12), "Review the…");
        assert_eq!(fit("Review", 4), "Rev…");
        assert_eq!(fit("Review", 0), "");
    }
}
