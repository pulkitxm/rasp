use super::check::Found;
use super::config::{EmptyLines, LineEnd, LineLength, Rules};

struct Line<'a> {
    start: usize,
    text: &'a str,
}

pub(super) fn lines(source: &str, rules: &Rules, found: &mut Found<'_>) {
    if found.wants("yaml/empty-lines") {
        empty_lines(source, &rules.empty_lines.options, found);
    }
    if found.wants("yaml/line-length") {
        line_length(source, &rules.line_length.options, found);
    }
    if found.wants("yaml/new-lines") {
        new_lines(source, rules.new_lines.options.end, found);
    }
    if found.wants("yaml/trailing-spaces") {
        for line in all(source) {
            let kept = line.text.trim_end_matches([' ', '\t']).len();
            if kept < line.text.len() {
                found.range(
                    "yaml/trailing-spaces",
                    line.start + kept..line.start + line.text.len(),
                    || "spaces at the end of the line".to_owned(),
                );
            }
        }
    }
    if !source.is_empty() && !source.ends_with('\n') {
        found.place("yaml/new-line-at-end-of-file", source.len(), || {
            "the file does not end with a line break".to_owned()
        });
    }
}

fn all(source: &str) -> impl Iterator<Item = Line<'_>> {
    let mut start = 0;
    source.split_inclusive('\n').map(move |whole| {
        let line = Line {
            start,
            text: whole.trim_end_matches('\n').trim_end_matches('\r'),
        };
        start += whole.len();
        line
    })
}

fn empty_lines(source: &str, options: &EmptyLines, found: &mut Found<'_>) {
    if matches!(source, "\n" | "\r\n") {
        return;
    }
    let mut count = 0;
    let mut last = 0;
    let mut allowed = options.max_start;
    for line in all(source) {
        if line.text.is_empty() {
            count += 1;
            last = line.start;
            continue;
        }
        too_many(count, allowed, last, found);
        count = 0;
        allowed = options.max;
    }
    too_many(count, options.max_end, last, found);
}

fn too_many(count: usize, allowed: usize, last: usize, found: &mut Found<'_>) {
    if count > allowed {
        found.place("yaml/empty-lines", last, || {
            format!("too many empty lines: {count}, allowed are {allowed}")
        });
    }
}

fn line_length(source: &str, options: &LineLength, found: &mut Found<'_>) {
    for line in all(source) {
        if line.text.len() <= options.max {
            continue;
        }
        let Some((end, _)) = line.text.char_indices().nth(options.max) else {
            continue;
        };
        if !cannot_be_broken(line.text, options) {
            found.range(
                "yaml/line-length",
                line.start + end..line.start + line.text.len(),
                || {
                    let count = line.text.chars().count();
                    format!(
                        "the line has {count} characters, allowed are {}",
                        options.max
                    )
                },
            );
        }
    }
}

fn cannot_be_broken(line: &str, options: &LineLength) -> bool {
    let text = line.trim_start_matches(' ');
    let text = if text.starts_with('#') {
        let text = text.trim_start_matches('#');
        text.strip_prefix(' ').unwrap_or(text)
    } else {
        text.strip_prefix("- ").unwrap_or(text)
    };
    let is_word = |text: &str| !text.contains(' ');
    if options.allow_non_breakable_inline_mappings
        && text.rsplit_once(": ").is_some_and(|(_, value)| {
            let value = value.trim_start_matches(' ');
            is_word(value) && !value.starts_with(['[', '{'])
        })
    {
        return true;
    }
    options.allow_non_breakable_words && is_word(text)
}

fn new_lines(source: &str, wanted: LineEnd, found: &mut Found<'_>) {
    let Some(end) = source.find('\n') else {
        return;
    };
    let is_dos = source.get(..end).is_some_and(|line| line.ends_with('\r'));
    let wants_dos = match wanted {
        LineEnd::Unix => false,
        LineEnd::Dos => true,
        LineEnd::Platform => cfg!(windows),
    };
    if is_dos != wants_dos {
        found.place("yaml/new-lines", end - usize::from(is_dos), || {
            let wanted = if wants_dos { "\\r\\n" } else { "\\n" };
            format!("the lines do not end with {wanted}")
        });
    }
}
