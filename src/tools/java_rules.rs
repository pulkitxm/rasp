use std::collections::BTreeSet;
use std::sync::{LazyLock, Mutex, PoisonError};

use quick_xml::XmlVersion;
use quick_xml::events::Event;
use quick_xml::reader::Reader;
use rasp_java::lint::{checkstyle, pmd};

use super::java::Engine;

static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn take_notes() -> BTreeSet<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
}

pub(crate) fn note(engine: Engine, name: &str, rules: &str) {
    let (tool, missing) = match engine {
        Engine::Checkstyle => ("checkstyle", missing(rules, "module", "name", module)),
        Engine::Pmd => ("pmd", missing(rules, "rule", "ref", reference)),
    };
    let reason = if missing.is_empty() {
        "rasp does not read a rules file itself yet".to_owned()
    } else {
        let missing: Vec<String> = missing.into_iter().collect();
        format!("rasp does not have these rules yet: {}", missing.join(", "))
    };
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(format!("ran the official {tool} for {name}; {reason}"));
}

fn missing(
    rules: &str,
    element: &str,
    attribute: &str,
    unknown: fn(&str) -> Option<&str>,
) -> BTreeSet<String> {
    let mut reader = Reader::from_str(rules);
    let mut found = BTreeSet::new();
    while let Ok(event) = reader.read_event() {
        let (Event::Start(tag) | Event::Empty(tag)) = event else {
            if matches!(event, Event::Eof) {
                break;
            }
            continue;
        };
        if tag.local_name().as_ref() != element {
            continue;
        }
        let value = tag.try_get_attribute(attribute).ok().flatten();
        let value = value.and_then(|value| {
            let value = value.normalized_value(XmlVersion::Implicit1_0).ok()?;
            Some(value.into_owned())
        });
        found.extend(value.as_deref().and_then(unknown).map(str::to_owned));
    }
    found
}

fn module(name: &str) -> Option<&str> {
    let short = name.rsplit('.').next().unwrap_or(name);
    let short = short.strip_suffix("Check").unwrap_or(short);
    let is_known = checkstyle::RULES.contains(&short) || short == "TabCharacter";
    (!is_known).then_some(short)
}

fn reference(path: &str) -> Option<&str> {
    let rule = path.rsplit('/').next().unwrap_or(path);
    let is_known = pmd::RULES.contains(&rule) || path == "rulesets/java/quickstart.xml";
    (!is_known).then_some(if rule.contains('.') { path } else { rule })
}

#[cfg(test)]
mod tests {
    use super::{missing, module, reference};

    #[test]
    fn names_the_checkstyle_modules_that_are_not_built_in() {
        let rules = concat!(
            "<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD\" \"https://checkstyle.org/a.dtd\">\n",
            "<!-- <module name=\"MagicNumber\"/> -->\n",
            "<module name=\"Checker\"><module name=\"TreeWalker\">",
            "<module name=\"NeedBraces\"/><module name='FinalClassCheck'></module>",
            "<module name=\"com.example.OwnCheck\"/></module></module>",
        );
        let found: Vec<String> = missing(rules, "module", "name", module)
            .into_iter()
            .collect();
        assert_eq!(found, ["FinalClass", "Own"]);
    }

    #[test]
    fn names_the_pmd_rules_that_are_not_built_in() {
        let rules = concat!(
            "<ruleset><rule ref=\"rulesets/java/quickstart.xml\"/>",
            "<rule ref=\"category/java/bestpractices.xml/UnusedPrivateField\"/>",
            "<rule ref=\"category/java/codestyle.xml/ShortVariable\"/>",
            "<rule ref=\"category/java/design.xml\"><exclude name=\"GodClass\"/></rule></ruleset>",
        );
        let found: Vec<String> = missing(rules, "rule", "ref", reference)
            .into_iter()
            .collect();
        assert_eq!(found, ["ShortVariable", "category/java/design.xml"]);
    }
}
