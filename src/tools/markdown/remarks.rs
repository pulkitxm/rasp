use serde_json::{Map, Value};

use super::rules::{RULES, Set};

#[derive(Debug)]
pub(super) struct Switches {
    whole_file: Set,
    lines: Vec<Set>,
}

impl Switches {
    pub(super) fn new(text: &str, on: Set, unnamed: Set) -> Self {
        let mut first = on;
        for remark in remarks(text) {
            match &*remark.action {
                "enable-file" => enable(&mut first, remark.names, unnamed),
                "disable-file" => disable(&mut first, remark.names),
                _ => {}
            }
        }
        let is_by_line = remarks(text).any(|remark| !remark.action.ends_with("-file"));
        let lines = if is_by_line {
            by_line(text, on, first, unnamed)
        } else {
            Vec::new()
        };
        Self {
            whole_file: first,
            lines,
        }
    }

    pub(super) fn has(&self, rule: usize, line: usize) -> bool {
        self.lines
            .get(line.saturating_sub(1))
            .unwrap_or(&self.whole_file)
            .has(rule)
    }

    pub(super) fn ever_on(&self) -> Set {
        if self.lines.is_empty() {
            return self.whole_file;
        }
        self.lines.iter().copied().fold(Set::default(), Set::or)
    }
}

fn by_line(text: &str, configured: Set, first: Set, unnamed: Set) -> Vec<Set> {
    let (mut captured, mut now) = (configured, first);
    let mut lines = Vec::new();
    for line in text.split('\n') {
        for remark in remarks(line) {
            match &*remark.action {
                "capture" => captured = now,
                "restore" => now = captured,
                "enable" => enable(&mut now, remark.names, unnamed),
                "disable" => disable(&mut now, remark.names),
                _ => {}
            }
        }
        lines.push(now);
    }
    for (at, line) in text.split('\n').enumerate() {
        for remark in remarks(line) {
            let at = match &*remark.action {
                "disable-line" => at,
                "disable-next-line" => at.saturating_add(1),
                _ => continue,
            };
            if let Some(line) = lines.get_mut(at) {
                disable(line, remark.names);
            }
        }
    }
    lines
}

fn enable(set: &mut Set, names: &str, unnamed: Set) {
    let meant = meant_by(names);
    *set = set.or(if names.trim().is_empty() {
        meant.without(unnamed)
    } else {
        meant
    });
}

fn disable(set: &mut Set, names: &str) {
    *set = set.without(meant_by(names));
}

fn meant_by(names: &str) -> Set {
    let is_every = names.trim().is_empty();
    let mut meant = Set::default();
    for (at, rule) in RULES.iter().enumerate() {
        let is_meant = || names.split_whitespace().any(|name| rule.is_meant_by(name));
        meant.set(at, is_every || is_meant());
    }
    meant
}

struct Remark<'a> {
    action: String,
    names: &'a str,
}

const ACTIONS: &[&str] = &[
    "disable",
    "enable",
    "capture",
    "restore",
    "disable-file",
    "enable-file",
    "disable-line",
    "disable-next-line",
    "configure-file",
];

fn remarks(text: &str) -> impl Iterator<Item = Remark<'_>> {
    let mut rest = text;
    std::iter::from_fn(move || {
        loop {
            let at = rest.find("<!--")?;
            rest = rest.get(at.saturating_add(4)..)?;
            let Some((action, after)) = action(rest) else {
                continue;
            };
            let end = after.find("-->")?;
            rest = after;
            return Some(Remark {
                action,
                names: after.get(..end)?,
            });
        }
    })
}

fn action(text: &str) -> Option<(String, &str)> {
    const PREFIX: &str = "markdownlint-";
    let text = text.trim_start();
    let prefix = text.get(..PREFIX.len())?;
    let rest = text.get(PREFIX.len()..)?;
    let end = rest.find(|c: char| !c.is_ascii_alphabetic() && c != '-')?;
    let word = rest.get(..end)?;
    let is_closed = rest.get(end..)?.starts_with('>') && word.ends_with("--");
    let word = if is_closed {
        word.strip_suffix("--")?
    } else {
        rest.get(end..)?
            .starts_with(char::is_whitespace)
            .then_some(word)?
    };
    let action = word.to_ascii_lowercase();
    (prefix.eq_ignore_ascii_case(PREFIX) && ACTIONS.contains(&&*action))
        .then(|| (action, rest.get(word.len()..).unwrap_or_default()))
}

pub(super) fn configured(text: &str) -> Map<String, Value> {
    remarks(text)
        .filter(|remark| remark.action == "configure-file")
        .filter_map(|remark| serde_json::from_str::<Map<String, Value>>(remark.names).ok())
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{RULES, Set, Switches};

    fn lines_with(text: &str, id: &str) -> Vec<usize> {
        let mut every = Set::default();
        (0..RULES.len()).for_each(|rule| every.set(rule, true));
        let switches = Switches::new(text, every, Set::default());
        let rule = RULES.iter().position(|rule| rule.id == id).unwrap();
        (1..=text.split('\n').count())
            .filter(|line| switches.has(rule, *line))
            .collect()
    }

    #[test]
    fn a_remark_without_names_leaves_unnamed_rules_off() {
        let rule = RULES.iter().position(|rule| rule.id == "MD013").unwrap();
        let mut unnamed = Set::default();
        unnamed.set(rule, true);
        for (text, on) in [
            ("<!-- markdownlint-enable -->\na", [false, false]),
            ("<!-- markdownlint-enable-file -->\na", [false, false]),
            ("<!-- markdownlint-enable MD013 -->\na", [true, true]),
            (
                "<!-- markdownlint-enable MD013 -->\n<!-- markdownlint-enable -->",
                [true, true],
            ),
        ] {
            let switches = Switches::new(text, Set::default(), unnamed);
            assert_eq!([1, 2].map(|line| switches.has(rule, line)), on, "{text:?}");
        }
    }

    #[test]
    fn remarks_switch_rules_off_and_on() {
        for (text, on) in [
            ("a\n<!-- markdownlint-disable -->\nb", vec![1]),
            ("a\n<!-- markdownlint-disable MD013 MD001 -->\nb", vec![1]),
            ("a\n<!--markdownlint-disable line-length-->\nb", vec![1]),
            ("a\n<!-- MARKDOWNLINT-DISABLE md013 -->\nb", vec![1]),
            ("a\n<!-- markdownlint-disable MD001 -->\nb", vec![1, 2, 3]),
            ("a\n<!-- markdownlint-disable-->\nb", vec![1]),
            ("a\n<!-- markdownlint-disablement -->\nb", vec![1, 2, 3]),
            ("a <!-- markdownlint-disable-line -->\nb", vec![2]),
            (
                "<!-- markdownlint-disable-next-line line_length -->\na\nb",
                vec![1, 3],
            ),
            ("a\n<!-- markdownlint-disable-file -->", vec![]),
            (
                "<!-- markdownlint-disable --><!-- markdownlint-enable MD013 -->",
                vec![1],
            ),
            (
                "<!-- markdownlint-capture -->\n<!-- markdownlint-disable -->\n<!-- markdownlint-restore -->",
                vec![1, 3],
            ),
        ] {
            assert_eq!(lines_with(text, "MD013"), on, "{text:?}");
        }
    }
}
