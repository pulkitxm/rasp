use super::super::options::Options;
use super::super::pattern::Pattern;
use super::super::source::Source;
use super::super::{Build, Check};

pub(in super::super) const CHECKS: &[(&str, Build)] =
    &[("Header", plain), ("RegexpHeader", patterns)];

const MESSAGE: &str = "The file does not start with the required header";

fn header(options: &mut Options<'_>) -> Vec<String> {
    let text = options.text("header", "").replace("\\n", "\n");
    if text.trim().is_empty() && !options.text("header", "").contains("\\n") {
        return Vec::new();
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.strip_suffix('\n').unwrap_or(&text);
    text.split('\n').map(str::to_owned).collect()
}

fn line_numbers(options: &mut Options<'_>, name: &'static str) -> Vec<usize> {
    let words = options.words(name, "");
    let numbers: Vec<usize> = words.iter().filter_map(|word| word.parse().ok()).collect();
    if numbers.len() < words.len() {
        options.refuse(name);
    }
    numbers
}

fn plain(options: &mut Options<'_>) -> Check {
    let header = header(options);
    let ignored = line_numbers(options, "ignoreLines");
    Box::new(move |source, found| {
        let mut lines = source.lines();
        let mut first = None;
        for (index, wanted) in header.iter().enumerate() {
            let Some((line, text)) = lines.next() else {
                first = Some(1);
                break;
            };
            if first.is_none() && text != wanted && !ignored.contains(&(index + 1)) {
                first = Some(line);
            }
        }
        if let Some(line) = first {
            found.line(line, MESSAGE);
        }
    })
}

struct Line {
    pattern: Pattern,
    repeats: bool,
}

fn patterns(options: &mut Options<'_>) -> Check {
    let texts = header(options);
    let repeated = line_numbers(options, "multiLines");
    let mut header = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let text = if text.is_empty() { "^$" } else { text };
        if let Some(pattern) = Pattern::new(text) {
            let repeats = repeated.contains(&(index + 1));
            header.push(Line { pattern, repeats });
        } else {
            options.refuse("header");
        }
    }
    Box::new(move |source, found| {
        if let Some(line) = first_wrong(source, &header, repeated.len()) {
            found.line(line, MESSAGE);
        }
    })
}

fn first_wrong(source: &Source<'_, '_>, header: &[Line], repeated: usize) -> Option<u32> {
    if header.is_empty() {
        return None;
    }
    if header.len().saturating_sub(repeated) > source.line_count() {
        return Some(1);
    }
    let mut rest = header;
    for (line, text) in source.lines() {
        while let [first, after @ ..] = rest {
            let is_match = first.pattern.finds(text);
            if !is_match && !first.repeats {
                return Some(line);
            }
            if !is_match || !first.repeats {
                rest = after;
            }
            if is_match {
                break;
            }
        }
        if rest.is_empty() {
            return None;
        }
    }
    let is_done = rest.iter().all(|line| line.repeats);
    (!is_done).then_some(1)
}
