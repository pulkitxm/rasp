#![expect(clippy::expect_used, reason = "a test stops at the first problem")]

use std::path::Path;
use std::sync::Arc;

use rasp_swift::format::config::Configuration as FormatConfiguration;
use rasp_swift::format::format;
use rasp_swift::lint::config::Configuration;
use rasp_swift::lint::written::Formatter;
use rasp_swift::lint::{check, correct, fix, lint};

const SAMPLES: [(&str, &str); 10] = [
    (
        "trailing_comma",
        "let names = [\n    \"red\",\n    \"green\"\n]\nlet sizes = [\n    \"small\": [1, 2],\n    \"large\": [\n        3, 4\n    ]\n]\n",
    ),
    (
        "opening_brace",
        "func paint(_ wall: String, with color: String, and another: String, until finished: Bool) -> String {\n    wall\n}\n",
    ),
    (
        "opening_brace",
        "func paint(wall: String?, color: String?) {\n    if let wallToPaintFirst = wall, let colorToPaintWith = color, wallToPaintFirst != colorToPaintWith {\n        print(wallToPaintFirst)\n    }\n    while let wallToPaintFirst = wall, let colorToPaintWith = color, wallToPaintFirst != colorToPaintWith {\n        print(wallToPaintFirst)\n    }\n}\n",
    ),
    (
        "opening_brace",
        "struct Painting<Canvas, Color>: Equatable, Hashable, Sendable where Canvas: Hashable & Sendable & Collection, Color: Hashable & Sendable & Comparable, Canvas.Element == Color {\n    var title: String\n}\n",
    ),
    (
        "opening_brace",
        "struct Wall {\n    private(set) static var handlerOfEveryProgressOfThePainting: (handler: (Double) -> Void, nameOfPainting: String)? {\n        nil\n    }\n}\n",
    ),
    (
        "closure_parameter_position",
        "func paint(walls: [String]) {\n    let paintedWallsOfTheWholeHouse = walls.enumerated().reduce(into: [String]()) { paintedWalls, nextWall in\n        paintedWalls.append(nextWall.element)\n    }\n    print(paintedWallsOfTheWholeHouse)\n}\n",
    ),
    (
        "function_name_whitespace",
        "class PaintTests {\n    func testThatPaintingEveryWallOfTheWholeHouseNeverNeedsMoreColorThanWasBoughtBeforeTheWorkStarted() {\n        print(1)\n    }\n}\n",
    ),
    (
        "colon",
        "func paint() -> (wall: Int, color: Int) {\n    let (wall: first, color: second) = (wall: 1, color: 2)\n    return (wall: first, color: second)\n}\n",
    ),
    (
        "colon",
        "func paint(wall: [String: Int]?) {\n    if case let colors: [String: Int]? = wall {\n        print(colors ?? [:])\n    }\n}\n",
    ),
    (
        "vertical_parameter_alignment",
        "func paint(withWallsOfTheWholeHouse wallsThatNeedColor: PaintingCollectionModule.CollectionOfWallsThatNeedColor, color: String) {\n    print(color)\n}\n",
    ),
];

fn formatted(source: &str) -> String {
    format(source, &FormatConfiguration::default()).expect("the sample is valid")
}

fn findings(source: &str, config: &str) -> Vec<String> {
    let config = Configuration::from_yaml(config).expect("the configuration is valid");
    let found = lint(Path::new("Sample.swift"), source, &config).expect("the sample is valid");
    found
        .into_iter()
        .map(|found| format!("{}: {}", found.location.line, found.rule))
        .collect()
}

#[test]
fn lint_accepts_what_the_formatter_writes() {
    for (_, source) in SAMPLES {
        let source = formatted(source);
        assert!(findings(&source, "{}").is_empty(), "{source}");
        let fixed = fix(
            Path::new("Sample.swift"),
            &source,
            &Configuration::default(),
        );
        assert_eq!(fixed, Ok(source));
    }
}

fn with_settings<T>(settings: &str, run: impl FnOnce(&Formatter<'_>) -> T) -> T {
    let settings = FormatConfiguration::from_json(settings).expect("the settings are valid");
    let settings = Arc::new(settings);
    let layout = || Arc::clone(&settings);
    run(&Formatter::new(&layout))
}

fn found_with(source: &str, settings: &str) -> Vec<String> {
    with_settings(settings, |formatter| {
        let config = Configuration::default();
        let found = check(Path::new("Sample.swift"), source, &config, formatter);
        let found = found.expect("the sample is valid").violations;
        let rules = found.into_iter().map(|found| found.rule.into_owned());
        rules.collect()
    })
}

fn changed_back(source: &str, settings: &str) -> (String, Vec<&'static str>, Vec<String>) {
    with_settings(settings, |formatter| {
        let source = format(source, formatter.settings()).expect("the sample is valid");
        let config = Configuration::default();
        let fixed = correct(Path::new("Sample.swift"), &source, &config, formatter);
        let fixed = fixed.expect("the sample is valid").rules;
        let found = found_with(&source, settings);
        (source, fixed, found)
    })
}

#[test]
fn a_fix_leaves_what_the_formatter_writes_at_every_width() {
    for (_, source) in SAMPLES {
        for width in [30, 40, 50, 60, 70, 79, 90, 100, 140] {
            for indentation in ["spaces: 2", "spaces: 4", "tabs: 1", "tabs: 2"] {
                for tab in [2, 8] {
                    let settings = format!(
                        "{{lineLength: {width}, tabWidth: {tab}, indentation: {{{indentation}}}}}"
                    );
                    let (source, fixed, found) = changed_back(source, &settings);
                    assert!(fixed.is_empty(), "{settings}: {fixed:?}\n{source}");
                    assert!(
                        found.iter().all(|rule| rule != "opening_brace"),
                        "{settings}: {found:?}\n{source}"
                    );
                }
            }
        }
    }
}

#[test]
fn lint_accepts_a_brace_below_a_line_that_tabs_fill() {
    let settings = r#"{"indentation": {"tabs": 1}}"#;
    let config = FormatConfiguration::from_json(settings).expect("the configuration is valid");
    let name = "Wall".repeat(11);
    let source = format!(
        "enum House {{\nenum Room {{\nenum Wall {{\nenum Stone {{\nfunc paint(one: Int) -> {name}\n{{\nwall\n}}\n}}\n}}\n}}\n}}\n"
    );
    let source = format(&source, &config).expect("the sample is valid");
    assert!(
        source.contains(&format!("{name}\n\t\t\t\t{{\n")),
        "{source}"
    );
    let (again, fixed, found) = changed_back(&source, settings);
    assert_eq!(again, source);
    assert!(fixed.is_empty(), "{fixed:?}");
    assert!(found.iter().all(|rule| rule != "opening_brace"));
}

#[test]
fn a_break_that_the_formatter_takes_back_is_still_found() {
    let settings = r#"{"respectsExistingLineBreaks": false}"#;
    for source in [
        "let walls = [1].map {\n  wall in wall\n}\n",
        "let walls = [1].map {\n  [house] wall in wall\n}\n",
    ] {
        assert_eq!(findings(source, "{}"), Vec::<String>::new());
        let found = found_with(source, settings);
        assert!(!found.is_empty(), "{source}");
        let is_position = |rule: &String| rule == "closure_parameter_position";
        assert!(found.iter().all(is_position), "{found:?}");
    }
}

#[test]
fn a_type_below_escaping_stays_there() {
    let source = "func paint(wall: @escaping (Int) -> Int) {\n  wall(1)\n}\n";
    let (text, fixed, found) = changed_back(source, "{lineLength: 14}");
    assert!(text.contains("@escaping\n"), "{text}");
    assert!(fixed.is_empty(), "{fixed:?}\n{text}");
    assert!(found.is_empty(), "{found:?}\n{text}");
    let source = "func paint(wall: @escaping\n  (Int) -> Int) {\n  wall(1)\n}\n";
    assert_eq!(found_with(source, "{}"), ["attribute_name_spacing"]);
    assert_eq!(found_with(&text, "{}"), ["attribute_name_spacing"]);
}

#[test]
fn lint_accepts_what_a_setting_of_the_formatter_asks_for() {
    for (rule, setting, source) in [
        (
            "statement_position",
            "lineBreakBeforeControlFlowKeywords: true",
            "if wall {\n  paint()\n} else if color {\n  paint()\n} else {\n  paint()\n}\ndo {\n  try paint()\n} catch {\n  paint()\n}\n",
        ),
        (
            "switch_case_alignment",
            "indentSwitchCaseLabels: true",
            "switch wall {\ncase 1: paint()\ndefault: paint()\n}\n",
        ),
        (
            "trailing_whitespace",
            "indentBlankLines: true",
            "func paint() {\n  wall()\n\n  wall()\n}\n",
        ),
        (
            "vertical_whitespace",
            "maximumBlankLines: 3",
            "let wall = 1\n\n\n\nlet color = 2\n",
        ),
    ] {
        let (text, fixed, found) = changed_back(source, &format!("{{{setting}}}"));
        assert!(fixed.is_empty(), "{fixed:?}\n{text}");
        assert!(found.is_empty(), "{found:?}\n{text}");
        let found = found_with(&text, "{}");
        assert!(!found.is_empty(), "{text}");
        assert!(found.iter().all(|found| found == rule), "{found:?}");
    }
    let many = "let wall = 1\n\n\n\n\nlet color = 2\n";
    let found = found_with(many, "{maximumBlankLines: 3}");
    assert_eq!(found, ["vertical_whitespace"]);
}

#[test]
fn a_rule_that_the_configuration_names_still_applies() {
    for (rule, source) in SAMPLES {
        let source = formatted(source);
        for config in [
            format!("only_rules: [{rule}]"),
            format!("opt_in_rules: [{rule}]"),
            format!("{rule}: {{severity: error}}"),
        ] {
            let found = findings(&source, &config);
            assert!(!found.is_empty(), "{config}\n{source}");
            assert!(found.iter().all(|found| found.ends_with(rule)), "{found:?}");
        }
    }
}

#[test]
fn code_that_the_formatter_would_change_is_still_found() {
    for (rule, source) in [
        ("trailing_comma", "let sizes = [1, 2, 3, ]\n"),
        ("opening_brace", "func paint(){\n}\n"),
        ("opening_brace", "func paint()\n{\n}\n"),
        ("opening_brace", "class Wall\n{\n}\n"),
        ("opening_brace", "@MainActor\nclass Wall\n{\n}\n"),
        (
            "opening_brace",
            "if true {\n  print(1)\n} else\n{\n  print(2)\n}\n",
        ),
        (
            "closure_parameter_position",
            "let sum = [1].reduce(0) { first,\n  second in first + second }\n",
        ),
        ("function_name_whitespace", "func  paint() {}\n"),
        ("function_name_whitespace", "func\n  paint() {}\n"),
        ("opening_brace", "func paint(\n  wall: Int\n)\n{\n}\n"),
        ("colon", "let wall:Int = 1\n"),
        (
            "vertical_parameter_alignment",
            "func paint(wall: Int,\n  color: Int) {}\n",
        ),
    ] {
        let found = findings(source, "{}");
        assert_eq!(found.len(), 1, "{source}{found:?}");
        assert!(found.iter().all(|found| found.ends_with(rule)), "{found:?}");
    }
}

#[test]
fn a_command_that_switches_such_a_rule_off_stays_useful() {
    let source = "let sizes = [\n  1,\n  2,  // swiftlint:disable:this trailing_comma\n]\n";
    assert!(findings(source, "{}").is_empty());
    let source = "let sizes = [\n  1,\n  2  // swiftlint:disable:this trailing_comma\n]\n";
    assert!(findings(source, "{}").is_empty());
    let named = "opt_in_rules: [superfluous_disable_command]";
    assert_eq!(findings(source, named), ["3: superfluous_disable_command"]);
}

#[test]
fn a_command_that_is_not_needed_after_formatting_is_no_finding() {
    for (rule, source) in [
        (
            "line_length",
            "func paint(wall: Int) {\n    // swiftlint:disable:next line_length\n    repaint(\"a wall of the house\", \"and another wall of the same house\", \"and the roof of the house\", \"and every door of the house\")\n}\n",
        ),
        (
            "comma",
            "// swiftlint:disable comma\nlet sizes = [1 , 2]\n// swiftlint:enable comma\n",
        ),
        (
            "control_statement",
            "func paint(wall: Int) {\n    // swiftlint:disable:next control_statement\n    if (wall == 1) { print(wall) }\n}\n",
        ),
        (
            "function_name_whitespace",
            "struct Wall {\n    // swiftlint:disable:next function_name_whitespace\n    static func ==(one: Wall, other: Wall) -> Bool { true }\n}\n",
        ),
    ] {
        assert!(findings(source, "{}").is_empty(), "{rule}");
        let source = formatted(source);
        assert!(findings(&source, "{}").is_empty(), "{source}");
        let named = "opt_in_rules: [superfluous_disable_command]";
        let found = findings(&source, named);
        assert_eq!(found.len(), 1, "{source}{found:?}");
    }
    let source = "// swiftlint:disable:next force_cast\nlet wall = house as Wall\n";
    assert_eq!(findings(source, "{}"), ["2: superfluous_disable_command"]);
}
