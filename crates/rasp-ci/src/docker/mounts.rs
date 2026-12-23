use super::ast::{Mount, RunFlags};
use super::cursor::{Cursor, Parsed, Stop, is_space};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Text,
    Switch,
    Flag,
    OneOf(&'static [&'static str]),
}

const TYPES: &[&str] = &["bind", "cache", "secret", "ssh", "tmpfs"];
const SHARING: &[&str] = &["locked", "private", "shared"];
const RELABEL: &[&str] = &["private", "shared"];

const OPTIONS: [(&str, &str, Shape, &[&str]); 21] = [
    ("Z", "relabel", Shape::Flag, &["bind"]),
    ("destination", "target", Shape::Text, TYPES),
    ("dst", "target", Shape::Text, TYPES),
    ("env", "env", Shape::Text, &["secret", "ssh"]),
    ("from", "from", Shape::Text, &["bind", "cache"]),
    ("gid", "gid", Shape::Text, &["cache", "secret", "ssh"]),
    ("id", "id", Shape::Text, &["cache", "secret", "ssh"]),
    ("mode", "mode", Shape::Text, &["cache", "secret", "ssh"]),
    ("readonly", "access", Shape::Switch, &["bind", "cache"]),
    ("readwrite", "access", Shape::Switch, &["bind", "cache"]),
    ("relabel", "relabel", Shape::OneOf(RELABEL), &["bind"]),
    ("required", "required", Shape::Switch, &["secret", "ssh"]),
    ("ro", "access", Shape::Switch, &["bind", "cache"]),
    ("rw", "access", Shape::Switch, &["bind", "cache"]),
    ("sharing", "sharing", Shape::OneOf(SHARING), &["cache"]),
    ("size", "size", Shape::Text, &["tmpfs"]),
    (
        "source",
        "source",
        Shape::Text,
        &["bind", "cache", "secret", "ssh"],
    ),
    (
        "src",
        "source",
        Shape::Text,
        &["bind", "cache", "secret", "ssh"],
    ),
    ("target", "target", Shape::Text, TYPES),
    ("uid", "uid", Shape::Text, &["cache", "secret", "ssh"]),
    ("z", "relabel", Shape::Flag, &["bind"]),
];

pub(super) fn run_flags(cursor: &mut Cursor<'_>) -> Parsed<RunFlags> {
    let mut flags = RunFlags::default();
    let mut any = false;
    loop {
        let start = cursor.here();
        if cursor.eat_text("--mount=") {
            flags.mounts.push(mount(cursor)?);
        } else if cursor.eat_text("--network=") {
            flags.network = Some(one_of(cursor, &["default", "host", "none"])?);
        } else if cursor.eat_text("--security=") {
            flags.security = Some(one_of(cursor, &["insecure", "sandbox"])?);
        } else if any && cursor.eat_text("--") {
            return Err(Stop(start));
        } else {
            return Ok(flags);
        }
        any = true;
        cursor.blanks()?;
    }
}

fn one_of(cursor: &mut Cursor<'_>, choices: &[&str]) -> Parsed<String> {
    choices
        .iter()
        .find(|choice| cursor.eat_raw(choice))
        .map_or(Err(Stop(cursor.position)), |choice| {
            Ok(String::from(*choice))
        })
}

fn mount(cursor: &mut Cursor<'_>) -> Parsed<Mount> {
    let mut kind: Option<String> = None;
    let mut kinds = 0;
    let mut options: Vec<(String, String)> = Vec::new();
    let mut groups: Vec<(&str, &[&str])> = Vec::new();
    loop {
        if cursor.eat_raw("type=") {
            kind = Some(one_of(cursor, TYPES)?);
            kinds += 1;
        } else {
            let (group, allowed, value) = option(cursor)?;
            options.push((String::from(group), value));
            groups.push((group, allowed));
        }
        if !cursor.eat_raw(",") {
            break;
        }
    }
    let kind = kind.unwrap_or_else(|| String::from("bind"));
    if kinds > 1 || !valid(&kind, &groups) {
        return Err(Stop(cursor.position));
    }
    let target = options
        .iter()
        .find(|(group, _)| group == "target")
        .map(|(_, value)| value.clone());
    Ok(Mount {
        kind,
        target,
        options,
    })
}

fn valid(kind: &str, groups: &[(&str, &[&str])]) -> bool {
    let repeated = groups.iter().enumerate().any(|(index, (group, _))| {
        groups
            .iter()
            .take(index)
            .any(|(earlier, _)| earlier == group)
    });
    let allowed = groups.iter().all(|(_, kinds)| kinds.contains(&kind));
    let targeted =
        matches!(kind, "secret" | "ssh") || groups.iter().any(|(group, _)| *group == "target");
    allowed && targeted && !repeated
}

fn option(cursor: &mut Cursor<'_>) -> Parsed<(&'static str, &'static [&'static str], String)> {
    let start = cursor.position;
    for (name, group, shape, kinds) in OPTIONS {
        if !cursor.eat_raw(name) {
            continue;
        }
        let value = match shape {
            Shape::Flag => String::new(),
            Shape::Switch => switch(cursor),
            Shape::Text | Shape::OneOf(_) if !cursor.eat_raw("=") => {
                cursor.position = start;
                continue;
            }
            Shape::Text => text(cursor)?,
            Shape::OneOf(choices) => one_of(cursor, choices)?,
        };
        return Ok((group, kinds, value));
    }
    Err(Stop(start))
}

fn switch(cursor: &mut Cursor<'_>) -> String {
    for value in ["=true", "=false"] {
        if cursor.eat_text_any_case(value) {
            return String::from(value);
        }
    }
    String::new()
}

fn text(cursor: &mut Cursor<'_>) -> Parsed<String> {
    if cursor.eat_raw("\"") {
        return quoted(cursor);
    }
    let value = cursor.take_folded(|character| !is_space(character) && character != ',');
    if value.is_empty() {
        cursor.stop()
    } else {
        Ok(value)
    }
}

fn quoted(cursor: &mut Cursor<'_>) -> Parsed<String> {
    let mut value = String::new();
    loop {
        let end = value_end(cursor);
        value.push_str(&cursor.raw_text(cursor.position, end));
        cursor.position = end;
        if cursor.eat_raw("\"") {
            return Ok(value);
        }
        let escaped = cursor
            .raw(cursor.position + 1)
            .filter(|character| character.is_ascii_digit() || "\"\\'abfnrtv".contains(*character));
        let Some(escaped) = escaped else {
            return Err(Stop(cursor.position));
        };
        value.push(escaped);
        cursor.position += 2;
    }
}

fn value_end(cursor: &Cursor<'_>) -> usize {
    (cursor.position..cursor.end())
        .find(|&position| matches!(cursor.raw(position), Some('"' | '\\')))
        .unwrap_or_else(|| cursor.end())
}
