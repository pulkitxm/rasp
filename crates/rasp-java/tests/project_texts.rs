use std::io::{Error, ErrorKind};

use rasp_java::lint::checkstyle::project::{Config, Module};
use rasp_java::lint::pmd;

fn module(rules: &str) -> Module {
    let text = format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\">\n<module name=\"Checker\">{rules}</module>"
    );
    Module::parse(&text).expect("the rules")
}

fn ruleset(rules: &str) -> Option<pmd::project::Ruleset> {
    pmd::project::Ruleset::parse(&format!(
        "<ruleset name=\"own\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\"><description>own</description>{rules}</ruleset>"
    ))
}

#[test]
fn a_text_for_one_fault_of_a_module_is_not_shown_for_another() {
    let texts = |name: &str, key: &str, source: &str| {
        let rules = module(&format!(
            "<module name=\"TreeWalker\"><module name=\"{name}\"><message key=\"{key}\" value=\"Own text\"/></module></module>"
        ));
        let config = Config::new(&rules).expect("every rule is supported");
        let found = config.check("A.java", source).expect("Java");
        assert!(!found.is_empty(), "{name}");
        found.into_iter().map(|one| one.message)
    };
    let source = "class A {\n  int f(int a){ return a>3?1:2; }\n}\n";
    let mut around = texts("WhitespaceAround", "ws.notFollowed", source);
    assert!(around.all(|text| text != "Own text"));
    let mut todo = texts("TodoComment", "todo.match", "class A {\n  // TODO:\n}\n");
    assert!(todo.all(|text| text == "Own text"));
}

#[test]
fn an_optional_suppression_file_is_ignored_only_when_it_is_missing() {
    let rules = |optional: bool| {
        module(&format!(
            "<module name=\"SuppressionFilter\"><property name=\"file\" value=\"hide.xml\"/><property name=\"optional\" value=\"{optional}\"/></module>"
        ))
    };
    for (kind, optional, is_fine) in [
        (ErrorKind::NotFound, true, true),
        (ErrorKind::NotFound, false, false),
        (ErrorKind::InvalidData, true, false),
        (ErrorKind::PermissionDenied, true, false),
    ] {
        let files = |_: &str| Err(Error::from(kind));
        let config = Config::with_files(&rules(optional), &files);
        assert_eq!(config.is_ok(), is_fine, "{kind} {optional}");
    }
}

#[test]
fn a_number_that_java_cannot_hold_is_refused() {
    let property = |value: &str| format!("<property name=\"max\" value=\"{value}\"/>");
    for (value, is_fine) in [("2147483647", true), ("2147483648", false)] {
        let rules = module(&format!(
            "<module name=\"FileLength\">{}</module>",
            property(value)
        ));
        assert_eq!(Config::new(&rules).is_ok(), is_fine, "{value}");
        let rules = ruleset(&format!(
            "<rule ref=\"category/java/design.xml/NPathComplexity\"><properties><property name=\"reportLevel\" value=\"{value}\"/></properties></rule>"
        ));
        let config = pmd::project::Config::new(&rules.expect("the rules"));
        assert_eq!(config.is_ok(), is_fine, "{value}");
    }
}

#[test]
fn a_message_on_a_whole_category_of_pmd_says_nothing() {
    let texts = |path: &str| -> Vec<String> {
        let rules = ruleset(&format!("<rule ref=\"{path}\" message=\"hello\"/>"));
        let config = pmd::project::Config::new(&rules.expect("the rules")).expect("its rules");
        let found = config.check("A.java", "package a;\nimport java.util.*;\nclass A {}\n");
        let found = found.expect("Java").into_iter();
        found.map(|one| one.message.to_string()).collect()
    };
    let category = texts("category/java/codestyle.xml");
    assert!(!category.is_empty());
    assert!(category.iter().all(|text| text != "hello"), "{category:?}");
    let rule = texts("category/java/codestyle.xml/UnnecessaryImport");
    assert_eq!(rule, ["hello"]);
}

#[test]
fn the_first_of_two_values_of_a_pmd_property_counts() {
    let rules = ruleset(
        "<rule ref=\"category/java/errorprone.xml/AvoidDuplicateLiterals\"><properties><property name=\"maxDuplicateLiterals\" value=\"2\"/><property name=\"maxDuplicateLiterals\" value=\"9\"/></properties></rule>",
    );
    let config = pmd::project::Config::new(&rules.expect("the rules")).expect("its rules");
    let found = config.check(
        "A.java",
        "class A {\n  String[] a = {\"some\", \"some\", \"some\"};\n}\n",
    );
    assert_eq!(found.expect("Java").len(), 1);
}

#[test]
fn a_priority_of_pmd_with_blanks_is_refused() {
    let rule = |priority: &str| {
        ruleset(&format!(
            "<rule ref=\"category/java/errorprone.xml/EmptyCatchBlock\"><priority>{priority}</priority></rule>"
        ))
    };
    assert!(rule("2").is_some());
    assert!(rule(" 2 ").is_none());
}
