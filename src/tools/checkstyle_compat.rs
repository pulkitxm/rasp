use std::borrow::Cow;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::Result;
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use rasp_java::lint::checkstyle::project::{self, Known};
use regex::{Captures, Regex};

const MAX_STEPS: usize = 64;
const MAX_STEPS_WITHOUT_JAVA: usize = 1024;

pub(crate) struct LeftOut {
    pub(crate) line: usize,
    pub(crate) message: String,
}

pub(crate) struct Adapted {
    pub(crate) config: PathBuf,
    pub(crate) left_out: Vec<LeftOut>,
    _dir: tempfile::TempDir,
}

pub(crate) fn adapt(
    config: &Path,
    folder: &Path,
    mut load: impl FnMut(&Path) -> Result<Option<String>>,
) -> Result<Option<Adapted>> {
    let Some(mut error) = load(config)? else {
        return Ok(None);
    };
    let dir = crate::crash::folder()?;
    let adapted = dir.path().join("checkstyle.xml");
    let bytes = rasp_write::read(config)?;
    let is_latin = std::str::from_utf8(&bytes).is_err();
    let text = decoded(&bytes);
    let mut text = without_mark(&text).to_owned();
    let english = in_english(&text);
    if english != text {
        std::fs::write(&adapted, encoded(&english, is_latin))?;
        let Some(told) = load(&adapted)? else {
            return Ok(None);
        };
        error = told;
    }
    let mut left_out = Vec::new();
    for _ in 0..MAX_STEPS {
        let Some((next, note)) =
            reported(&error).and_then(|fault| step(&text, &fault, None, folder))
        else {
            return Ok(None);
        };
        text = next;
        left_out.extend(note);
        std::fs::write(&adapted, encoded(&in_english(&text), is_latin))?;
        if let Some(next) = load(&adapted)? {
            error = next;
            continue;
        }
        std::fs::write(&adapted, encoded(&text, is_latin))?;
        return Ok(Some(Adapted {
            config: adapted,
            left_out,
            _dir: dir,
        }));
    }
    Ok(None)
}

fn in_english(text: &str) -> String {
    blanked_language(text, |item| {
        !item.value.contains("${")
            || item
                .default
                .as_deref()
                .is_some_and(|value| !value.is_empty())
    })
}

pub(crate) fn without_language(text: &str) -> String {
    blanked_language(text, |_| true)
}

fn blanked_language(text: &str, is_left_out: impl Fn(&Element) -> bool) -> String {
    let translates = |item: &&Element| {
        !item.module && item.name == "localeLanguage" && item.parent == Some(0) && is_left_out(item)
    };
    elements(text)
        .and_then(|all| {
            all.iter()
                .rev()
                .filter(translates)
                .try_fold(text.to_owned(), |text, item| {
                    blanked(&text, item.start, item.end)
                })
        })
        .unwrap_or_else(|| text.to_owned())
}

pub(crate) fn basedir(config: &str, folder: &Path, properties: &[String]) -> Option<PathBuf> {
    let all = elements(config)?;
    let item = all
        .iter()
        .find(|item| !item.module && item.name == "basedir" && item.parent == Some(0))?;
    let mut missing = false;
    let value = UNSET.replace_all(&item.value, |found: &Captures<'_>| {
        let name = found.get(1).map_or("", |name| name.as_str());
        let start = format!("-D{name}=");
        let set = properties
            .iter()
            .find_map(|property| property.strip_prefix(&start));
        if set.is_none() && name == "config_loc" {
            return folder.to_string_lossy().into_owned();
        }
        missing |= set.is_none();
        set.unwrap_or_default().to_owned()
    });
    let value = if missing {
        item.default.as_deref().unwrap_or_default()
    } else {
        value.as_ref()
    };
    (!value.is_empty()).then(|| PathBuf::from(value))
}

static UNSET: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(
        clippy::expect_used,
        reason = "the pattern is a constant exercised by the tests"
    )]
    Regex::new(r"\$\{([^}]*)\}").expect("valid property pattern")
});

pub(crate) fn decoded(bytes: &[u8]) -> Cow<'_, str> {
    std::str::from_utf8(bytes).map_or_else(
        |_| bytes.iter().copied().map(char::from).collect(),
        Cow::Borrowed,
    )
}

fn encoded(text: &str, is_latin: bool) -> Vec<u8> {
    let latin = text.chars().map(|c| u8::try_from(c).ok());
    let latin: Option<Vec<u8>> = latin.take_while(|_| is_latin).collect();
    latin
        .filter(|_| is_latin)
        .unwrap_or_else(|| text.as_bytes().to_vec())
}

fn without_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

#[derive(Debug, Clone)]
struct Element {
    module: bool,
    property: bool,
    name: String,
    value: String,
    default: Option<String>,
    parent: Option<usize>,
    start: usize,
    close: usize,
    end: usize,
}

impl Element {
    fn names(&self, file: &str) -> bool {
        let values = std::iter::once(&self.value).chain(&self.default);
        values.into_iter().any(|value| {
            value.rsplit_once('}').map_or(value == file, |(_, tail)| {
                !tail.is_empty() && file.ends_with(tail)
            })
        })
    }
}

fn elements(text: &str) -> Option<Vec<Element>> {
    let mut reader = Reader::from_str(text);
    let mut found: Vec<Element> = Vec::new();
    let mut open: Vec<Option<usize>> = Vec::new();
    loop {
        let start = usize::try_from(reader.buffer_position()).ok()?;
        let event = reader.read_event().ok()?;
        let end = usize::try_from(reader.buffer_position()).ok()?;
        match event {
            Event::Eof => return Some(found),
            Event::GeneralRef(_) => return None,
            Event::Start(tag) => {
                open.push(Some(found.len()));
                found.push(element(&tag, &open, start, end));
            }
            Event::Empty(tag) => {
                open.push(None);
                found.push(element(&tag, &open, start, end));
                _ = open.pop();
            }
            Event::End(_) => {
                let closed = open.pop()?.and_then(|index| found.get_mut(index))?;
                closed.close = start;
                closed.end = end;
            }
            _ => {}
        }
    }
}

fn element(tag: &BytesStart<'_>, open: &[Option<usize>], start: usize, end: usize) -> Element {
    let attribute = |name: &str| {
        let found = tag.try_get_attribute(name).ok().flatten()?;
        let value = found.normalized_value(XmlVersion::Implicit1_0);
        let value = value.map_or_else(|_| found.value.to_string(), Cow::into_owned);
        Some(value.trim().to_owned())
    };
    let parents = open.len().saturating_sub(1);
    Element {
        module: tag.name().as_ref() == "module",
        property: tag.name().as_ref() == "property",
        name: attribute("name").unwrap_or_default(),
        value: attribute("value").unwrap_or_default(),
        default: attribute("default"),
        parent: open.iter().take(parents).next_back().copied().flatten(),
        start,
        close: end,
        end,
    }
}

struct Errors {
    module: Regex,
    unknown_module: Regex,
    unknown_property: Regex,
    unknown_token: Regex,
    wrong_parent: Regex,
    wrong_child: Regex,
    unset: Regex,
    missing_file: Regex,
}

static ERRORS: LazyLock<Errors> = LazyLock::new(|| {
    #[expect(
        clippy::expect_used,
        reason = "the patterns are constants exercised by the tests"
    )]
    let pattern = |pattern: &str| Regex::new(pattern).expect("valid checkstyle error pattern");
    Errors {
        module: pattern(r"cannot initialize module (\S+)"),
        unknown_module: pattern("Unable to instantiate '([^']+)' class"),
        unknown_property: pattern("Property '([^']+)' does not exist"),
        unknown_token: pattern(
            r#"Token "([^"]+)" was not found in Acceptable tokens list in check (\S+)"#,
        ),
        wrong_parent: pattern(r"(\S+) is not allowed as a parent of (\S+)"),
        wrong_child: pattern(r"(\S+) is not allowed as a child in Checker"),
        unset: pattern(r"Property \$\{([^}]+)\} has not been set"),
        missing_file: pattern(r"(?m)Unable to find: (.+?)\s*$"),
    }
});

fn simple(name: &str) -> &str {
    let name = name.rsplit('.').next().unwrap_or(name);
    name.strip_suffix("Check").unwrap_or(name)
}

#[derive(Debug, PartialEq, Eq)]
enum Fault {
    UnknownModule(String),
    UnknownProperty { owner: String, name: String },
    UnknownToken { owner: String, token: String },
    WrongParent { module: String, parent: String },
    Unset(String),
    MissingFile(String),
    Other { module: String, reason: String },
}

fn reported(error: &str) -> Option<Fault> {
    let first = |regex: &Regex, group: usize| {
        regex
            .captures(error)
            .and_then(|caps| caps.get(group))
            .map(|found| found.as_str().to_owned())
    };
    let failing = ERRORS
        .module
        .captures_iter(error)
        .filter_map(|caps| caps.get(1))
        .last()
        .map(|found| found.as_str().to_owned());
    if let Some(name) = first(&ERRORS.unknown_module, 1) {
        return Some(Fault::UnknownModule(name));
    }
    if let Some(name) = first(&ERRORS.unknown_property, 1) {
        return Some(Fault::UnknownProperty {
            owner: failing?,
            name,
        });
    }
    if let Some(token) = first(&ERRORS.unknown_token, 1) {
        return Some(Fault::UnknownToken {
            owner: first(&ERRORS.unknown_token, 2)?,
            token,
        });
    }
    if let Some(module) = first(&ERRORS.wrong_parent, 2) {
        return Some(Fault::WrongParent {
            module,
            parent: first(&ERRORS.wrong_parent, 1)?,
        });
    }
    if let Some(module) = first(&ERRORS.wrong_child, 1) {
        return Some(Fault::WrongParent {
            module,
            parent: "Checker".to_owned(),
        });
    }
    if let Some(name) = first(&ERRORS.unset, 1) {
        return Some(Fault::Unset(name));
    }
    if let Some(name) = first(&ERRORS.missing_file, 1) {
        return Some(Fault::MissingFile(name));
    }
    let reason = error
        .lines()
        .rfind(|line| line.starts_with("Caused by: "))
        .and_then(|line| line.split_once("Exception: "))
        .map_or("Checkstyle 14.5.0 cannot set it up", |(_, reason)| {
            reason.trim()
        });
    Some(Fault::Other {
        module: failing?,
        reason: reason.to_owned(),
    })
}

fn step(
    text: &str,
    fault: &Fault,
    place: Option<usize>,
    folder: &Path,
) -> Option<(String, Option<LeftOut>)> {
    let all = elements(text)?;
    let faulty = place.and_then(|place| all.get(place));
    let named = |name: &str| {
        all.iter()
            .find(|item| item.module && item.name == name)
            .or_else(|| {
                all.iter()
                    .find(|item| item.module && simple(&item.name) == simple(name))
            })
    };
    match fault {
        Fault::UnknownModule(name) => {
            leave_out(text, faulty.or_else(|| named(name))?, &unknown(name))
        }
        Fault::UnknownProperty { owner, name } => {
            let owner = simple(owner);
            let is_faulty = |item: &&Element| {
                !item.module
                    && item.name == *name
                    && parent(&all, item).is_some_and(|parent| simple(&parent.name) == owner)
            };
            let property = faulty.or_else(|| all.iter().find(is_faulty))?;
            let reason = format!("`{owner}` has no property `{name}` in Checkstyle 14.5.0");
            leave_out(text, property, &reason)
        }
        Fault::UnknownToken { owner, token } => {
            let owner = simple(owner);
            let is_faulty = |item: &&Element| {
                !item.module
                    && item.value.split(',').any(|name| name.trim() == token)
                    && parent(&all, item).is_some_and(|parent| simple(&parent.name) == owner)
            };
            let tokens = faulty.or_else(|| all.iter().find(is_faulty))?;
            without_token(text, parent(&all, tokens)?, tokens, token)
        }
        Fault::WrongParent { module, parent } => {
            let wrong = simple(parent);
            let is_wrong = |item: &&Element| {
                let owner = self::parent(&all, item).map(|owner| simple(&owner.name));
                item.module && simple(&item.name) == simple(module) && owner == Some(wrong)
            };
            let module = faulty.or_else(|| all.iter().find(is_wrong))?;
            let right = if wrong == "TreeWalker" {
                "Checker"
            } else {
                "TreeWalker"
            };
            let Some(right) = named(right).filter(|right| right.end > right.close) else {
                let reason = format!("Checkstyle 14.5.0 does not allow it in `{wrong}`");
                return leave_out(text, module, &reason);
            };
            Some((moved(text, module, right)?, None))
        }
        Fault::Unset(name) => {
            let placeholder = format!("${{{name}}}");
            let is_user = |item: &&Element| item.property && item.value.contains(&placeholder);
            let user = faulty.or_else(|| all.iter().find(is_user))?;
            let owner = parent(&all, user)?;
            let property = (simple(&owner.name), user.name.as_str());
            if matches!(
                property,
                ("Checker", "basedir" | "cacheFile") | ("TreeWalker", "cacheFile")
            ) {
                return Some((blanked(text, user.start, user.end)?, None));
            }
            let is_group = owner.parent.is_none() || simple(&owner.name) == "TreeWalker";
            let item = if is_group { user } else { owner };
            leave_out(text, item, &format!("`{placeholder}` is not set"))
        }
        Fault::MissingFile(name) => {
            let user = faulty.or_else(|| all.iter().find(|item| item.names(name)))?;
            let beside = folder.join(name);
            if Path::new(name).is_relative() && rasp_write::is_file(&beside) {
                let tag = text.get(user.start..user.end)?;
                let path = beside.to_string_lossy();
                let tag = tag.replacen(name, &quick_xml::escape::escape(path.as_ref()), 1);
                let (head, tail) = (text.get(..user.start)?, text.get(user.end..)?);
                return Some((format!("{head}{tag}{tail}"), None));
            }
            leave_out(
                text,
                parent(&all, user)?,
                &format!("`{name}` was not found"),
            )
        }
        Fault::Other { module, reason } => {
            let failing = named(module)?;
            if failing.parent.is_none() || simple(&failing.name) == "TreeWalker" {
                return None;
            }
            leave_out(text, failing, reason)
        }
    }
}

pub(crate) struct Places<'v> {
    pub(crate) folder: &'v Path,
    pub(crate) value: &'v dyn Fn(&str) -> Option<String>,
    pub(crate) has_file: &'v dyn Fn(&str) -> bool,
}

pub(crate) fn without_java(text: &str, places: &Places<'_>) -> Option<(String, Vec<LeftOut>)> {
    let mut text = without_mark(text).to_owned();
    let mut left_out = Vec::new();
    let mut steps = 0;
    while steps < MAX_STEPS_WITHOUT_JAVA {
        let all = elements(&text)?;
        let faults = found(&all, places);
        let Some((place, fault)) = faults.first() else {
            return Some((text, left_out));
        };
        let mut unknown = Vec::new();
        for (place, fault) in &faults {
            let (Some(item), Fault::UnknownModule(name)) = (all.get(*place), fault) else {
                break;
            };
            if unknown
                .last()
                .is_none_or(|(last, _): &(&Element, _)| last.end <= item.start)
            {
                unknown.push((item, name));
            }
        }
        steps += unknown.len().max(1);
        if unknown.is_empty() {
            let (next, note) = step(&text, fault, Some(*place), places.folder)?;
            text = next;
            left_out.extend(note);
            continue;
        }
        for (item, name) in &unknown {
            left_out.push(note_on(&text, item, &self::unknown(name))?);
        }
        for (item, _) in unknown.iter().rev() {
            text = blanked(&text, item.start, item.end)?;
        }
    }
    None
}

fn found(all: &[Element], places: &Places<'_>) -> Vec<(usize, Fault)> {
    let mut is_ignored = vec![false; all.len()];
    for item in all.iter().filter(|item| item.name == "severity") {
        if item.value.eq_ignore_ascii_case("ignore")
            && let Some(owner) = item.parent.and_then(|owner| is_ignored.get_mut(owner))
        {
            *owner = true;
        }
    }
    for (at, item) in all.iter().enumerate() {
        let is_within = item.parent.and_then(|owner| is_ignored.get(owner)) == Some(&true);
        if let Some(own) = is_ignored.get_mut(at) {
            *own |= is_within;
        }
    }
    let faults = || {
        let checked = all.iter().zip(&is_ignored).enumerate();
        let checked = checked.filter(|(_, (_, is_ignored))| !**is_ignored);
        checked.filter_map(|(at, (item, _))| Some((at, fault_of(all, item, places)?)))
    };
    let is_move = |(_, fault): &(usize, Fault)| matches!(fault, Fault::WrongParent { .. });
    let mut unset = all
        .iter()
        .enumerate()
        .filter_map(|(at, item)| Some((at, unset(item, places)?)));
    if let Some(fault) = unset.next() {
        return vec![fault];
    }
    let mut others = faults().filter(|fault| !is_move(fault));
    let Some(first) = others.next() else {
        return faults().take(1).collect();
    };
    let is_unknown = |(_, fault): &(usize, Fault)| matches!(fault, Fault::UnknownModule(_));
    let more = is_unknown(&first).then(|| others.take_while(is_unknown));
    std::iter::once(first)
        .chain(more.into_iter().flatten())
        .collect()
}

fn unknown(name: &str) -> String {
    format!("Checkstyle 14.5.0 has no module `{name}`")
}

fn unset(item: &Element, places: &Places<'_>) -> Option<Fault> {
    if !item.property || item.default.is_some() {
        return None;
    }
    let missing = RefCell::new(None);
    let value = |name: &str| {
        let value = (places.value)(name);
        if value.is_none() {
            *missing.borrow_mut() = Some(name.to_owned());
        }
        value
    };
    let is_unset = project::expanded(&item.value, &value)?.is_none();
    missing.into_inner().filter(|_| is_unset).map(Fault::Unset)
}

const FILES: [(&str, &str); 5] = [
    ("SuppressionFilter", "file"),
    ("SuppressionXpathFilter", "file"),
    ("ImportControl", "file"),
    ("Header", "headerFile"),
    ("RegexpHeader", "headerFile"),
];

fn fault_of(all: &[Element], item: &Element, places: &Places<'_>) -> Option<Fault> {
    if item.module {
        let Some(known) = Known::find(&item.name) else {
            return Some(Fault::UnknownModule(item.name.clone()));
        };
        let owner = simple(&parent(all, item)?.name);
        let wants = if known.is_tree {
            "TreeWalker"
        } else {
            "Checker"
        };
        return (owner != wants).then(|| Fault::WrongParent {
            module: item.name.clone(),
            parent: owner.to_owned(),
        });
    }
    let owner = parent(all, item).filter(|_| !item.name.is_empty() && item.property)?;
    let known = Known::find(&owner.name)?;
    if !known.has_property(&item.name) {
        return Some(Fault::UnknownProperty {
            owner: owner.name.clone(),
            name: item.name.clone(),
        });
    }
    if item.name == "tokens" {
        let tokens = item.value.split(',').map(str::trim);
        let mut tokens = tokens.filter(|token| !token.is_empty());
        let token = tokens.find(|token| !known.has_token(token))?;
        return Some(Fault::UnknownToken {
            owner: owner.name.clone(),
            token: token.to_owned(),
        });
    }
    if !FILES.contains(&(simple(&owner.name), &item.name)) {
        return None;
    }
    let is_optional = all.iter().any(|other| {
        other.parent == item.parent && other.name == "optional" && is_on(&other.value)
    });
    let file = project::expanded(&item.value, places.value)?
        .unwrap_or_else(|| item.default.clone().unwrap_or_default());
    (!is_optional && !(places.has_file)(&file)).then_some(Fault::MissingFile(file))
}

fn is_on(value: &str) -> bool {
    ["true", "yes", "y", "on", "1"]
        .iter()
        .any(|on| value.eq_ignore_ascii_case(on))
}

fn parent<'a>(all: &'a [Element], item: &Element) -> Option<&'a Element> {
    all.get(item.parent?)
}

fn blanked(text: &str, start: usize, end: usize) -> Option<String> {
    let lines = text.get(start..end)?.matches('\n').count();
    Some(format!(
        "{}{}{}",
        text.get(..start)?,
        "\n".repeat(lines),
        text.get(end..)?
    ))
}

fn note_on(text: &str, item: &Element, reason: &str) -> Option<LeftOut> {
    let what = if item.module {
        format!("the rule `{}`", simple(&item.name))
    } else {
        format!("the property `{}`", item.name)
    };
    Some(LeftOut {
        line: line_of(text, item.start)?,
        message: format!("rasp left out {what}: {reason}"),
    })
}

fn leave_out(text: &str, item: &Element, reason: &str) -> Option<(String, Option<LeftOut>)> {
    let note = note_on(text, item, reason)?;
    Some((blanked(text, item.start, item.end)?, Some(note)))
}

fn without_token(
    text: &str,
    owner: &Element,
    tokens: &Element,
    token: &str,
) -> Option<(String, Option<LeftOut>)> {
    let owner_name = simple(&owner.name);
    let kept: Vec<&str> = tokens
        .value
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty() && *name != token)
        .collect();
    if kept.is_empty() {
        let reason = format!("it only names `{token}`, which Checkstyle 14.5.0 does not accept");
        return leave_out(text, owner, &reason);
    }
    let blank = blanked(text, tokens.start, tokens.end)?;
    let tag = format!(
        "<property name=\"{}\" value=\"{}\"/>",
        tokens.name,
        quick_xml::escape::escape(kept.join(","))
    );
    let (head, tail) = blank.split_at_checked(tokens.start)?;
    let note = LeftOut {
        line: line_of(text, tokens.start)?,
        message: format!(
            "rasp left out the token `{token}`: `{owner_name}` does not accept it in Checkstyle 14.5.0"
        ),
    };
    Some((format!("{head}{tag}{tail}"), Some(note)))
}

fn line_of(text: &str, at: usize) -> Option<usize> {
    Some(text.get(..at)?.matches('\n').count() + 1)
}

fn moved(text: &str, module: &Element, right: &Element) -> Option<String> {
    let own = text.get(module.start..module.end)?.replace('\n', " ");
    if right.close >= module.end {
        let (head, tail) = (text.get(..right.close)?, text.get(right.close..)?);
        return blanked(&format!("{head}{own}{tail}"), module.start, module.end);
    }
    let rest = blanked(text, module.start, module.end)?;
    let (head, tail) = (rest.get(..right.close)?, rest.get(right.close..)?);
    Some(format!("{head}{own}{tail}"))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{Places, without_java};

    #[test]
    fn the_basedir_of_a_config_is_read_with_its_properties() {
        let config = |property: &str| format!("<module name=\"Checker\">{property}</module>");
        let folder = Path::new("/p/config");
        let set = ["-Dtop=/top".to_owned()];
        for (property, want) in [
            ("", None),
            ("<property name=\"basedir\" value=\"/a\"/>", Some("/a")),
            (
                "<property name=\"basedir\" value=\"${config_loc}/../src\"/>",
                Some("/p/config/../src"),
            ),
            (
                "<property name=\"basedir\" value=\"${top}/x\" default=\"/d\"/>",
                Some("/top/x"),
            ),
            (
                "<property name=\"basedir\" value=\"${unset}\" default=\"/d\"/>",
                Some("/d"),
            ),
            ("<property name=\"basedir\" value=\"${unset}\"/>", None),
            (
                "<module name=\"Other\"><property name=\"basedir\" value=\"/a\"/></module>",
                None,
            ),
        ] {
            assert_eq!(
                super::basedir(&config(property), folder, &set),
                want.map(PathBuf::from),
                "{property}"
            );
        }
    }

    const GONE: &str = r#"<module name="NoSuchRule"/>"#;

    fn repaired(rules: &str) -> (String, Vec<String>) {
        let text = format!("<module name=\"Checker\">{rules}</module>");
        let places = Places {
            folder: Path::new("rules"),
            value: &|name| (name == "config_loc").then(|| "rules".to_owned()),
            has_file: &|name| name == "rules/one/suppressions.xml",
        };
        let (text, notes) = without_java(&text, &places).expect("the rules can be repaired");
        (text, notes.into_iter().map(|note| note.message).collect())
    }

    #[test]
    fn a_rule_without_a_fault_stays() {
        for rule in [
            r#"<module name="RegexpSingleline"><message key="a" value="Bad ${0}"/></module>"#,
            r#"<module name="RegexpSingleline"><property name="id" value="${member.id}" default=""/></module>"#,
            r#"<module name="RegexpSingleline"><property name="format" value="$${0}"/></module>"#,
        ] {
            let (text, notes) = repaired(&format!("{rule}{GONE}"));
            assert!(text.contains(rule), "{text}");
            assert_eq!(notes.len(), 1, "{notes:?}");
        }
    }

    #[test]
    fn only_the_filter_without_a_file_is_left_out() {
        let filter = |file: &str| {
            format!(
                r#"<module name="SuppressionFilter"><property name="file" value="${{config_loc}}/{file}"/></module>"#
            )
        };
        let good = filter("one/suppressions.xml");
        let bad = filter("two/one/suppressions.xml");
        let (text, notes) = repaired(&format!("{good}{bad}"));
        assert!(text.contains(&good), "{text}");
        assert!(!text.contains(&bad), "{text}");
        assert_eq!(notes.len(), 1, "{notes:?}");
    }

    #[test]
    fn a_long_list_of_outdated_rules_is_left_out() {
        let (text, notes) = repaired(&GONE.repeat(300));
        assert_eq!(text, "<module name=\"Checker\"></module>");
        assert_eq!(notes.len(), 300);
    }

    #[test]
    fn unknown_rules_are_left_out_in_the_order_of_the_file() {
        let place = |line: &str| format!("\n{line}");
        let nested = r#"<module name="GoneB"><module name="GoneC"/></module>"#;
        let property =
            r#"<module name="NewlineAtEndOfFile"><property name="no" value="1"/></module>"#;
        let kept = r#"<module name="NewlineAtEndOfFile"></module>"#;
        let last = r#"<module name="GoneD"/>"#;
        let rules = [GONE, nested, property, last].map(place).concat();
        let text = format!("<module name=\"Checker\">{rules}</module>");
        let places = Places {
            folder: Path::new("rules"),
            value: &|_| None,
            has_file: &|_| true,
        };
        let (text, notes) = without_java(&text, &places).expect("the rules can be repaired");
        assert_eq!(
            text,
            format!("<module name=\"Checker\">\n\n\n{kept}\n</module>")
        );
        let notes: Vec<_> = notes
            .iter()
            .map(|note| {
                (
                    note.line,
                    note.message.split('`').nth(1).unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(
            notes,
            [(2, "NoSuchRule"), (3, "GoneB"), (4, "no"), (5, "GoneD")]
        );
    }

    #[test]
    fn many_outdated_rules_among_many_good_ones_are_left_out() {
        let nested = format!(
            "{}{}",
            "<module name=\"Gone\">".repeat(300),
            "</module>".repeat(300)
        );
        let good = "<module name=\"NewlineAtEndOfFile\"/>".repeat(1000);
        for rules in [nested, format!("{good}{}", GONE.repeat(300))] {
            let started = std::time::Instant::now();
            let (text, _) = repaired(&rules);
            assert!(!text.contains("Gone") && !text.contains(GONE), "{text}");
            assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
        }
    }

    #[test]
    fn an_entity_in_a_value_is_read_and_one_between_rules_is_not_repaired() {
        let rule = r#"<module name="WhitespaceAfter"><property name="tokens" value="COMMA,&#10;SEMI,NOPE"/></module>"#;
        let (text, notes) = repaired(&format!("<module name=\"TreeWalker\">{rule}</module>"));
        assert!(text.contains("value=\"COMMA,SEMI\""), "{text}");
        assert_eq!(notes.len(), 1, "{notes:?}");
        let places = Places {
            folder: Path::new("rules"),
            value: &|_| None,
            has_file: &|_| true,
        };
        let text = format!("<module name=\"Checker\">&more;{GONE}</module>");
        assert!(without_java(&text, &places).is_none());
    }

    #[test]
    fn a_latin_file_keeps_its_bytes() {
        let bytes = b"<!-- \xe9 --><module name=\"Checker\"/>";
        let text = super::decoded(bytes);
        assert_eq!(text, "<!-- \u{e9} --><module name=\"Checker\"/>");
        assert_eq!(super::encoded(&text, true), bytes);
    }

    #[test]
    fn a_byte_order_mark_does_not_shift_the_repair() {
        let text = format!(
            "\u{feff}<module name=\"Checker\">{GONE}<module name=\"TreeWalker\"/></module>"
        );
        let places = Places {
            folder: Path::new("rules"),
            value: &|_| None,
            has_file: &|_| true,
        };
        let (text, _) = without_java(&text, &places).expect("the rules can be repaired");
        let expected = "<module name=\"Checker\"><module name=\"TreeWalker\"/></module>";
        assert_eq!(text, expected);
    }

    #[test]
    fn a_property_of_a_group_that_nothing_sets_is_named() {
        let (_, notes) = repaired(r#"<property name="severity" value="${sev}"/>"#);
        let expected = "rasp left out the property `severity`: `${sev}` is not set";
        assert_eq!(notes, [expected]);
        let old =
            r#"<module name="TreeWalker"><property name="cacheFile" value="${cache}"/></module>"#;
        let (_, notes) = repaired(old);
        assert!(notes.is_empty(), "{notes:?}");
        for name in ["basedir", "cacheFile"] {
            let property = format!(r#"<property name="{name}" value="${{root}}"/>"#);
            let (_, notes) = repaired(&property);
            assert!(notes.is_empty(), "{notes:?}");
            let rule = format!(
                r#"<module name="TreeWalker"><module name="TypeName">{property}</module></module>"#
            );
            let (_, notes) = repaired(&rule);
            assert_eq!(notes.len(), 1, "{notes:?}");
        }
    }
}
