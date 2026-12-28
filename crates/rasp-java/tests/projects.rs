use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rasp_java::lint::{checkstyle, pmd};

fn sorted(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).expect("the folder of the cases");
    let mut paths: Vec<PathBuf> = entries.map(|entry| entry.expect("a case").path()).collect();
    paths.sort();
    paths
}

fn compare(tool: &str, check: impl Fn(&str, &str, &[u8]) -> Vec<String>) {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/projects")
        .join(tool);
    let mut wrong = Vec::new();
    for case in sorted(&folder) {
        let read = |path: PathBuf| std::fs::read_to_string(path).expect("a file of the case");
        let rules = read(case.join("rules.xml"));
        let expected = read(case.join("findings.txt"));
        let expected: BTreeSet<&str> = expected.lines().collect();
        assert!(!expected.is_empty(), "{} has no findings", case.display());
        let mut found: BTreeSet<String> = BTreeSet::new();
        for path in sorted(&case) {
            if path
                .extension()
                .is_some_and(|extension| extension == "java")
            {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let bytes = std::fs::read(&path).expect("a file of the case");
                let lines = check(&rules, &path.to_string_lossy(), &bytes);
                found.extend(lines.into_iter().map(|line| format!("{name} {line}")));
            }
        }
        let name = case.file_name().unwrap_or_default().to_string_lossy();
        let found: BTreeSet<&str> = found.iter().map(String::as_str).collect();
        let missing = expected.difference(&found);
        wrong.extend(missing.map(|line| format!("{name}: missing {line}")));
        let extra = found.difference(&expected);
        wrong.extend(extra.map(|line| format!("{name}: extra {line}")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_checkstyle_file_finds_what_checkstyle_finds() {
    compare("checkstyle", |rules, path, source| {
        let rules = checkstyle::project::Module::parse(rules).expect("the rules parse");
        let folder = Path::new(path).parent().expect("the folder of the case");
        let files = |name: &str| std::fs::read_to_string(folder.join(name));
        let config = checkstyle::project::Config::with_files(&rules, &files)
            .expect("every rule is supported");
        let found = config
            .check(path, &config.text(source))
            .expect("the case parses");
        let lines = found.iter().map(|one| {
            let column = one.column.unwrap_or(0);
            format!("{} {column} {}", one.line, one.rule)
        });
        lines.collect()
    });
}

#[test]
fn a_pmd_ruleset_finds_what_pmd_finds() {
    compare("pmd", |rules, path, source| {
        let rules = pmd::project::Ruleset::parse(rules).expect("the rules parse");
        let config = pmd::project::Config::new(&rules).expect("every rule is supported");
        let source = String::from_utf8_lossy(source);
        let found = config.check(path, &source).expect("the case parses");
        let lines = found.iter().map(|one| {
            let ((line, column), (end, last)) = (one.start, one.end);
            format!("{line} {column} {end} {last} {} {}", one.rule, one.priority)
        });
        lines.collect()
    });
}

#[test]
fn categories_that_a_build_names_keep_their_deprecated_rules() {
    const SOURCE: &str = "class A {\n  int f(String s) {\n    s.trim();\n    int b = s.length();\n    return b;\n  }\n\n  @SuppressWarnings(\"fallthrough\")\n  void g(int c) {\n    switch (c) {\n      default:\n        c = 2;\n      case 0:\n        c = 1;\n    }\n  }\n}\n";
    let rules = |ruleset: Option<pmd::project::Ruleset>| -> Vec<&'static str> {
        let config = pmd::project::Config::new(&ruleset.expect("a ruleset")).expect("its rules");
        let found = config.check("A.java", SOURCE).expect("Java");
        found.into_iter().map(|violation| violation.rule).collect()
    };
    let direct = rules(pmd::project::Ruleset::of_categories(
        "category/java/bestpractices.xml,category/java/codestyle.xml,category/java/errorprone.xml",
    ));
    let referenced = rules(pmd::project::Ruleset::parse(
        "<ruleset><rule ref=\"category/java/codestyle.xml\"/><rule ref=\"category/java/errorprone.xml\"/></ruleset>",
    ));
    for rule in ["UnnecessaryLocalBeforeReturn", "UselessPureMethodCall"] {
        assert!(direct.contains(&rule), "{direct:?}");
        assert!(!referenced.contains(&rule), "{referenced:?}");
    }
    assert!(
        !direct.contains(&"DefaultLabelNotLastInSwitchStmt"),
        "{direct:?}"
    );
    assert!(
        direct.contains(&"DefaultLabelNotLastInSwitch"),
        "{direct:?}"
    );
    assert!(!direct.contains(&"ImplicitSwitchFallThrough"), "{direct:?}");
    assert!(
        referenced.contains(&"ImplicitSwitchFallThrough"),
        "{referenced:?}"
    );
}

fn below_a_base(base: &str, filter: &str, inside: &str) -> Option<usize> {
    let root = if cfg!(windows) { "C:/p" } else { "/p" };
    let rules = format!(
        "<!DOCTYPE module PUBLIC \"-//Checkstyle//DTD Checkstyle Configuration 1.3//EN\" \"https://checkstyle.org/dtds/configuration_1_3.dtd\"><module name=\"Checker\"><property name=\"basedir\" value=\"{root}{base}\"/><module name=\"{filter}\"><property name=\"{}\" value=\"^(\\.\\.[/\\\\])?src\"/>{}</module><module name=\"TreeWalker\">{inside}<module name=\"EmptyStatement\"/></module></module>",
        if filter == "BeforeExecutionExclusionFileFilter" {
            "fileNamePattern"
        } else {
            "files"
        },
        if filter == "SuppressionSingleFilter" {
            "<property name=\"checks\" value=\".*\"/>"
        } else {
            ""
        },
    );
    let rules = checkstyle::project::Module::parse(&rules).expect("the rules parse");
    let config = checkstyle::project::Config::new(&rules).ok()?;
    let [plain, verbatim, slashed] = ["", r"\\?\", "//?/"].map(|start| {
        let path = format!("{start}{root}/src/A.java");
        let found = config.check(&path, "class A {\n  int a;;\n}\n");
        found.expect("Java").len()
    });
    assert_eq!([verbatim, slashed], [plain; 2], "{filter} {base}");
    Some(plain)
}

#[test]
fn a_checkstyle_file_with_a_base_folder_filters_by_the_path_below_it() {
    for filter in [
        "SuppressionSingleFilter",
        "BeforeExecutionExclusionFileFilter",
    ] {
        for base in ["", "/", "/lib", "/lib/../lib"] {
            assert_eq!(below_a_base(base, filter, ""), Some(0), "{filter} {base}");
        }
        assert_eq!(below_a_base("/src", filter, ""), Some(1), "{filter}");
        assert_eq!(below_a_base("/lib/x", filter, ""), Some(1), "{filter}");
        let tree = "<module name=\"SuppressionXpathSingleFilter\"><property name=\"files\" value=\"^src\"/><property name=\"checks\" value=\".*\"/></module>";
        assert_eq!(below_a_base("/src", filter, tree), Some(1), "{filter}");
    }
    let filter = "SuppressWithPlainTextCommentFilter";
    assert_eq!(below_a_base("", filter, ""), None);
}
