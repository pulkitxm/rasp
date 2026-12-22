use super::super::options::Options;
use super::super::pattern::Pattern;
use super::super::source::Source;
use super::super::{Build, Check};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("Header", plain),
    ("MultiFileRegexpHeader", alternatives),
    ("RegexpHeader", patterns),
];

const MESSAGE: &str = "The file does not start with the required header";

fn header(options: &mut Options<'_>) -> Vec<String> {
    let file = options.file("headerFile");
    check_charset(options, file.as_deref());
    let text = options.text("header", "");
    if let Some(file) = file {
        if !text.is_empty() {
            options.refuse("headerFile");
        }
        return lines(&file);
    }
    if text.trim().is_empty() && !text.contains("\\n") {
        return Vec::new();
    }
    lines(&text.replace("\\n", "\n"))
}

fn check_charset(options: &mut Options<'_>, text: Option<&str>) {
    let Some(name) = options.given("charset") else {
        return;
    };
    let is_known = match name.to_ascii_lowercase().as_str() {
        "utf-8" | "utf8" => true,
        "us-ascii" | "iso-8859-1" | "windows-1252" => text.is_none_or(str::is_ascii),
        _ => false,
    };
    if !is_known {
        options.refuse("charset");
    }
}

fn lines(text: &str) -> Vec<String> {
    if text.is_empty() {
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

fn alternatives(options: &mut Options<'_>) -> Check {
    let mut headers = Vec::new();
    for path in options.words("headerFiles", "") {
        let texts = lines(&options.read(&path).unwrap_or_default());
        if texts.is_empty() {
            options.refuse("headerFiles");
        }
        headers.push(compile(options, "headerFiles", &texts, &[]));
    }
    Box::new(move |source, found| {
        let mut first = None;
        for header in &headers {
            let Some(line) = first_wrong(source, header, 0) else {
                return;
            };
            first = first.or(Some(line));
        }
        if let Some(line) = first {
            found.line(line, MESSAGE);
        }
    })
}

fn compile(
    options: &mut Options<'_>,
    name: &'static str,
    texts: &[String],
    repeated: &[usize],
) -> Vec<Line> {
    let lines = texts.iter().enumerate().map(|(index, text)| Line {
        pattern: options.compile(name, if text.is_empty() { "^$" } else { text }),
        repeats: repeated.contains(&(index + 1)),
    });
    lines.collect()
}

fn patterns(options: &mut Options<'_>) -> Check {
    let texts = header(options);
    let repeated = line_numbers(options, "multiLines");
    let header = compile(options, "header", &texts, &repeated);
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
