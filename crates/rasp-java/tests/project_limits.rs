use rasp_java::lint::checkstyle::project::{Config, Module};
use rasp_java::lint::pmd;

fn module(rules: &str, before: &str) -> Option<Module> {
    Module::parse(&format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\"{before}>\n<module name=\"Checker\">{rules}</module>"
    ))
}

fn todo(format: &str) -> String {
    format!(
        "<module name=\"TreeWalker\"><module name=\"TodoComment\"><property name=\"format\" value=\"{format}\"/></module></module>"
    )
}

#[test]
fn a_pattern_that_nests_without_an_end_is_refused() {
    for (open, close) in [("(", ")"), ("[a", "]"), ("(?:", ")")] {
        let nested = |depth: usize| format!("{}a{}", open.repeat(depth), close.repeat(depth));
        let build = |depth| Config::new(&module(&todo(&nested(depth)), "").expect("the rules"));
        assert!(build(20).is_ok(), "{open}");
        assert!(build(20_000).is_err(), "{open}");
    }
}

#[test]
fn a_repetition_with_reversed_bounds_is_refused() {
    for (format, is_fine) in [("a{1,2}", true), ("a{2,2}", true), ("a{2,1}", false)] {
        let config = Config::new(&module(&todo(format), "").expect("the rules"));
        assert_eq!(config.is_ok(), is_fine, "{format}");
    }
}

#[test]
fn an_indentation_without_width_is_refused() {
    for (width, is_fine) in [("0", false), ("1", true), ("4", true)] {
        let rules = format!(
            "<module name=\"TreeWalker\"><module name=\"Indentation\"><property name=\"basicOffset\" value=\"{width}\"/></module></module>"
        );
        let config = Config::new(&module(&rules, "").expect("the rules"));
        assert_eq!(config.is_ok(), is_fine, "{width}");
    }
}

#[test]
fn a_pattern_that_takes_too_long_is_an_error_and_no_silence() {
    let config = Config::new(&module(&todo("(a|aa)+b(?!x)|TODO"), "").expect("the rules"));
    let config = config.expect("every rule is supported");
    let source = format!("class A {{\n  // {} TODO\n}}\n", "a".repeat(60));
    let error = config.check("A.java", &source).expect_err("no answer");
    assert!(error.message.contains("too long"), "{}", error.message);
    let found = config.check("A.java", "class A {\n  // TODO\n}\n");
    assert_eq!(found.expect("an answer").len(), 1);
}

#[test]
fn a_pattern_of_pmd_that_takes_too_long_is_an_error_and_hides_nothing_later() {
    let rules = "<ruleset name=\"own\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\"><description>own</description><rule ref=\"category/java/documentation.xml/CommentContent\"><properties><property name=\"forbiddenRegex\" value=\".*secret(?!s).*key\"/></properties></rule></ruleset>";
    let rules = pmd::project::Ruleset::parse(rules).expect("the rules parse");
    let config = pmd::project::Config::new(&rules).expect("every rule is supported");
    let long = format!("// {}\nclass A {{}}\n", "secret ".repeat(3000));
    let error = config.check("A.java", &long).expect_err("no answer");
    assert!(error.message.contains("too long"), "{}", error.message);
    let found = config.check("B.java", "// the secret key\nclass B {}\n");
    assert_eq!(found.expect("an answer").len(), 1);
}

#[test]
fn a_value_of_pmd_in_another_case_is_refused() {
    for (value, is_known) in [("firstOnly", true), ("ALLOW", false), ("firstonly", false)] {
        let rules = format!(
            "<ruleset name=\"own\" xmlns=\"http://pmd.sourceforge.net/ruleset/2.0.0\"><description>own</description><rule ref=\"category/java/bestpractices.xml/AvoidReassigningLoopVariables\"><properties><property name=\"foreachReassign\" value=\"{value}\"/></properties></rule></ruleset>"
        );
        let rules = pmd::project::Ruleset::parse(&rules).expect("the rules parse");
        assert_eq!(
            pmd::project::Config::new(&rules).is_ok(),
            is_known,
            "{value}"
        );
    }
}

#[test]
fn an_entity_between_the_rules_is_not_dropped() {
    let entity = " [<!ENTITY more SYSTEM \"more.xml\">]";
    assert!(module("<module name=\"TreeWalker\">&more;</module>", entity).is_none());
}

#[test]
fn a_comment_that_turns_rules_off_counts_for_its_own_tree() {
    let rules = "<module name=\"TreeWalker\"><module name=\"SuppressionCommentFilter\"/><module name=\"ParenPad\"/></module><module name=\"TreeWalker\"><module name=\"NoWhitespaceBefore\"/></module>";
    let config = Config::new(&module(rules, "").expect("the rules"));
    assert_eq!(config.err(), Some(vec!["TreeWalker".to_owned()]));
}

#[test]
fn a_message_loses_the_quotes_that_java_takes_away() {
    let rules = "<module name=\"TreeWalker\"><module name=\"TodoComment\"><message key=\"todo.match\" value=\"It''s 'open'\"/></module></module>";
    let config = Config::new(&module(rules, "").expect("the rules"));
    let found = config.expect("every rule is supported");
    let found = found.check("A.java", "class A {\n  // TODO: a\n}\n");
    let found = found.expect("the case parses");
    let messages: Vec<&str> = found.iter().map(|found| found.message.as_str()).collect();
    assert_eq!(messages, ["It's open"]);
}

#[test]
fn loops_without_an_end_in_each_other_are_checked_at_once() {
    let rules = "<module name=\"TreeWalker\"><module name=\"FallThrough\"/></module>";
    let config = Config::new(&module(rules, "").expect("the rules")).expect("a known rule");
    for (inner, count) in [("return 1;", 0), ("a++;", 0), ("break;", 0)] {
        let source = format!(
            "class A {{ int f(int a) {{ switch (a) {{ case 1: {} {inner} {} default: return 1; }} }} }}",
            "while (true) {".repeat(100),
            "}".repeat(100)
        );
        let found = config.check("A.java", &source).expect("Java");
        assert_eq!(found.len(), count, "{inner}");
    }
}
