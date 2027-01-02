use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::build_blocks::without_comments;
use super::build_scripts::text_of;
use super::checkstyle_config::{existing, gradle_files, maven_value};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Declared {
    pub(crate) rule_sets: String,
    pub(crate) lowest_priority: Option<u8>,
    pub(crate) warnings: Vec<String>,
}

pub(super) const CONFIGS: &[&str] = &["pmd.xml", "pmd-ruleset.xml", "config/pmd/pmd.xml"];

const CATEGORIES: &[&str] = &[
    "bestpractices",
    "codestyle",
    "design",
    "documentation",
    "errorprone",
    "multithreading",
    "performance",
    "security",
];

const GRADLE_DEFAULT: &str = "category/java/errorprone.xml";

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

static XML_COMMENT: LazyLock<Regex> = LazyLock::new(|| compile("(?s)<!--.*?-->"));
static PLUGIN: LazyLock<Regex> = LazyLock::new(|| compile("(?s)<plugin>.*?</plugin>"));
static MAVEN_RULE_SET: LazyLock<Regex> =
    LazyLock::new(|| compile(r"<ruleset>\s*([^<]+?)\s*</ruleset>"));
static MAVEN_PRIORITY: LazyLock<Regex> =
    LazyLock::new(|| compile(r"<minimumPriority>\s*([^<]+?)\s*</minimumPriority>"));
static GRADLE_RULE_SETS: LazyLock<Regex> = LazyLock::new(|| compile(r"\bruleSets\b"));
static GRADLE_FILES: LazyLock<Regex> = LazyLock::new(|| compile(r"\bruleSet(?:Files|Config)\b"));
static GRADLE_PLUGIN: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"\bpmd\s*\{|\bid\s*\(?\s*["']pmd["']|\bPmdExtension\b"#));
static GRADLE_NOTHING: LazyLock<Regex> = LazyLock::new(|| {
    let nothing = r"(?:\[\s*\]|\w*(?:<\w+>)?\(\s*\))";
    compile(&format!(
        r"^[\s=]*(?:{nothing}|\.clear\(\s*\)|\.\w+\(\s*{nothing}\s*\))(?:\s+as\s+\w+)?\s*$"
    ))
});
static MAVEN_PLUGIN: LazyLock<Regex> =
    LazyLock::new(|| compile(r"<artifactId>\s*maven-pmd-plugin\s*</artifactId>"));
static GRADLE_PRIORITY: LazyLock<Regex> =
    LazyLock::new(|| compile(r"\brulesMinimumPriority\s*(?:=|\.set\s*\()?\s*([\w.$\x22']+)"));
static QUOTED: LazyLock<Regex> = LazyLock::new(|| compile(r#"["']([^"'\n]+)["']"#));
static GRADLE_ROOT: LazyLock<Regex> =
    LazyLock::new(|| compile(r"^\$\{?(?:(?:project|rootProject)\.)?(?:rootDir|projectDir)\b\}?/"));

pub(crate) fn declared(root: &Path) -> Option<Declared> {
    maven(root).or_else(|| gradle(root))
}

fn rule_set(root: &Path, name: &str) -> String {
    existing(root, name).map_or_else(
        || name.trim_start_matches('/').to_owned(),
        |path| dunce::simplified(&path).to_string_lossy().into_owned(),
    )
}

fn given<'t>(pattern: &Regex, text: &'t str) -> Option<&'t str> {
    Some(pattern.captures(text)?.get(1)?.as_str())
}

fn priority(value: &str) -> Option<u8> {
    value.parse().ok().filter(|value| (1..=5).contains(value))
}

fn unreadable(name: &str) -> String {
    format!("the build sets `{name}` for PMD in a way that rasp cannot read, so it is not followed")
}

fn is_known(name: &str) -> bool {
    if name.contains(',') {
        return false;
    }
    let Some(category) = name.strip_prefix("category/java/") else {
        return name.starts_with("category/")
            || name == "rulesets/java/quickstart.xml"
            || name.contains("://")
            || rasp_write::is_file(Path::new(name));
    };
    let category = category.split_once(".xml").map(|(category, _)| category);
    category.is_some_and(|category| CATEGORIES.contains(&category))
}

impl Declared {
    fn new(names: impl IntoIterator<Item = String>, lowest_priority: Option<u8>) -> Option<Self> {
        let mut seen = BTreeSet::new();
        let (known, missing): (Vec<String>, Vec<String>) = names
            .into_iter()
            .filter(|name| seen.insert(name.clone()))
            .partition(|name| is_known(name));
        (!seen.is_empty() || lowest_priority.is_some()).then(|| Self {
            rule_sets: known.join(","),
            lowest_priority,
            warnings: (!missing.is_empty())
                .then(|| {
                    let sets = if missing.len() == 1 { "set" } else { "sets" };
                    let names = missing.join(", ");
                    format!("the build names the PMD rule {sets} {names}, which rasp cannot use")
                })
                .into_iter()
                .collect(),
        })
    }
}

pub(super) fn sets_rules(path: &Path) -> bool {
    text_of(path).is_ok_and(|text| {
        let text = without_comments(&text);
        GRADLE_PLUGIN.is_match(&text)
            && [&GRADLE_FILES, &GRADLE_RULE_SETS, &GRADLE_PRIORITY]
                .iter()
                .any(|setting| setting.is_match(&text))
    })
}

fn maven(root: &Path) -> Option<Declared> {
    let pom = text_of(&root.join("pom.xml")).ok()?;
    let text = XML_COMMENT.replace_all(&pom, "");
    let plugins: Vec<&str> = PLUGIN
        .find_iter(&text)
        .map(|plugin| plugin.as_str())
        .filter(|plugin| MAVEN_PLUGIN.is_match(plugin))
        .collect();
    let rule_sets = plugins.iter().flat_map(|plugin| {
        MAVEN_RULE_SET
            .captures_iter(plugin)
            .filter_map(|found| found.get(1))
            .map(|name| rule_set(root, &maven_value(root, &pom, name.as_str())))
    });
    let lowest = plugins
        .iter()
        .find_map(|plugin| given(&MAVEN_PRIORITY, plugin))
        .map(|value| maven_value(root, &pom, value));
    let read = lowest.as_deref().and_then(priority);
    let mut declared = Declared::new(rule_sets, read).unwrap_or_default();
    if lowest.is_some() && read.is_none() {
        declared.warnings.push(unreadable("minimumPriority"));
    }
    (declared != Declared::default()).then_some(declared)
}

fn gradle(root: &Path) -> Option<Declared> {
    gradle_files(root).iter().find_map(|path| {
        let text = text_of(path).ok()?;
        let text = without_comments(&text);
        named_in_gradle(root, &text)
    })
}

fn expression(text: &str) -> &str {
    let mut depth = 0_usize;
    let mut quote = None;
    let mut last = '=';
    for (at, c) in text.char_indices() {
        if let Some(open) = quote {
            quote = (c != open).then_some(open);
        } else {
            match c {
                '"' | '\'' => quote = Some(c),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth > 0 => depth -= 1,
                ')' | ']' | '}' | ';' => return text.get(..at).unwrap_or(text),
                '\n' if depth == 0 && !matches!(last, '=' | ',') => {
                    return text.get(..at).unwrap_or(text);
                }
                _ => {}
            }
        }
        if !c.is_whitespace() {
            last = c;
        }
    }
    text
}

fn values(text: &str, setting: &Regex, ending: &str) -> Option<Result<Vec<String>, String>> {
    let given: Vec<(&str, &str)> = setting
        .find_iter(text)
        .filter_map(|name| Some((name.as_str(), expression(text.get(name.end()..)?))))
        .collect();
    let (name, _) = given.first()?;
    let mut names = Vec::new();
    for (_, value) in &given {
        let found: Vec<String> = QUOTED
            .captures_iter(value)
            .filter_map(|found| Some(found.get(1)?.as_str().to_owned()))
            .filter(|name| name.contains(ending))
            .collect();
        if found.is_empty() && !GRADLE_NOTHING.is_match(value) {
            return Some(Err((*name).to_owned()));
        }
        names.extend(found);
    }
    Some(Ok(names))
}

fn named_in_gradle(root: &Path, text: &str) -> Option<Declared> {
    if !GRADLE_PLUGIN.is_match(text) {
        return None;
    }
    let sets = values(text, &GRADLE_RULE_SETS, "");
    let files = values(text, &GRADLE_FILES, ".xml");
    let is_silent = sets.is_none() && !matches!(&files, Some(Ok(files)) if !files.is_empty());
    let mut unread = Vec::new();
    let mut names = Vec::new();
    for given in [sets, files].into_iter().flatten() {
        match given {
            Ok(given) => names.extend(
                given
                    .iter()
                    .map(|name| rule_set(root, &GRADLE_ROOT.replace(name, ""))),
            ),
            Err(name) => unread.push(name),
        }
    }
    let has_unread = !unread.is_empty();
    if is_silent
        && !has_unread
        && !CONFIGS
            .iter()
            .any(|name| rasp_write::is_file(&root.join(name)))
    {
        names.push(GRADLE_DEFAULT.to_owned());
    }
    let lowest = given(&GRADLE_PRIORITY, text);
    let read = lowest.and_then(priority);
    if lowest.is_some() && read.is_none() {
        unread.push("rulesMinimumPriority".to_owned());
    }
    let mut declared = Declared::new(names, read).unwrap_or_default();
    declared
        .warnings
        .extend(unread.iter().map(|name| unreadable(name)));
    (declared != Declared::default()).then_some(declared)
}

#[cfg(test)]
mod tests {
    use super::{Declared, declared};

    fn read(files: &[(&str, &str)]) -> Option<Declared> {
        let dir = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            let path = dir.path().join(rel);
            drop(path.parent().map(std::fs::create_dir_all));
            std::fs::write(path, text).unwrap();
        }
        let mut found = declared(dir.path())?;
        let root = format!("{}{}", dir.path().display(), std::path::MAIN_SEPARATOR);
        found.rule_sets = found.rule_sets.replace(&root, "").replace('\\', "/");
        Some(found)
    }

    #[test]
    fn the_rule_sets_of_a_build_are_found() {
        let rules = ("config/rules.xml", "<ruleset/>");
        let pom = "<project><properties><pmd.dir>config</pmd.dir></properties><plugin><artifactId>maven-pmd-plugin</artifactId><configuration><minimumPriority>3</minimumPriority><rulesets><ruleset>${pmd.dir}/rules.xml</ruleset><!--<ruleset>old.xml</ruleset>--><ruleset>/category/java/security.xml</ruleset></rulesets></configuration></plugin></project>";
        for (name, build, expected, priority) in [
            (
                "pom.xml",
                pom,
                "config/rules.xml,category/java/security.xml",
                Some(3),
            ),
            (
                "build.gradle",
                "plugins { id 'pmd' }\npmd {\n  ruleSetFiles = files(\"$rootDir/config/rules.xml\")\n  rulesMinimumPriority = 2\n}\n",
                "config/rules.xml",
                Some(2),
            ),
            (
                "build.gradle.kts",
                "pmd {\n  ruleSets = listOf(\n    \"category/java/design.xml\",\n    \"category/java/security.xml\"\n  )\n}\n",
                "category/java/design.xml,category/java/security.xml",
                None,
            ),
            (
                "build.gradle",
                "pmd {\n  // ruleSets = ['a.xml']\n  consoleOutput = true\n}\n",
                "category/java/errorprone.xml",
                None,
            ),
        ] {
            assert_eq!(
                read(&[rules, (name, build)]),
                Some(Declared {
                    rule_sets: expected.to_owned(),
                    lowest_priority: priority,
                    warnings: Vec::new(),
                }),
                "{build}"
            );
        }
        for (build, sets, warned) in [
            (
                "pmd { ruleSets = [] // none\n ruleSetFiles = files('config/rules.xml') }\n",
                "config/rules.xml",
                0,
            ),
            (
                "pmd { ruleSets = emptyList<String>(); ruleSetFiles = files('config/rules.xml') }\n",
                "config/rules.xml",
                0,
            ),
            (
                "pmd { ruleSets.clear()\n ruleSetFiles = files('config/rules.xml') }\n",
                "config/rules.xml",
                0,
            ),
            (
                "pmd { ruleSets = [] as Set\n ruleSetFiles = files('config/rules.xml') }\n",
                "config/rules.xml",
                0,
            ),
            (
                "pmd {\n ruleSetFiles = files(\n  \"$rootDir/config/rules.xml\"\n )\n}\n",
                "config/rules.xml",
                0,
            ),
            (
                "pmd {\n ruleSets 'category/java/bestpractices.xml/UnusedPrivateField',\n  'category/java/gone.xml'\n}\n",
                "category/java/bestpractices.xml/UnusedPrivateField",
                1,
            ),
            ("pmd { ruleSets = ['java-basic'] }\n", "", 1),
            (
                "pmd { ruleSetFiles = files(file('config').listFiles()) }\n",
                "",
                1,
            ),
            (
                "pmd { ruleSets = []; ruleSetFiles = files('config/rules.xml') /* 'old.xml' */ }\n",
                "config/rules.xml",
                0,
            ),
            (
                "pmd { ruleSetFiles = files('config/rules.xml') } // was 'old.xml'\n",
                "config/rules.xml",
                0,
            ),
            ("pmd { ruleSetFiles = files('a, b.xml') }\n", "", 1),
        ] {
            let found = read(&[rules, ("build.gradle", build)]).unwrap();
            assert_eq!(
                (found.rule_sets.as_str(), found.warnings.len()),
                (sets, warned),
                "{build}"
            );
        }
        let plain = ("build.gradle", "plugins { id 'pmd' }\n");
        assert_eq!(read(&[plain, ("config/pmd/pmd.xml", "<ruleset/>")]), None);
        let only = "<plugin><artifactId> maven-pmd-plugin </artifactId><minimumPriority>2</minimumPriority></plugin>";
        assert_eq!(read(&[("pom.xml", only)]).unwrap().lowest_priority, Some(2));
        let elsewhere = "pmd { ruleSetFiles = files(\"gone.xml\") }\n";
        let found = read(&[("build.gradle", elsewhere)]).unwrap();
        assert_eq!((found.rule_sets.as_str(), found.warnings.len()), ("", 1));
        assert_eq!(read(&[("build.gradle", "plugins { id 'java' }\n")]), None);
        assert_eq!(read(&[("pom.xml", "<project/>")]), None);
    }
}
