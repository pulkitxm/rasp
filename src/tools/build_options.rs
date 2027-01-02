use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use regex::Regex;

use super::Found;
use super::build_blocks::{parts, without_comments, without_strings};
use super::checkstyle_config::gradle_files;
use super::java::Engine;
use super::plugin_pom::{self, Pom};
use super::project_formatter::Modules;
use super::project_formatter::and_more;
use super::spotless::{call, listed, literals, matches_below};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Level {
    Info,
    Warning,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Options {
    pub(super) properties: Vec<(String, String)>,
    pub(super) fails_on: Option<Level>,
    raised_by: Option<(PathBuf, &'static str)>,
    set: BTreeSet<String>,
    is_of_maven: bool,
    excludes: Vec<String>,
    leaves_out_tests: bool,
    ignored_rules: Vec<String>,
    unread: BTreeMap<PathBuf, BTreeSet<String>>,
}

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

static EXCLUDE_CALL: LazyLock<Regex> = LazyLock::new(|| call("exclude"));
static PROPERTIES: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"(?s)\bconfigProperties\b\s*(?:(?:=|\+=|\.set\s*\(|\.putAll\s*\()\s*)?(?:\[([^\[\]]*)\]|(?:mutableM|m)apOf\s*(?:<[^>]*>)?\s*\(([^()]*)\))[ \t]*\)?[ \t]*(?:;|\n|$)",
    )
});
static NO_WARNINGS: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"(?m)^\s*maxWarnings(?:\s*=\s*|\.set\s*\(\s*|[ \t]+)0\s*\)?\s*;?\s*$")
});
static ENTRY: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"^\s*(?:["']([\w.\-]+)["']|([\w.\-]+))\s*(?::|\bto\b)\s*(?:"([^"\n]*)"|'([^'\n]*)'|([\w.]+))\s*$"#,
    )
});
static GRADLE_ROOT: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"\$\{?(?:(?:project|rootProject)\.)?(?:rootDir|projectDir)\b\}?|^(?:(?:project|rootProject)\.)?(?:rootDir|projectDir)$",
    )
});
static AROUND_ALL: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"^\s*(?:(?:configure\s*\(\s*)?(?:rootProject\.)?(?:all|sub)projects(?:\s*\))?|(?:project\.)?tasks|(?:project\.)?afterEvaluate|(?:project\.)?(?:pluginManager|plugins)\s*\.\s*with(?:Id|Plugin)\s*\(\s*["'](?:org\.gradle\.)?(?:checkstyle|pmd)["']\s*\)|(?:project\.)?plugins\.withType\s*[(<]\s*(?:Checkstyle|Pmd)Plugin\b.*)\s*$"#,
    )
});
static SHARED: LazyLock<Regex> = LazyLock::new(|| compile(r"\b(?:all|sub)projects\b"));
static INCLUDES: LazyLock<Regex> = LazyLock::new(|| compile(r"\binclude(?:Flat)?\b"));
static DEPENDS: LazyLock<Regex> =
    LazyLock::new(|| compile(r"\b(?:if|else|return|switch|when|unless)\b|\?|&&|\|\|"));
static PARAMETER: LazyLock<Regex> =
    LazyLock::new(|| compile(r"^\s*(?:\w+\s+)?(\w+)\s*(?::\s*\w+\s*)?->"));
static RULES_OF_ONE_TASK: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"\bcheckstyle[A-Z]\w*\.(?:\w+\.)*(config|configDirectory|configFile)\b")
});
static RULES_OF_A_NAMED_TASK: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"["']checkstyle[A-Z]\w*["'][^\n]*\b\w+\.(config|configDirectory|configFile)\b\s*(?:=|\.set\b)"#,
    )
});
static RULES_FROM_ELSEWHERE: LazyLock<Regex> =
    LazyLock::new(|| compile(r"\bconfig\b\s*(?:=|\.set\s*\().*\b(?:fromString|fromUri)\b"));
static MODULES: LazyLock<Regex> = LazyLock::new(|| compile(r"\bsubprojects\b"));
static ELSEWHERE: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"^\s*(?:\w+\.)*(?:reports|dependencies|configurations|buildscript|repositories|publishing)\b|^\s*\w+\s*\(\s*["'][^"'\n]*:[^"'\n]*["']\s*\)\s*$"#,
    )
});
static MAKES_A_TASK: LazyLock<Regex> =
    LazyLock::new(|| compile(r"\b(?:register|create)\b|^\s*task\b"));

struct Plugin {
    name: &'static str,
    artifact: &'static str,
    maven_unread: &'static [&'static str],
    maven_tests: &'static str,
    maven_rules: &'static [&'static str],
    properties: &'static [(&'static str, &'static str)],
    about: LazyLock<Regex>,
    kind: LazyLock<Regex>,
    extension: LazyLock<Regex>,
    tasks: LazyLock<Regex>,
    settings: LazyLock<Regex>,
    statements: LazyLock<Regex>,
    task_statements: LazyLock<Regex>,
}

static CHECKSTYLE: Plugin = Plugin {
    name: "Checkstyle",
    artifact: "maven-checkstyle-plugin",
    maven_unread: &[
        "checkstyleRules",
        "excludeGeneratedSources",
        "failOnViolation",
        "includes",
        "maxAllowedViolations",
        "propertiesLocation",
        "skip",
        "sourceDirectories",
        "sourceDirectory",
        "testSourceDirectories",
        "testSourceDirectory",
    ],
    maven_tests: "includeTestSourceDirectory",
    maven_rules: &["configLocation", "headerLocation", "suppressionsLocation"],
    properties: &[
        (
            "checkstyle.excludeGeneratedSources",
            "excludeGeneratedSources",
        ),
        ("checkstyle.excludes", "excludes"),
        ("checkstyle.failOnViolation", "failOnViolation"),
        ("checkstyle.includes", "includes"),
        (
            "checkstyle.includeTestSourceDirectory",
            "includeTestSourceDirectory",
        ),
        ("checkstyle.maxAllowedViolations", "maxAllowedViolations"),
        ("checkstyle.properties.location", "propertiesLocation"),
        ("checkstyle.skip", "skip"),
        ("checkstyle.violation.ignore", "violationIgnore"),
        ("checkstyle.violationSeverity", "violationSeverity"),
    ],
    about: LazyLock::new(|| compile(r"\bcheckstyle(?:[A-Z]\w*)?\b|\b\w*Checkstyle(?:[A-Z]\w*)?\b")),
    kind: LazyLock::new(|| compile(r"\bCheckstyle\b")),
    extension: LazyLock::new(|| {
        compile(
            r"^\s*(?:project\.)?(?:checkstyle|(?:extensions\.)?(?:configure|getByType)\s*[<(].*\bCheckstyleExtension\b.*)\s*$",
        )
    }),
    tasks: LazyLock::new(|| shared_tasks("Checkstyle")),
    settings: LazyLock::new(|| {
        settings(
            "config|configDirectory|configFile|configProperties|enabled|excludes?|ignoreFailures|include|isEnabled|isIgnoreFailures|maxErrors|maxWarnings|onlyIf|setExcludes|setIncludes|source|sourceSets",
        )
    }),
    statements: LazyLock::new(|| {
        statements(
            r"checkstyle(?:[A-Z]\w*)?",
            "configProperties|enabled|excludes?|ignoreFailures|include|isEnabled|isIgnoreFailures|maxErrors|maxWarnings|onlyIf|source|sourceSets",
        )
    }),
    task_statements: LazyLock::new(|| task_statements("checkstyle", "Checkstyle")),
};

static PMD: Plugin = Plugin {
    name: "PMD",
    artifact: "maven-pmd-plugin",
    maven_unread: &[
        "compileSourceRoots",
        "excludeFromFailureFile",
        "excludeRoots",
        "failOnViolation",
        "failurePriority",
        "includes",
        "maxAllowedViolations",
        "skip",
        "suppressMarker",
        "testSourceRoots",
    ],
    maven_tests: "includeTests",
    maven_rules: &["minimumPriority", "rulesets"],
    properties: &[
        ("pmd.excludeFromFailureFile", "excludeFromFailureFile"),
        ("pmd.failOnViolation", "failOnViolation"),
        ("pmd.failurePriority", "failurePriority"),
        ("pmd.maxAllowedViolations", "maxAllowedViolations"),
        ("pmd.skip", "skip"),
        ("pmd.suppressMarker", "suppressMarker"),
    ],
    about: LazyLock::new(|| compile(r"\bpmd(?:[A-Z]\w*)?\b|\b\w*Pmd(?:[A-Z]\w*)?\b")),
    kind: LazyLock::new(|| compile(r"\bPmd\b")),
    extension: LazyLock::new(|| {
        compile(
            r"^\s*(?:project\.)?(?:pmd|(?:extensions\.)?(?:configure|getByType)\s*[<(].*\bPmdExtension\b.*)\s*$",
        )
    }),
    tasks: LazyLock::new(|| shared_tasks("Pmd")),
    settings: LazyLock::new(|| {
        settings(
            "enabled|excludes?|ignoreFailures|include|isEnabled|isIgnoreFailures|maxFailures|onlyIf|setExcludes|setIncludes|source|sourceSets",
        )
    }),
    statements: LazyLock::new(|| {
        statements(
            r"pmd(?:[A-Z]\w*)?",
            "enabled|excludes?|ignoreFailures|include|isEnabled|isIgnoreFailures|maxFailures|onlyIf|source|sourceSets",
        )
    }),
    task_statements: LazyLock::new(|| task_statements("pmd", "Pmd")),
};

const HARMLESS: &[(&str, &[&str])] = &[
    ("configProperties", &["[:]", "emptyMap(", "mapOf("]),
    ("enabled", &["true"]),
    ("excludeGeneratedSources", &["false"]),
    ("failOnViolation", &["true"]),
    ("failurePriority", &["5"]),
    ("ignoreFailures", &["false"]),
    ("includeTestSourceDirectory", &["true"]),
    ("includeTests", &["true"]),
    ("includes", &["**/*.java"]),
    ("isEnabled", &["true"]),
    ("isIgnoreFailures", &["false"]),
    ("maxAllowedViolations", &["0"]),
    ("maxErrors", &["0"]),
    ("maxFailures", &["0"]),
    ("maxWarnings", &["Int.MAX_VALUE", "Integer.MAX_VALUE"]),
    ("skip", &["false"]),
];

const REPLACED_BY: &[(&str, &[&str])] = &[
    ("excludes", &["excludes", "setExcludes"]),
    ("rules", &["violationIgnore"]),
    ("severity", &["maxWarnings", "violationSeverity"]),
    ("tests", &["includeTestSourceDirectory", "includeTests"]),
];

const TOLERATES: &[&str] = &[
    "enabled",
    "failOnViolation",
    "ignoreFailures",
    "isEnabled",
    "isIgnoreFailures",
    "maxAllowedViolations",
    "maxErrors",
    "maxFailures",
    "onlyIf",
    "skip",
];

fn shared_tasks(kind: &str) -> Regex {
    compile(&format!(
        r"^\s*(?:project\.)?(?:tasks\s*\.\s*)?withType\s*(?:\(\s*{kind}(?:::class(?:\.java)?)?\s*\)|<\s*{kind}\s*>\s*(?:\(\s*\))?)(?:\s*\.\s*(?:all|configureEach|each))?\s*$"
    ))
}

pub(super) fn settings(names: &str) -> Regex {
    compile(&format!(
        r"(?m)(?:^|[\s;(]|\b(?:it|this)\.)({names})\b(?:\s*(?:\+?=|\.(?:set|putAll|put|addAll|add)\s*\(|[(\['\x22])|[ \t]+)[ \t]*([^\s;}}),]*)"
    ))
}

pub(super) fn statements(of: &str, names: &str) -> Regex {
    compile(&format!(
        r"\b{of}\.(?:\w+\.)*({names})\b(?:\s*(?:\+?=|\.(?:set|putAll|put|addAll|add)\s*\(|[(\['\x22])|[ \t]+)[ \t]*([^\s;}}),]*)"
    ))
}

fn task_statements(task: &str, kind: &str) -> Regex {
    compile(&format!(
        r#"(?:["']{task}\w*["']\s*[)\]]|\bwithType\s*(?:\(\s*{kind}\s*\)|<\s*{kind}\s*>\s*(?:\(\s*\))?))\s*\*?\.(?:\w+\.)*(enabled|excludes?|ignoreFailures|include|isEnabled|isIgnoreFailures|maxErrors|maxFailures|maxWarnings|onlyIf|setExcludes|source)\b(?:\s*=)?[ \t]*([^\s;}}),]*)"#
    ))
}

pub(super) fn set_in<'a>(text: &'a str, plain: &str, wanted: &Regex) -> Vec<(&'a str, &'a str)> {
    wanted
        .captures_iter(plain)
        .filter_map(|found| {
            let name = text.get(found.get(1)?.range())?;
            Some((name, text.get(found.get(2)?.range())?))
        })
        .collect()
}

static UNRELATED: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"\b(?:containsKey|findProperty|getenv|getProperty|hasPlugin|hasProperty|property)\s*\([^()]*\)|"[^"\n]*[/:][^"\n]*"|'[^'\n]*[/:][^'\n]*'"#,
    )
});

pub(super) fn is_elsewhere(header: &str) -> bool {
    ELSEWHERE.is_match(header) && !header.trim_start().starts_with("project")
}

fn is_harmless(name: &str, value: &str) -> bool {
    HARMLESS
        .iter()
        .any(|(known, values)| *known == name && values.contains(&value))
}

pub(super) fn declared(root: &Path, engine: Engine) -> Arc<Options> {
    type Known = HashMap<(PathBuf, bool), Arc<Options>>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let key = (root.to_path_buf(), engine == Engine::Pmd);
    let of_key = |known: &Known| known.get(&key).map(Arc::clone);
    let known = of_key(&KNOWN.lock().unwrap_or_else(PoisonError::into_inner));
    known.unwrap_or_else(|| {
        let plugin = plugin(engine);
        let mut read = maven(root, plugin).unwrap_or_else(|| gradle(root, plugin));
        if read.fails_on.is_some() && !super::checkstyle_config::is_chosen(root) {
            read.fails_on = None;
            read.name_the_severity();
        }
        let read = Arc::new(read);
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        drop(known.insert(key.clone(), Arc::clone(&read)));
        drop(known);
        read
    })
}

fn plugin(engine: Engine) -> &'static Plugin {
    match engine {
        Engine::Checkstyle => &CHECKSTYLE,
        Engine::Pmd => &PMD,
    }
}

fn checkstyle_pom(root: &Path) -> Option<Pom> {
    let build = root.join("pom.xml");
    Pom::read(&build, root, CHECKSTYLE.artifact, CHECKSTYLE.properties)
}

pub(super) fn checkstyle_locations(root: &Path) -> BTreeSet<String> {
    let locations = checkstyle_pom(root).map(|pom| pom.values("configLocation"));
    locations.into_iter().flatten().flatten().collect()
}

pub(super) fn checkstyle_location(root: &Path) -> Option<String> {
    let pom = checkstyle_pom(root)?;
    let location = pom.values("configLocation").into_iter().flatten().next();
    location.or_else(|| pom.property("checkstyle.config.location"))
}

fn maven(root: &Path, plugin: &Plugin) -> Option<Options> {
    let build = root.join("pom.xml");
    let pom = Pom::read(&build, root, plugin.artifact, plugin.properties)?;
    let mut options = Options {
        is_of_maven: true,
        ..Options::default()
    };
    let mut unread = BTreeSet::new();
    let mut value = |name: &str| {
        let mut values = pom.values(name);
        if values.len() > 1 {
            _ = unread.insert(name.to_owned());
            return None;
        }
        let property = plugin.properties.iter().find(|(_, own)| *own == name);
        values
            .pop_first()
            .flatten()
            .or_else(|| pom.property(property?.0))
            .filter(|value| !value.is_empty())
    };
    let excludes = value("excludes");
    let ignored = value("violationIgnore");
    let severity = value("violationSeverity");
    let expansion = value("propertyExpansion");
    let tests = value(plugin.maven_tests);
    let others: Vec<&str> = plugin
        .maven_unread
        .iter()
        .copied()
        .filter(|name| value(name).is_some_and(|value| !is_harmless(name, &value)))
        .collect();
    unread.extend(others.into_iter().map(str::to_owned));
    unread.extend(pom.set_by_an_active_profile(|name| plugin.names(name)));
    options.leaves_out_tests = tests.is_some_and(|value| value == "false");
    if let Some(value) = excludes {
        let globs: Vec<String> = split(&value).collect();
        if globs.iter().any(|glob| !is_plain_glob(glob)) {
            _ = unread.insert("excludes".to_owned());
        } else {
            options.excludes = globs;
        }
    }
    if let Some(value) = ignored {
        let (rules, packages): (Vec<String>, Vec<String>) =
            split(&value).partition(|rule| rule.starts_with(char::is_uppercase));
        options.ignored_rules = rules;
        if !packages.is_empty() {
            _ = unread.insert("violationIgnore".to_owned());
        }
    }
    let tolerates = TOLERATES.iter().any(|name| unread.contains(*name));
    match severity.as_deref() {
        None | Some("error") => {}
        Some("warning") if !tolerates => {
            options.raise(Level::Warning, &build, "violationSeverity");
        }
        Some("info") if !tolerates => options.raise(Level::Info, &build, "violationSeverity"),
        Some(_) => _ = unread.insert("violationSeverity".to_owned()),
    }
    for line in expansion.iter().flat_map(|value| value.lines()) {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let (name, value) = line.split_once(['=', ':']).unwrap_or(("", ""));
        if !options.set(name, value) {
            let name = if name.is_empty() {
                "propertyExpansion"
            } else {
                name.trim()
            };
            _ = unread.insert(name.to_owned());
        }
    }
    options.leave(&build, unread);
    Some(options)
}

fn split(value: &str) -> impl Iterator<Item = String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
}

fn is_plain_glob(glob: &str) -> bool {
    !glob.contains(['{', '}', '[', ']', '$', '%'])
}

fn gradle(root: &Path, plugin: &Plugin) -> Options {
    let mut options = Options::default();
    let scripts: Vec<(PathBuf, String)> = gradle_files(root)
        .into_iter()
        .filter_map(|build| {
            let text = rasp_write::own_text(&build)?;
            Some((build, text))
        })
        .collect();
    let has_modules = has_modules(root);
    let is_top = |build: &Path| {
        let name = build.file_name().unwrap_or_default().to_string_lossy();
        build.parent() == Some(root) && name.starts_with("build.gradle")
    };
    for (build, text) in &scripts {
        let name = build.file_name().unwrap_or_default().to_string_lossy();
        let is_applied = || {
            let mut tops = scripts.iter().filter(|(top, _)| is_top(top));
            tops.find_map(|(_, text)| applied(root, text, &name, has_modules))
        };
        if plugin.is_in(text) {
            let scope = if is_top(build) {
                Scope::of_the_root(has_modules)
            } else {
                is_applied().unwrap_or(Scope::Unknown)
            };
            options.read_script(root, plugin, (build, text), scope);
        }
    }
    let unread: BTreeSet<String> = options.unread.values().flatten().cloned().collect();
    options.give_way(&unread);
    if options.fails_on.is_none() {
        options.name_the_severity();
    }
    options
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Everywhere,
    Module,
    OnlyInTheRoot,
    Unknown,
}

impl Scope {
    const fn of_the_root(has_modules: bool) -> Self {
        if has_modules {
            Self::OnlyInTheRoot
        } else {
            Self::Everywhere
        }
    }

    fn below(self, root: &Path, headers: &[String]) -> Self {
        let mut shared = headers.iter().filter(|header| SHARED.is_match(header));
        match shared.next() {
            _ if matches!(self, Self::Module | Self::Unknown) => self,
            Some(header) if MODULES.is_match(header) && root.join("src").is_dir() => Self::Unknown,
            Some(_) => Self::Everywhere,
            None => self,
        }
    }
}

fn has_modules(root: &Path) -> bool {
    ["settings.gradle", "settings.gradle.kts"]
        .iter()
        .filter_map(|name| rasp_write::own_text(&root.join(name)))
        .any(|text| INCLUDES.is_match(&without_comments(&text)))
}

fn applied(root: &Path, text: &str, name: &str, has_modules: bool) -> Option<Scope> {
    if !text.contains(name) {
        return None;
    }
    let text = without_comments(&text.replace("\r\n", "\n"));
    parts(&text).into_iter().find_map(|(headers, text)| {
        let mut before = "";
        let is_applied = text.lines().any(|line| {
            let line = line.trim();
            let is_sure = !DEPENDS.is_match(before) || before.ends_with('}');
            let is_applied = is_sure
                && line.starts_with("apply")
                && line.contains("from")
                && literals(line)
                    .iter()
                    .any(|path| path.rsplit('/').next() == Some(name));
            if !line.is_empty() {
                before = line;
            }
            is_applied
        });
        let is_plain = headers.iter().all(|header| AROUND_ALL.is_match(header));
        (is_applied && is_plain).then(|| Scope::of_the_root(has_modules).below(root, &headers))
    })
}

impl Plugin {
    fn is_in(&self, text: &str) -> bool {
        self.about.is_match(text)
    }

    fn names(&self, name: &str) -> bool {
        const FOLLOWED: &[&str] = &[
            "excludes",
            "propertyExpansion",
            "violationIgnore",
            "violationSeverity",
        ];
        self.maven_unread.contains(&name)
            || self.maven_rules.contains(&name)
            || self.maven_tests == name
            || FOLLOWED.contains(&name)
    }

    fn is_about(&self, header: &str) -> bool {
        let header = UNRELATED.replace_all(header, "");
        self.about.is_match(&header)
            && (!MAKES_A_TASK.is_match(&header) || self.kind.is_match(&header))
    }
}

impl Options {
    fn raise(&mut self, level: Level, build: &Path, name: &'static str) {
        self.fails_on = Some(level);
        self.raised_by = Some((build.to_path_buf(), name));
    }

    fn give_way(&mut self, to: &BTreeSet<String>) {
        let is_replaced = |what: &str| {
            let mut all = REPLACED_BY.iter().filter(|(own, _)| *own == what);
            all.any(|(_, names)| names.iter().any(|name| to.contains(*name)))
        };
        if is_replaced("excludes") {
            self.excludes.clear();
        }
        if is_replaced("rules") {
            self.ignored_rules.clear();
        }
        if is_replaced("tests") {
            self.leaves_out_tests = false;
        }
        if is_replaced("severity") || TOLERATES.iter().any(|name| to.contains(*name)) {
            self.fails_on = None;
        }
    }

    pub(super) fn below(&self, module: Option<&BTreeSet<String>>) -> Self {
        let Some(module) = module else {
            return Self {
                excludes: Vec::new(),
                leaves_out_tests: false,
                ignored_rules: Vec::new(),
                fails_on: None,
                ..self.clone()
            };
        };
        let mut own = self.clone();
        own.give_way(module);
        own
    }

    fn name_the_severity(&mut self) {
        if let Some((build, name)) = self.raised_by.take() {
            self.leave(&build, BTreeSet::from([name.to_owned()]));
        }
    }

    fn leave(&mut self, build: &Path, names: BTreeSet<String>) {
        if !names.is_empty() {
            let known = self.unread.entry(build.to_path_buf()).or_default();
            known.extend(names);
        }
    }

    fn set(&mut self, name: &str, value: &str) -> bool {
        let (name, value) = (name.trim(), value.trim());
        if name.is_empty() {
            return false;
        }
        if value.contains('$') {
            return name == "checkstyle.cache.file";
        }
        self.properties.push((name.to_owned(), value.to_owned()));
        true
    }

    fn read_script(
        &mut self,
        root: &Path,
        plugin: &Plugin,
        (build, text): (&Path, &str),
        scope: Scope,
    ) {
        let text = without_comments(&text.replace("\r\n", "\n"));
        let mut unread = BTreeSet::new();
        for (headers, text) in parts(&text) {
            if headers.iter().any(|header| is_elsewhere(header)) {
                continue;
            }
            let text = PARAMETER
                .captures(&text)
                .and_then(|found| Some(found.get(1)?.as_str().to_owned()))
                .map_or_else(
                    || text.clone(),
                    |name| text.replace(&format!("{name}."), "it."),
                );
            let plain = without_strings(&text);
            let named_tasks = RULES_OF_A_NAMED_TASK.captures_iter(&text);
            for found in RULES_OF_ONE_TASK.captures_iter(&plain).chain(named_tasks) {
                unread.extend(found.get(1).map(|name| name.as_str().to_owned()));
            }
            let named = set_in(&text, &plain, &plugin.statements);
            let by_name = set_in(&text, &text, &plugin.task_statements);
            for (name, value) in named.into_iter().chain(by_name) {
                _ = self.set.insert(name.to_owned());
                if !is_harmless(name, value) {
                    _ = unread.insert(name.to_owned());
                }
            }
            let scope = scope.below(root, &headers);
            let headers: Vec<&String> = headers
                .iter()
                .filter(|header| !AROUND_ALL.is_match(header))
                .collect();
            if !headers.iter().any(|header| plugin.is_about(header)) {
                continue;
            }
            let is_whole = matches!(headers.as_slice(), [only]
                if plugin.extension.is_match(only) || plugin.tasks.is_match(only));
            let is_shared = scope == Scope::Everywhere && is_whole && !DEPENDS.is_match(&plain);
            let is_read = (is_whole && scope != Scope::Module)
                || super::checkstyle_config::names_the_same(root, build, &text);
            if RULES_FROM_ELSEWHERE.is_match(&plain) {
                _ = unread.insert("config".to_owned());
            }
            let mut left: BTreeMap<&str, usize> = BTreeMap::new();
            for (name, value) in set_in(&text, &plain, &plugin.settings) {
                let is_rules = matches!(name, "config" | "configDirectory" | "configFile");
                if is_rules && is_read {
                    continue;
                }
                _ = self.set.insert(name.to_owned());
                if !is_harmless(name, value) {
                    *left.entry(name).or_default() += 1;
                }
            }
            if is_shared {
                self.follow(root, build, &text, &mut left);
            }
            unread.extend(left.into_keys().map(str::to_owned));
        }
        self.leave(build, unread);
    }

    fn follow(&mut self, root: &Path, build: &Path, text: &str, left: &mut BTreeMap<&str, usize>) {
        let calls: Vec<Vec<String>> = EXCLUDE_CALL
            .captures_iter(text)
            .filter(|call| {
                let start = call.get(0).map_or(0, |call| call.start());
                let before = text.get(..start).unwrap_or_default();
                let before = before.strip_suffix("it.").unwrap_or(before);
                let before = before.trim_end_matches([' ', '\t']);
                let next = call.get(2).map_or("", |next| next.as_str());
                (before.is_empty() || before.ends_with(['\n', ';', '>']))
                    && matches!(next, "" | ")" | "}" | ";")
            })
            .map(|call| literals(call.get(1).map_or("", |given| given.as_str())))
            .filter(|globs| globs.iter().all(|glob| is_plain_glob(glob)))
            .collect();
        if left.get("exclude") == Some(&calls.len()) {
            _ = left.remove("exclude");
            for glob in calls.into_iter().flatten() {
                self.excludes
                    .push(format!("{}/**", glob.trim_end_matches('/')));
                self.excludes.push(glob);
            }
        }
        if left.get("maxWarnings") == Some(&1) && NO_WARNINGS.is_match(text) {
            _ = left.remove("maxWarnings");
            self.raise(Level::Warning, build, "maxWarnings");
        }
        let maps: Vec<_> = PROPERTIES.captures_iter(text).collect();
        if left.get("configProperties") == Some(&maps.len()) {
            let mut is_read = true;
            for map in maps {
                let entries = map.iter().skip(1).flatten().next();
                let entries = entries.map_or("", |entries| entries.as_str());
                for entry in entries.split(',').filter(|entry| !entry.trim().is_empty()) {
                    is_read &= self.follow_entry(root, entry);
                }
            }
            if is_read {
                _ = left.remove("configProperties");
            }
        }
    }

    fn follow_entry(&mut self, root: &Path, entry: &str) -> bool {
        let Some(found) = ENTRY.captures(entry) else {
            return false;
        };
        let mut parts = found.iter().skip(1).flatten().map(|part| part.as_str());
        let (Some(name), Some(value)) = (parts.next(), parts.next()) else {
            return false;
        };
        let here = dunce::simplified(root).to_string_lossy();
        let value = GRADLE_ROOT.replace_all(value, regex::NoExpand(&here));
        let is_code = found
            .get(5)
            .is_some_and(|code| code.as_str() == value && !is_a_value(code.as_str()));
        !is_code && self.set(name, &value)
    }

    pub(super) fn leaves_out(&self, root: &Path, file: &Path) -> bool {
        if self.excludes.is_empty() && !self.leaves_out_tests {
            return false;
        }
        let path = root.join(file);
        let below = path.strip_prefix(root).unwrap_or(&path);
        let sources = below.ancestors().skip(1).find(|dir| {
            let set = dir.parent().and_then(Path::parent);
            set.is_some_and(|src| src.ends_with("src"))
        });
        let is_test = sources
            .and_then(Path::parent)
            .is_some_and(|set| set.ends_with("test"));
        (is_test && self.leaves_out_tests)
            || matches_below(
                &self.excludes,
                sources.unwrap_or_else(|| Path::new("")),
                below,
            )
    }

    pub(super) fn without_ignored(&self, found: Vec<Found>) -> Vec<Found> {
        let is_ignored = |found: &Found| {
            let rule = found.rule.strip_prefix("checkstyle/");
            rule.is_some_and(|rule| self.ignored_rules.iter().any(|own| own == rule))
        };
        found
            .into_iter()
            .filter(|found| !is_ignored(found))
            .collect()
    }
}

fn is_a_value(code: &str) -> bool {
    matches!(code, "true" | "false") || code.parse::<f64>().is_ok()
}

fn holds(name: &str) -> bool {
    let mut all = REPLACED_BY.iter().flat_map(|(_, names)| *names);
    all.any(|own| *own == name)
}

#[derive(Debug, Default, Clone)]
struct Module {
    set: BTreeSet<String>,
    unread: BTreeSet<String>,
}

impl Module {
    fn replaced(self) -> BTreeSet<String> {
        let mut names = self.unread;
        names.extend(self.set.into_iter().filter(|name| holds(name)));
        names
    }
}

fn in_module(root: &Path, build: &Path, plugin: &'static Plugin) -> Module {
    type Known = HashMap<(PathBuf, &'static str), Module>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let key = (build.to_path_buf(), plugin.name);
    let of_key = |known: &Known| known.get(&key).cloned();
    let known = of_key(&KNOWN.lock().unwrap_or_else(PoisonError::into_inner));
    known.unwrap_or_else(|| {
        let read = read_module(root, build, plugin);
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        drop(known.insert(key.clone(), read.clone()));
        drop(known);
        read
    })
}

fn read_module(root: &Path, build: &Path, plugin: &Plugin) -> Module {
    let folder = build.parent().unwrap_or(build);
    if build.extension().is_some_and(|ext| ext == "xml") {
        let Some(pom) = Pom::read(build, folder, plugin.artifact, plugin.properties) else {
            return Module::default();
        };
        let properties = plugin
            .properties
            .iter()
            .filter_map(|(name, own)| Some(((*own).to_owned(), pom.property(name)?)));
        let given: Vec<(String, String)> = pom
            .set(|name| plugin.names(name))
            .into_iter()
            .chain(properties)
            .collect();
        let names = |all: &[&(String, String)]| all.iter().map(|(name, _)| name.clone()).collect();
        let all: Vec<&(String, String)> = given.iter().collect();
        let unread: Vec<&(String, String)> = given
            .iter()
            .filter(|(name, value)| !is_harmless(name, value))
            .collect();
        return Module {
            set: names(&all),
            unread: names(&unread),
        };
    }
    let Some(text) = rasp_write::own_text(build) else {
        return Module::default();
    };
    if !plugin.is_in(&text) {
        return Module::default();
    }
    let mut options = Options::default();
    options.read_script(root, plugin, (build, &text), Scope::Module);
    Module {
        set: options.set,
        unread: options.unread.into_values().flatten().collect(),
    }
}

#[derive(Debug, Default, Clone)]
struct Place {
    scripts: Vec<PathBuf>,
    poms: Vec<PathBuf>,
    is_another_gradle_build: bool,
    is_another_maven_build: bool,
    is_a_module_perhaps: bool,
}

struct Places<'a> {
    root: &'a Path,
    pom: Option<PathBuf>,
    modules: Modules,
    known: HashMap<PathBuf, Place>,
}

impl<'a> Places<'a> {
    fn new(root: &'a Path) -> Self {
        Self {
            root,
            pom: crate::canonical::simple(&root.join("pom.xml")).ok(),
            modules: super::project_formatter::modules(root),
            known: HashMap::new(),
        }
    }

    fn of(&mut self, dir: &Path) -> Place {
        if dir == self.root || !dir.starts_with(self.root) {
            return Place::default();
        }
        if let Some(place) = self.known.get(dir) {
            return place.clone();
        }
        let mut place = dir.parent().map_or_default(|above| self.of(above));
        let in_dir = |names: [&str; 2]| {
            let mut paths = names.into_iter().map(|name| dir.join(name));
            paths.find(|path| rasp_write::is_file(path))
        };
        let settings = in_dir(["settings.gradle", "settings.gradle.kts"]);
        let script = in_dir(["build.gradle", "build.gradle.kts"]);
        let pom = Some(dir.join("pom.xml")).filter(|pom| rasp_write::is_file(pom));
        let is_included = self.modules.folders.contains(dir);
        if is_included {
            place.is_another_gradle_build = false;
            place.is_a_module_perhaps = false;
        } else if settings.is_some() || script.is_some() || pom.is_some() {
            if settings.is_some() {
                place.scripts.clear();
            }
            place.is_another_gradle_build = true;
            place.is_a_module_perhaps =
                script.is_some() && settings.is_none() && !self.modules.are_all_known;
        }
        if pom.is_some() || settings.is_some() || script.is_some() {
            place.is_another_maven_build = true;
            place.poms = pom.iter().cloned().collect();
        }
        place.scripts.extend(script);
        if let Some(pom) = pom {
            let parents = plugin_pom::parents(&pom).into_iter();
            place.poms.extend(parents.take_while(|parent| {
                let is_root = Some(parent) == self.pom.as_ref();
                place.is_another_maven_build &= !is_root;
                !is_root
            }));
        }
        drop(self.known.insert(dir.to_path_buf(), place.clone()));
        place
    }
}

pub(super) type Group<'a> = (Option<BTreeSet<String>>, Vec<&'a PathBuf>);

pub(super) fn by_module<'a>(root: &Path, files: &'a [PathBuf], engine: Engine) -> Vec<Group<'a>> {
    let plugin = plugin(engine);
    let is_of_maven = declared(root, engine).is_of_maven;
    let mut places = Places::new(root);
    let mut known: HashMap<PathBuf, Option<BTreeSet<String>>> = HashMap::new();
    let mut groups: BTreeMap<Option<BTreeSet<String>>, Vec<&PathBuf>> = BTreeMap::new();
    for file in files {
        let path = root.join(file);
        let dir = path.parent().unwrap_or(root);
        let set = known.entry(dir.to_path_buf()).or_insert_with(|| {
            let place = places.of(dir);
            let (builds, is_another) = if is_of_maven {
                (place.poms, place.is_another_maven_build)
            } else {
                (place.scripts, place.is_another_gradle_build)
            };
            (!is_another).then(|| {
                let modules = builds.iter().map(|build| in_module(root, build, plugin));
                modules.flat_map(Module::replaced).collect()
            })
        });
        groups.entry(set.clone()).or_default().push(file);
    }
    groups.into_iter().collect()
}

pub(super) fn warnings(root: &Path, dirs: &BTreeSet<&Path>, engine: Engine) -> Vec<String> {
    let plugin = plugin(engine);
    let mut unread = declared(root, engine).unread.clone();
    let mut places = Places::new(root);
    let mut builds = BTreeSet::new();
    let mut perhaps = BTreeSet::new();
    for dir in dirs {
        let place = places.of(dir);
        if place.is_a_module_perhaps {
            perhaps.extend(place.scripts.last().cloned());
        }
        builds.extend(place.scripts.into_iter().chain(place.poms));
    }
    builds.extend(plugin_pom::parents(&root.join("pom.xml")));
    for build in builds {
        let names = in_module(root, &build, plugin).unread;
        if !names.is_empty() {
            unread.entry(build).or_default().extend(names);
        }
    }
    let mut lines: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (build, names) in unread {
        let builds = lines.entry(listed(&names)).or_default();
        _ = builds.insert(crate::engine::relative(root, &build));
    }
    let name = plugin.name;
    let build = declared(root, engine);
    let shared: BTreeSet<String> = build
        .set
        .iter()
        .filter(|name| holds(name) || *name == "exclude")
        .cloned()
        .collect();
    let folders: BTreeSet<String> = perhaps
        .iter()
        .filter_map(|script| Some(crate::engine::relative(root, script.parent()?)))
        .collect();
    let perhaps = (!shared.is_empty() && !folders.is_empty() && !build.is_of_maven).then(|| {
        format!(
            "the root build sets {} for {name}, which rasp does not follow in {}: it cannot tell from the settings script if they are modules",
            listed(&shared),
            and_more(&folders)
        )
    });
    lines
        .into_iter()
        .map(|(names, builds)| {
            let builds = and_more(&builds);
            format!("{builds} sets {names} for {name}, which rasp does not follow")
        })
        .chain(perhaps)
        .collect()
}
