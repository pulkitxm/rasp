use anyhow::{Result, anyhow};
use indexmap::IndexMap;

pub(crate) type Section = IndexMap<String, String>;

pub(crate) fn section(text: &str, names: &[&str]) -> Result<Option<(String, Section)>> {
    let mut ini = configparser::ini::Ini::new();
    ini.set_multiline(true);
    let map = ini.read(text.to_owned()).map_err(|error| anyhow!(error))?;
    Ok(names.iter().find_map(|name| {
        map.get(*name).map(|values| {
            let values: Section = values
                .iter()
                .map(|(key, value)| {
                    (
                        key.replace('_', "-"),
                        value.clone().unwrap_or_default().trim().to_owned(),
                    )
                })
                .chain(indented_brackets(text, name))
                .collect();
            ((*name).to_owned(), values)
        })
    }))
}

fn header(line: &str) -> Option<&str> {
    let (name, _) = line.trim_start().strip_prefix('[')?.split_once(']')?;
    Some(name.trim())
}

fn indented_brackets(text: &str, name: &str) -> impl Iterator<Item = (String, String)> {
    let mut inside = false;
    text.lines().filter_map(move |line| {
        let value = line.trim_start();
        let is_indented = value.len() < line.len();
        if !is_indented && let Some(found) = header(line) {
            inside = found.eq_ignore_ascii_case(name);
        }
        (inside && is_indented && value.starts_with('[')).then(|| (value.to_owned(), String::new()))
    })
}

pub(crate) fn without_section(text: &str, name: &str) -> String {
    let mut kept = Vec::new();
    let mut comments = Vec::new();
    let mut inside = false;
    let mut is_below_a_value = false;
    let mut option = None;
    for line in text.split_inclusive('\n') {
        let indent = line.len() - line.trim_start().len();
        let is_a_setting = !is_empty(line) && option.is_none_or(|option| indent <= option);
        if is_a_setting {
            option = Some(indent);
        }
        if is_a_setting && let Some(found) = header(line) {
            kept.append(&mut comments);
            inside = found.eq_ignore_ascii_case(name);
            option = None;
        }
        if !inside {
            kept.push(line);
        } else if line.starts_with(['#', ';']) {
            comments.push(line);
        } else if !line.trim().is_empty() {
            comments.clear();
            is_below_a_value = true;
        } else {
            if is_below_a_value {
                comments.clear();
            } else if !comments.is_empty() {
                comments.push(line);
            }
            is_below_a_value = false;
        }
    }
    kept.append(&mut comments);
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
}
