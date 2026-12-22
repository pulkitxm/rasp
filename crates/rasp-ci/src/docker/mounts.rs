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
    ("env", "env", Shape::Text, &["secret", "ssh"]),
    ("from", "from", Shape::Text, &["bind", "cache"]),
    ("gid", "gid", Shape::Text, &["cache", "secret", "ssh"]),
    ("id", "id", Shape::Text, &["cache", "secret", "ssh"]),
    ("mode", "mode", Shape::Text, &["cache", "secret", "ssh"]),
    ("readonly", "access", Shape::Switch, &["bind", "cache"]),
    ("ro", "access", Shape::Switch, &["bind", "cache"]),
    ("readwrite", "access", Shape::Switch, &["bind", "cache"]),
    ("rw", "access", Shape::Switch, &["bind", "cache"]),
    ("relabel", "relabel", Shape::OneOf(RELABEL), &["bind"]),
    ("Z", "relabel", Shape::Flag, &["bind"]),
    ("z", "relabel", Shape::Flag, &["bind"]),
    ("required", "required", Shape::Switch, &["secret", "ssh"]),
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
    ("dst", "target", Shape::Text, TYPES),
    ("destination", "target", Shape::Text, TYPES),
    ("uid", "uid", Shape::Text, &["cache", "secret", "ssh"]),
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
        .find(|choice| cursor.eat_text(choice))
        .map_or_else(|| cursor.stop(), |choice| Ok(String::from(*choice)))
}

fn mount(cursor: &mut Cursor<'_>) -> Parsed<Mount> {
    let mut kind: Option<String> = None;
    let mut kinds = 0;
    let mut options: Vec<(String, String)> = Vec::new();
    let mut groups: Vec<(&str, &[&str])> = Vec::new();
    loop {
        if eat_raw(cursor, "type=") {
            kind = Some(one_of(cursor, TYPES)?);
            kinds += 1;
        } else {
            let (group, allowed, value) = option(cursor)?;
            options.push((String::from(group), value));
            groups.push((group, allowed));
        }
        if !cursor.eat(',') {
            break;
        }
    }
    let kind = kind.unwrap_or_else(|| String::from("bind"));
    if kinds > 1 || !valid(&kind, &groups) {
        return cursor.stop();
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

fn eat_raw(cursor: &mut Cursor<'_>, wanted: &str) -> bool {
    let start = cursor.position;
    let end = start + wanted.chars().count();
    let found = cursor.raw_text(start, end) == wanted;
    if found {
        cursor.position = end;
    }
    found
}

fn option(cursor: &mut Cursor<'_>) -> Parsed<(&'static str, &'static [&'static str], String)> {
    let start = cursor.position;
    for (name, group, shape, kinds) in OPTIONS {
        if !eat_raw(cursor, name) {
            continue;
        }
        let value = match shape {
            Shape::Flag => String::new(),
            Shape::Switch => switch(cursor),
            Shape::Text | Shape::OneOf(_) if !eat_raw(cursor, "=") => {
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
    let start = cursor.position;
    if cursor.eat('"') {
        let value = cursor.take_while(|character| character != '"' && character != '\n');
        if cursor.eat('"') {
            return Ok(value);
        }
        cursor.position = start;
    }
    let value = cursor.take_while(|character| !is_space(character) && character != ',');
    if value.is_empty() {
        cursor.stop()
    } else {
        Ok(value)
    }
}
