use std::borrow::Cow;

use anyhow::{Result, anyhow};
use indexmap::IndexMap;

pub(crate) type Section = IndexMap<String, String>;

const REMARKS: [char; 2] = ['#', ';'];

const MASK: &str = "\u{1}";

pub(crate) fn section(text: &str, names: &[&str]) -> Result<Option<(String, Section)>> {
    let mut ini = configparser::ini::Ini::new();
    ini.set_multiline(true);
    let map = ini.read(masked(text)).map_err(|error| anyhow!(error))?;
    Ok(names.iter().find_map(|name| {
        map.get(*name).map(|values| {
            let values: Section = values
                .iter()
                .map(|(key, value)| {
                    (
                        key.replace('_', "-"),
                        value.clone().unwrap_or_default().trim().replace(MASK, "["),
                    )
                })
                .chain(indented_brackets(text, name))
                .collect();
            ((*name).to_owned(), values)
        })
    }))
}

#[derive(Debug, PartialEq, Eq)]
enum Line<'a> {
    Header(&'a str),
    Continued,
    Remark,
    Other,
}

fn without_remark(line: &str) -> &str {
    line.split(REMARKS).next().unwrap_or_default().trim()
}

pub(crate) fn header(line: &str) -> Option<&str> {
    let named = without_remark(line).strip_prefix('[')?;
    Some(named.rsplit_once(']')?.0.trim())
}

fn lines(text: &str) -> impl Iterator<Item = (&str, Line<'_>)> {
    let mut key = None;
    text.split_inclusive('\n').map(move |line| {
        let trimmed = line.trim();
        let indent = line.len() - line.trim_start().len();
        let read = if trimmed.is_empty() {
            Line::Other
        } else if trimmed.starts_with(REMARKS) {
            Line::Remark
        } else if key.is_some_and(|key| indent > key) {
            Line::Continued
        } else if let Some(name) = header(line) {
            key = None;
            Line::Header(name)
        } else {
            key = Some(indent);
            Line::Other
        };
        (line, read)
    })
}

fn masked(text: &str) -> String {
    lines(text)
        .map(|(line, read)| {
            if read == Line::Continued {
                Cow::Owned(line.replacen('[', MASK, 1))
            } else {
                Cow::Borrowed(line)
            }
        })
        .collect()
}

fn indented_brackets(text: &str, name: &str) -> impl Iterator<Item = (String, String)> {
    let mut inside = false;
    lines(text).filter_map(move |(line, read)| {
        if let Line::Header(found) = read {
            inside = found.eq_ignore_ascii_case(name);
        }
        let value = line.trim();
        let is_like_a_header = value.starts_with('[') && value.ends_with(']');
        (inside && read == Line::Continued && is_like_a_header)
            .then(|| (value.to_owned(), String::new()))
    })
}

pub(crate) fn without_section(text: &str, name: &str) -> String {
    let mut kept = Vec::new();
    let mut remarks = Vec::new();
    let mut inside = false;
    let mut is_right_below_a_value = false;
    for (line, read) in lines(text) {
        if let Line::Header(found) = read {
            kept.append(&mut remarks);
            inside = found.eq_ignore_ascii_case(name);
        }
        let is_blank = line.trim().is_empty();
        let goes_on = is_blank && !remarks.is_empty() && !is_right_below_a_value;
        if !inside {
            kept.push(line);
        } else if goes_on || read == Line::Remark {
            remarks.push(line);
        } else {
            remarks.clear();
            is_right_below_a_value = !is_blank;
        }
    }
    kept.append(&mut remarks);
    let mut result = kept.concat();
    while result.ends_with("\n\n") {
        result.truncate(result.len() - 1);
    }
    result
}

pub(crate) fn is_empty(text: &str) -> bool {
    text.lines().all(|line| {
        let line = line.trim();
        line.is_empty() || line.starts_with('#') || line.starts_with(';')
    })
}

pub(crate) fn list(value: &str) -> Vec<String> {
    value
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(crate) fn flag(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => Some(true),
        "false" | "no" | "off" | "0" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{is_empty, list, section, without_section};

    #[test]
    fn reads_multiline_values_and_comments() {
        let text = "[metadata]\nname = shop\n\n[flake8]\nmax_line_length = 100\nextend-ignore =\n    # whitespace before ':'\n    E203,\n    W503\nper-file-ignores =\n    __init__.py:F401\n    tests/*:S101,D\n";
        let (name, values) = section(text, &["flake8"]).unwrap().unwrap();
        assert_eq!(name, "flake8");
        assert_eq!(values["max-line-length"], "100");
        assert_eq!(list(&values["extend-ignore"]), ["E203", "W503"]);
        assert_eq!(
            values["per-file-ignores"]
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>(),
            ["__init__.py:F401", "tests/*:S101,D"]
        );
    }

    #[test]
    fn removes_one_section_and_keeps_the_rest() {
        let text = "[metadata]\nname = shop\n\n[flake8]\nmax-line-length = 100\n\n[isort]\nprofile = black\n";
        assert_eq!(
            without_section(text, "flake8"),
            "[metadata]\nname = shop\n\n[isort]\nprofile = black\n"
        );
        assert_eq!(
            without_section(
                "[flake8]\n# of flake8\nselect = E\n# of flake8\n\n# of isort\n; too\n[isort]\nprofile = black\n",
                "flake8"
            ),
            "# of isort\n; too\n[isort]\nprofile = black\n"
        );
        assert!(is_empty(&without_section(
            "# config\n[flake8]\nselect = E\n",
            "flake8"
        )));
    }

    #[test]
    fn a_header_with_a_comment_behind_it_ends_a_section() {
        for text in [
            "[flake8]\nmax-line-length = 100\n\n# types\n[mypy]  # all of it\nstrict = true\n",
            "[flake8]\n  exclude =\n    [a-c]\n  # types\n\n# types\n[mypy]  # all of it\nstrict = true\n",
            "[flake8] ; lint\nexclude =\n    [a-c]\n    build\n# types\n[mypy]  # all of it\nstrict = true\n",
        ] {
            assert_eq!(
                without_section(text, "flake8"),
                "# types\n[mypy]  # all of it\nstrict = true\n"
            );
        }
    }

    #[test]
    fn a_header_with_a_remark_behind_it_starts_a_section() {
        for remark in [" # mine", " ; mine", "  ", "\t# a [b] c"] {
            let text = format!("[flake8]\nselect = E\n\n[metadata]{remark}\nname = shop\n");
            assert_eq!(
                without_section(&text, "flake8"),
                format!("[metadata]{remark}\nname = shop\n")
            );
            let text = format!("[flake8]{remark}\nselect = E\n\n[metadata]\nname = shop\n");
            let (_, values) = section(&text, &["flake8"]).unwrap().unwrap();
            assert_eq!(values["select"], "E");
            assert_eq!(
                without_section(&text, "flake8"),
                "[metadata]\nname = shop\n"
            );
        }
    }

    #[test]
    fn a_header_may_stand_as_far_in_as_the_settings_above_it() {
        let text = "[flake8]\n  max-line-length = 100\n  [mypy]\n  strict = true\n";
        assert_eq!(
            without_section(text, "flake8"),
            "  [mypy]\n  strict = true\n"
        );
    }

    #[test]
    fn keeps_the_comments_after_the_last_value_of_a_removed_section() {
        let text = "[flake8]\n# the width\nmax-line-length = 100\nextend-ignore =\n    E203\n    # old\n\n# Ask Mia.\n\n; Twice.\n[options]\npackages = find:\n";
        assert_eq!(
            without_section(text, "flake8"),
            "# Ask Mia.\n\n; Twice.\n[options]\npackages = find:\n"
        );
    }

    #[test]
    fn an_indented_line_in_brackets_belongs_to_the_value_above_it() {
        let text = "[flake8]\nper-file-ignores =\n    a.py: F401\n    [ab].py: E1\n    [c]\nignore = W5\n[metadata]\nname = shop\n";
        let (_, values) = section(text, &["flake8"]).unwrap().unwrap();
        assert_eq!(values["ignore"], "W5");
        assert_eq!(
            values["per-file-ignores"]
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>(),
            ["a.py: F401", "[ab].py: E1", "[c]"]
        );
        assert_eq!(without_section(text, "flake8"), "[metadata]\nname = shop\n");
    }

    #[test]
    fn a_remark_right_above_the_next_section_stays() {
        let text =
            "[flake8]\n# a width\nselect = E\n# gone\n\n# the package\n[metadata]\nname = shop\n";
        assert_eq!(
            without_section(text, "flake8"),
            "# the package\n[metadata]\nname = shop\n"
        );
    }
}
