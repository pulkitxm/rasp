use std::path::Path;

pub(super) const REFUSED: &str = "rasp did not run RuboCop";

const TAKES_A_VALUE: [&str; 13] = [
    "cache",
    "cache-root",
    "config",
    "exclude-limit",
    "explain",
    "fail-level",
    "format",
    "list-enabled-cops-for",
    "max-offenses-per-cop",
    "out",
    "plugin",
    "require",
    "stdin",
];

const SHORT_WITH_A_VALUE: &str = "Ccfors";

const SHORT_ALONE: &str = "ADEFLPSVadhlvx";

const SOURCES: [&str; 2] = [".rubocop", "RUBOCOP_OPTS"];

pub(super) struct Word {
    pub(super) text: String,
    source: &'static str,
}

pub(super) fn own(dir: &Path) -> Vec<Word> {
    let file = std::fs::read(dir.join(".rubocop"))
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let env = std::env::var_os("RUBOCOP_OPTS").map(|value| value.to_string_lossy().into_owned());
    [file, env]
        .into_iter()
        .zip(SOURCES)
        .flat_map(|(options, source)| {
            split(&options.unwrap_or_default())
                .into_iter()
                .map(move |text| Word { text, source })
        })
        .collect()
}

pub(super) fn refusal(words: &[Word]) -> Option<String> {
    if let Some(word) = words.iter().find(|word| word.text == "--") {
        return Some(format!(
            "{REFUSED}, because `{}` holds `--`, after which RuboCop takes every argument of rasp as a path",
            word.source
        ));
    }
    let last = words.last().filter(|word| needs_a_value(&word.text))?;
    Some(format!(
        "{REFUSED}, because `{}` ends in `{}`, which would take the next argument of rasp as its value",
        last.source, last.text
    ))
}

fn needs_a_value(word: &str) -> bool {
    if let Some(long) = word.strip_prefix("--") {
        return abbreviates(long);
    }
    let Some(mut short) = word.strip_prefix('-') else {
        return false;
    };
    loop {
        let mut letters = short.chars();
        let Some(first) = letters.next() else {
            return false;
        };
        if SHORT_WITH_A_VALUE.contains(first) {
            return letters.next().is_none();
        }
        if !SHORT_ALONE.contains(first) {
            return abbreviates(short);
        }
        short = letters.as_str().trim_start_matches('-');
    }
}

fn abbreviates(long: &str) -> bool {
    let long = long.to_ascii_lowercase().replace('_', "-");
    !long.is_empty()
        && TAKES_A_VALUE.iter().any(|name| {
            let mut parts = name.split('-');
            long.split('-')
                .all(|typed| parts.next().is_some_and(|part| part.starts_with(typed)))
        })
}

fn split(line: &str) -> Vec<String> {
    let is_space = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c');
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\0' => break,
            c if is_space(c) => words.extend(word.take()),
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => word.push(c),
                        None => return Vec::new(),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(c @ ('$' | '`' | '"' | '\\' | '\n')) => word.push(c),
                            Some(c) => word.extend(['\\', c]),
                            None => return Vec::new(),
                        },
                        Some(c) => word.push(c),
                        None => return Vec::new(),
                    }
                }
            }
            '\\' => {
                let word = word.get_or_insert_default();
                match chars.next() {
                    Some('\n') => word.push_str("\\\n"),
                    Some(c) => word.push(c),
                    None => word.push('\\'),
                }
            }
            c => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

#[cfg(test)]
mod tests {
    use super::{Word, needs_a_value, refusal, split};

    #[test]
    fn options_split_as_ruby_splits_them() {
        for (line, wanted) in [
            ("-A --", &["-A", "--"][..]),
            ("  -a\n\t-D  \r\n", &["-a", "-D"]),
            ("-A # --", &["-A", "#", "--"]),
            ("'a b' \"c d\" e\\ f", &["a b", "c d", "e f"]),
            (r#"a"b"'c' """#, &["abc", ""]),
            (r#""\$ \n \" \\""#, &[r#"$ \n " \"#]),
            ("-o\\\nx", &["-o\\\nx"]),
            ("\u{feff}-A \u{a0}--", &["\u{feff}-A", "\u{a0}--"]),
            ("-A '--", &[]),
            ("", &[]),
        ] {
            assert_eq!(split(line), wanted, "{line:?}");
        }
    }

    #[test]
    fn an_option_that_needs_a_value_is_known_in_every_spelling() {
        for word in [
            "--cache-root",
            "--cache-r",
            "--REQ",
            "--require",
            "--out",
            "--format",
            "--config",
            "--plugin",
            "--stdin",
            "--fail-level",
            "-o",
            "-r",
            "-c",
            "-f",
            "-C",
            "-s",
            "-Ac",
            "-aDr",
            "--cache_root",
            "--CACHE_ROOT",
            "--c-r",
            "--ca_ro",
            "--l-e-c-f",
            "--list_enabled_cops_for",
            "--explain",
            "--fa-le",
            "-d-a-c",
        ] {
            assert!(needs_a_value(word), "{word}");
        }
        for word in [
            "-A",
            "-aD",
            "-x",
            "-ofile",
            "-rrubocop-rspec",
            "-Ac.yml",
            "-cache-root",
            "--require=x",
            "--autocorrect-all",
            "--force-exclusion",
            "--display-cop-names",
            "--color",
            "--no-color",
            "--server",
            "--safe",
            "--only",
            "--except",
            "--extra-details",
            "--list-target-files",
            "--fail-fast",
            "-d-st",
            "--",
            "-",
            "lib/a.rb",
            "",
        ] {
            assert!(!needs_a_value(word), "{word}");
        }
    }

    #[test]
    fn options_that_would_swallow_those_of_rasp_are_refused() {
        let words = |texts: &[&str]| {
            texts
                .iter()
                .map(|text| Word {
                    text: (*text).to_owned(),
                    source: ".rubocop",
                })
                .collect::<Vec<_>>()
        };
        for refused in [&["-A", "--"][..], &["--", "lib"], &["-A", "-o"]] {
            assert!(refusal(&words(refused)).is_some(), "{refused:?}");
        }
        for run in [&["-A"][..], &["--require", "x"], &["-o", "report"], &[]] {
            assert!(refusal(&words(run)).is_none(), "{run:?}");
        }
    }
}
