#![expect(clippy::expect_used, reason = "a test stops at the first problem")]

use std::path::Path;

use rasp_swift::format::config::Configuration as FormatConfiguration;
use rasp_swift::format::format;
use rasp_swift::lint::config::Configuration;
use rasp_swift::lint::{fix, lint};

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

#[test]
fn lint_accepts_a_brace_below_a_line_that_tabs_fill() {
    let config = FormatConfiguration::from_json(r#"{"indentation": {"tabs": 1}}"#)
        .expect("the configuration is valid");
    let name = "Wall".repeat(11);
    let source = format!(
        "enum House {{\nenum Room {{\nenum Wall {{\nenum Stone {{\nfunc paint(one: Int) -> {name}\n{{\nwall\n}}\n}}\n}}\n}}\n}}\n"
    );
    let source = format(&source, &config).expect("the sample is valid");
    assert!(
        source.contains(&format!("{name}\n\t\t\t\t{{\n")),
        "{source}"
    );
    assert!(
        !findings(&source, "{}")
            .iter()
            .any(|found| found.ends_with("opening_brace"))
    );
    let config = Configuration::default();
    let fixed = fix(Path::new("Sample.swift"), &source, &config);
    assert_eq!(fixed, Ok(source));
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
