use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

use super::super::super::super::pattern::Pattern;
use super::super::super::super::xml::attribute;
use super::{Area, Otherwise, Rule, Target};

const DOCTYPES: [&str; 2] = [
    "-//Checkstyle//DTD ImportControl Configuration 1.",
    "-//Puppy Crawl//DTD Import Control 1.",
];

struct Open {
    area: Area,
    name: String,
}

pub(super) fn read(xml: &str) -> Option<Area> {
    let mut reader = Reader::from_str(xml);
    let mut open: Vec<Open> = Vec::new();
    let mut version = None;
    let mut rule_is_open = false;
    loop {
        match reader.read_event().ok()? {
            Event::Decl(_) | Event::Comment(_) => {}
            Event::Text(text) if text.trim_ascii().is_empty() => {}
            Event::DocType(text) => version = Some(version_of(&text)?),
            Event::Start(tag) if is_rule(&tag) => {
                add_rule(&tag, version?, open.last_mut()?)?;
                rule_is_open = true;
            }
            Event::Empty(tag) if is_rule(&tag) => add_rule(&tag, version?, open.last_mut()?)?,
            Event::Start(tag) if !rule_is_open => {
                let area = area(&tag, version?, open.last())?;
                open.push(area);
            }
            Event::Empty(tag) if !rule_is_open => {
                let area = area(&tag, version?, open.last())?.area;
                let Some(parent) = open.last_mut() else {
                    return Some(area);
                };
                parent.area.areas.push(area);
            }
            Event::End(_) if rule_is_open => rule_is_open = false,
            Event::End(_) => {
                let area = open.pop()?.area;
                let Some(parent) = open.last_mut() else {
                    return Some(area);
                };
                parent.area.areas.push(area);
            }
            _ => return None,
        }
    }
}

fn version_of(doctype: &str) -> Option<u32> {
    if doctype.contains('[') {
        return None;
    }
    let mut words = doctype.split_whitespace();
    let is_public = words.next() == Some("import-control") && words.next() == Some("PUBLIC");
    let name = doctype.split(['"', '\'']).nth(1).filter(|_| is_public)?;
    let mut rests = DOCTYPES.iter().filter_map(|start| name.strip_prefix(start));
    let version: u32 = rests.next()?.strip_suffix("//EN")?.parse().ok()?;
    (version <= 5).then_some(version)
}

fn is_rule(tag: &BytesStart<'_>) -> bool {
    matches!(tag.name().as_ref(), "allow" | "disallow")
}

fn has_only(tag: &BytesStart<'_>, version: u32, known: &[(&str, u32)]) -> bool {
    tag.attributes().all(|attribute| {
        attribute.is_ok_and(|attribute| {
            let name = attribute.key.as_ref();
            known
                .iter()
                .any(|(known, since)| *known == name && *since <= version)
        })
    })
}

fn is_set(tag: &BytesStart<'_>, name: &str) -> Option<bool> {
    match attribute(tag, name).as_deref() {
        None => Some(false),
        Some("true") => Some(true),
        Some(_) => None,
    }
}

fn add_rule(tag: &BytesStart<'_>, version: u32, open: &mut Open) -> Option<()> {
    let known = [
        ("pkg", 0),
        ("class", 0),
        ("exact-match", 0),
        ("local-only", 0),
        ("regex", 1),
    ];
    if !open.area.areas.is_empty() || !has_only(tag, version, &known) {
        return None;
    }
    let is_exact = is_set(tag, "exact-match")?;
    let is_regex = is_set(tag, "regex")?;
    let target = match (attribute(tag, "pkg"), is_regex) {
        (Some(name), false) => Target::Package { name, is_exact },
        (Some(name), true) => {
            let end = if is_exact { r"\.[^.]+" } else { r"\..*" };
            Target::Pattern(Pattern::new(&format!("{name}{end}"))?)
        }
        (None, false) => Target::Class(attribute(tag, "class")?),
        (None, true) => Target::Pattern(Pattern::new(&attribute(tag, "class")?)?),
    };
    open.area.rules.push(Rule {
        target,
        is_allowed: tag.name().as_ref() == "allow",
        is_local: is_set(tag, "local-only")?,
    });
    Some(())
}

#[expect(
    clippy::match_same_arms,
    reason = "arms are listed by meaning and keep their order"
)]
fn area(tag: &BytesStart<'_>, version: u32, parent: Option<&Open>) -> Option<Open> {
    let tag_name = tag.name();
    let (key, is_file) = match (tag_name.as_ref(), parent) {
        ("import-control", None) => ("pkg", false),
        ("subpackage", Some(parent)) if !parent.area.is_file => ("name", false),
        ("file", Some(parent)) if !parent.area.is_file && version >= 4 => ("name", true),
        _ => return None,
    };
    let known = [
        (key, 0),
        ("regex", 2),
        ("strategyOnMismatch", if is_file { 9 } else { 3 }),
    ];
    if !has_only(tag, version, &known) {
        return None;
    }
    let otherwise = match attribute(tag, "strategyOnMismatch").as_deref() {
        Some("allowed") => Otherwise::Allow,
        Some("disallowed") => Otherwise::Forbid,
        Some("delegateToParent") if parent.is_some() => Otherwise::AskParent,
        None if parent.is_some() => Otherwise::AskParent,
        None => Otherwise::Forbid,
        _ => return None,
    };
    let own = attribute(tag, key)?;
    let own = if is_set(tag, "regex")? {
        format!("(?:{own})")
    } else {
        quoted(&own)
    };
    let name = match parent.filter(|_| !is_file) {
        Some(parent) => format!(r"{}\.{own}", parent.name),
        None => own,
    };
    Some(Open {
        area: Area {
            exact: Pattern::new(&name)?,
            inside: Pattern::new(&format!(r"{name}\..*"))?,
            is_file,
            otherwise,
            rules: Vec::new(),
            areas: Vec::new(),
        },
        name,
    })
}

fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len());
    for letter in text.chars() {
        if letter.is_ascii_punctuation() {
            quoted.push('\\');
        }
        quoted.push(letter);
    }
    quoted
}
