use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use regex::{Captures, Regex};

use super::build_blocks::{
    Block, blocks_where, java_part_of_pom, java_part_of_script, without_strings,
};
use super::build_scripts::{applied_by, text_of, with_plugin_ids, with_properties};
use super::java::{Imports, Steps, Style};
use super::plugin_pom::published_parent;
use super::spotless::{Fence, Settings, in_extension, in_pom, listed, matches_below, matters};
use crate::fmt::LeftAlone;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Java {
    GoogleJavaFormat(Steps),
    Other(&'static str),
}

#[derive(Debug, Clone, Default)]
struct JavaSetup {
    formatter: Option<Java>,
    build: PathBuf,
    of_a_parent: bool,
    fences: Vec<Fence>,
    targets: Option<Globs>,
    excludes: Option<Globs>,
    unread: BTreeMap<(PathBuf, &'static str), BTreeSet<String>>,
}

#[derive(Debug, Clone)]
struct Globs {
    patterns: Vec<String>,
    build: PathBuf,
    folder: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Scope {
    ThisProject,
    Projects(Vec<String>),
    Modules,
    All,
}

#[derive(Debug, Clone)]
struct Change {
    formatter: Option<Java>,
    settings: Settings,
    scope: Scope,
    build: PathBuf,
    tool: &'static str,
}

#[derive(Debug, Clone, Default)]
struct Build {
    java: Option<JavaSetup>,
    for_modules: Option<JavaSetup>,
    of_modules: Vec<(PathBuf, Change)>,
    project: Option<PathBuf>,
    projects: Arc<Projects>,
    ktfmt: Option<PathBuf>,
    ktlint: BTreeMap<PathBuf, BTreeSet<String>>,
    unread_parent: Option<(PathBuf, String)>,
}

#[derive(Debug, Default)]
struct Projects {
    folders: HashSet<PathBuf>,
    by_name: HashMap<String, PathBuf>,
}

const ANCHORS: &[&str] = &[
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
];

const OTHER_JAVA: &[(&str, &str)] = &[
    (
        r#"\bpalantirJavaFormat\s*[("']|<palantirJavaFormat\b|["']com\.palantir\.java-format["']"#,
        "palantir-java-format",
    ),
    (
        r#"["']io\.spring\.javaformat["']|<artifactId>\s*spring-javaformat-maven-plugin\s*<"#,
        "spring-javaformat",
    ),
    (
        r"<eclipse\b[^>]*>|<artifactId>\s*formatter-maven-plugin\s*<",
        "the Eclipse formatter",
    ),
];

const PLAIN_PARENTS: &[&str] = &[
    "org.apache:apache:",
    "org.sonatype.oss:oss-parent:",
    "org.springframework.boot:spring-boot-starter-parent:",
];

const PRETTIER_JAVA: &str = "prettier-plugin-java";
const PRETTIER_SETUPS: &[&str] = &[
    ".prettierrc",
    ".prettierrc.json",
    ".prettierrc.yaml",
    ".prettierrc.yml",
    "package.json",
];
const SIGNS: &[&str] = &[
    "<eclipse",
    "JavaFormat",
    "POTLESS",
    "fmt-maven-plugin",
    "formatter-maven-plugin",
    "java-format",
    "javaformat",
    "potless",
    PRETTIER_JAVA,
];

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

fn switched_on(name: &str) -> Regex {
    compile(&format!(
        r"\b{name}(?:\s*\(\s*(?:true\s*)?\)|[ \t]+true\b)|<{name}>\s*true\b"
    ))
}

static OTHERS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    OTHER_JAVA
        .iter()
        .map(|(pattern, tool)| (compile(pattern), *tool))
        .collect()
});
static SPOTLESS: LazyLock<Regex> = LazyLock::new(|| compile("(?i)spotless"));
static SPOTLESS_ECLIPSE: LazyLock<Regex> = LazyLock::new(|| compile(r"\beclipse\s*\("));
static GOOGLE: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"\bgoogleJavaFormat(?:\s*[({"']|[ \t]+\w)|<googleJavaFormat\b|\bJavaFormatterOptions\.|\bfmt-maven-plugin\b"#,
    )
});
static SPOTLESS_GOOGLE: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"\bgoogleJavaFormat(?:\s*[("']|[ \t]+\w)|<googleJavaFormat\b"#));
static AOSP: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"\baosp\(\)|\bStyle\.AOSP\b|\bstyle\s*[(:=]?\s*["']AOSP["']|(?i)<style>\s*aosp\s*</style>"#,
    )
});
static OWN_STEPS: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"<(skipSortingImports|skipRemovingUnusedImports|skipReflowingLongStrings)>\s*true\s*<")
});
static OWN_SCOPE: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"<(additionalSourceDirectories|filesNamePattern|filesPathPattern|skip|skipSourceDirectory|skipTestSourceDirectory|sourceDirectory|style|testSourceDirectory)>\s*([^<\s]*)",
    )
});
static FMT_PLUGIN: LazyLock<Regex> =
    LazyLock::new(|| compile(r"<artifactId>\s*fmt-maven-plugin\s*</artifactId>"));
static GOOGLE_EXTENSION: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?:^|[\s.(])googleJavaFormat\s*$"));
static OWN_FILES: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"\b(exclude|excludes|include|includes|source)\b\s*(?:[(='\x22\[]|[+]=)")
});
static KOTLIN_SCRIPTS: LazyLock<Regex> = LazyLock::new(|| compile(r"\bkotlinGradle\b"));
static IMPORT_ORDER: LazyLock<Regex> = LazyLock::new(|| compile(r"\bimportOrder(?:File)?\b"));
static REFLOW_LONG_STRINGS: LazyLock<Regex> = LazyLock::new(|| switched_on("reflowLongStrings"));
static REORDER_IMPORTS: LazyLock<Regex> = LazyLock::new(|| switched_on("reorderImports"));
static KEEP_JAVADOC: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"\bskipJavadocFormatting\s*\(|\bformatJavadoc(?:\s*\(\s*|[ \t]+)false\b|<formatJavadoc>\s*false\b",
    )
});
static KEEP_CODE: LazyLock<Regex> =
    LazyLock::new(|| compile(r"\bcleanup(?:\s*\(\s*|[ \t]+)false\b|<cleanup>\s*false\b"));
static LINE_LENGTH: LazyLock<Regex> =
    LazyLock::new(|| compile(r"\bmaxLineLength(?:\s*\(\s*|[ \t]+)(\d+)|<maxLineLength>\s*(\d+)"));
static SHARED: LazyLock<Regex> = LazyLock::new(|| compile(r"\b(?:all|sub)projects\b"));
static ONLY_PROJECTS: LazyLock<Regex> =
    LazyLock::new(|| compile(r"^\s*(?:configure\s*)?[\s,()\[\]]*(?:(?:list|set)Of[\s,()]*)?$"));
static STAYS_IN_THE_PROJECT: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"^\s*$|\b(?:withId|withPlugin|withType|hasPlugin|afterEvaluate)\b|^\s*(?:if|else|try)\b",
    )
});
static NAMED_PROJECT: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"\bproject\s*\(\s*(?:path\s*[:=]\s*)?["']:?([^"'$]+)["']\s*\)"#));
static SPOTLESS_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"(?:^|[\s.(])spotless\s*(?:\(\s*\)|\.\s*(?:java|format)\b.*)?\s*$|\bSpotlessExtension\b|["']spotless["']\s*[,)]"#,
    )
});
static JAVA_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?:^|[\s.(])java\s*(?:\(\s*\))?\s*$|\bJavaExtension\b"));
static PROJECT_FOLDER: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"\bproject\s*\(\s*["']:?([^"'$]+)["']\s*\)\s*\.\s*projectDir\s*=[^\n"']*["'](?:\$\{?(?:rootDir|rootProject\.projectDir)\}?/)?([^"'$\n]+)["']"#,
    )
});
static KTFMT: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"\bktfmt\s*\(|<ktfmt\b|\bcom\.ncorti\.ktfmt\.gradle\b|\bplugins\.ktfmt\b")
});
static PLUGIN: LazyLock<Regex> = LazyLock::new(|| compile("(?s)<plugin>.*?</plugin>"));
static XML_COMMENT: LazyLock<Regex> = LazyLock::new(|| compile("(?s)<!--.*?-->"));
static RELATIVE_PATH: LazyLock<Regex> =
    LazyLock::new(|| compile(r"<relativePath>\s*([^<\s]+)\s*</relativePath>"));
static INCLUDED_PROJECTS: LazyLock<Regex> = LazyLock::new(|| {
    let name = r#"(?:"[^"\n]*"|'[^'\n]*')"#;
    compile(&format!(
        r"\binclude(?:\s*\(\s*|[ \t]+)({name}(?:\s*,\s*{name})*)"
    ))
});
static INCLUDED_BUILD: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"\bincludeBuild\s*\(?\s*["']([^"'$]+)["']"#));

fn is_pom(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext == "xml" || ext == "pom")
}

fn without_comments(path: &Path, text: &str) -> String {
    if is_pom(path) {
        return XML_COMMENT.replace_all(text, "").into_owned();
    }
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .flat_map(|line| [line, "\n"])
        .collect()
}

fn java_formatter(text: &str) -> Option<Java> {
    if let Some((_, tool)) = OTHERS.iter().find(|(pattern, _)| pattern.is_match(text)) {
        return Some(Java::Other(tool));
    }
    if text.contains("spotless") && SPOTLESS_ECLIPSE.is_match(text) {
        return Some(Java::Other("the Eclipse formatter"));
    }
    GOOGLE
        .is_match(text)
        .then(|| Java::GoogleJavaFormat(google_java_format(text)))
}

fn google_java_format(text: &str) -> Steps {
    let style = if AOSP.is_match(text) {
        Style::Aosp
    } else {
        Style::Google
    };
    let skipped: Vec<&str> = OWN_STEPS
        .captures_iter(text)
        .filter_map(|found| Some(found.get(1)?.as_str()))
        .collect();
    let plain = Steps {
        style,
        imports: if skipped.contains(&"skipSortingImports") {
            Imports::Kept
        } else {
            Imports::Style
        },
        remove_unused_imports: !skipped.contains(&"skipRemovingUnusedImports"),
        reflow_long_strings: !skipped.contains(&"skipReflowingLongStrings"),
        format_javadoc: !KEEP_JAVADOC.is_match(text),
        ..Steps::default()
    };
    if !SPOTLESS.is_match(text) {
        return plain;
    }
    let text = &if text.contains("<googleJavaFormat") {
        text.to_owned()
    } else {
        without_strings(text)
    };
    let Some(call) = SPOTLESS_GOOGLE.find(text) else {
        return plain;
    };
    let imports = if IMPORT_ORDER
        .find_iter(text)
        .any(|order| order.start() > call.start())
    {
        Imports::Own
    } else if style == Style::Aosp && !REORDER_IMPORTS.is_match(text) {
        Imports::Google
    } else {
        Imports::Style
    };
    Steps {
        imports,
        reflow_long_strings: REFLOW_LONG_STRINGS.is_match(text),
        cleanup: !KEEP_CODE.is_match(text),
        line_length: LINE_LENGTH
            .captures(text)
            .and_then(|found| found.get(1).or_else(|| found.get(2)))
            .and_then(|length| length.as_str().parse().ok())
            .filter(|length| *length > 0),
        ..plain
    }
}

fn java_part(path: &Path, text: &str) -> String {
    if is_pom(path) {
        java_part_of_pom(text)
    } else {
        java_part_of_script(text)
    }
}

fn is_plugin_source(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ["groovy", "java", "kt"].iter().any(|own| ext == *own))
        && path.components().any(|part| part.as_os_str() == "main")
        && text_of(path).is_ok_and(|text| text.contains("SpotlessExtension"))
}

fn is_script(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name == "pom.xml" || name.ends_with(".gradle") || name.ends_with(".gradle.kts")
        })
}

fn scripts_below(dir: &Path) -> Vec<PathBuf> {
    ignore::WalkBuilder::new(dir)
        .filter_entry(|entry| entry.file_name() != "build")
        .sort_by_file_path(Path::cmp)
        .build()
        .filter_map(Result::ok)
        .map(ignore::DirEntry::into_path)
        .filter(|path| path.is_file() && (is_script(path) || is_plugin_source(path)))
        .collect()
}

fn scripts_in(dir: &Path) -> Vec<PathBuf> {
    let mut scripts: Vec<PathBuf> = rasp_write::once_a_file_is_free(|| std::fs::read_dir(dir))
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| is_script(path) && path.is_file())
        .collect();
    scripts.sort();
    scripts
}

fn convention_scripts(dir: &Path) -> Vec<PathBuf> {
    let mut names: BTreeSet<String> = ["gradle", "buildSrc"].map(str::to_owned).into();
    for settings in ["settings.gradle", "settings.gradle.kts"] {
        let path = dir.join(settings);
        let text = text_of(&path).unwrap_or_default();
        names.extend(
            INCLUDED_BUILD
                .captures_iter(&without_comments(&path, &text))
                .filter_map(|found| Some(found.get(1)?.as_str().to_owned())),
        );
    }
    names
        .iter()
        .map(Path::new)
        .filter(|name| {
            name.components()
                .all(|part| matches!(part, Component::Normal(_)))
        })
        .map(|name| dir.join(name))
        .filter(|path| path.is_dir())
        .flat_map(|path| scripts_below(&path))
        .collect()
}

fn shared_scripts(dir: &Path) -> Vec<PathBuf> {
    let own = scripts_in(dir);
    let real: Vec<PathBuf> = own
        .iter()
        .filter_map(|script| dunce::canonicalize(script).ok())
        .collect();
    let mut scripts = convention_scripts(dir);
    for script in &own {
        let text = text_of(script).unwrap_or_default();
        for applied in applied_by(dir, &text) {
            if !scripts.contains(&applied) && !own.contains(&applied) && !real.contains(&applied) {
                scripts.push(applied);
            }
        }
    }
    scripts
}

impl Scope {
    fn new(around: &[String]) -> Self {
        let mut scope = Self::ThisProject;
        for header in around {
            let names_projects = NAMED_PROJECT.is_match(header)
                && ONLY_PROJECTS.is_match(&NAMED_PROJECT.replace_all(header, ""));
            if names_projects {
                let names = NAMED_PROJECT.captures_iter(header);
                let names = names.filter_map(|found| Some(found.get(1)?.as_str()));
                scope = Self::Projects(names.map(|name| name.replace(':', "/")).collect());
            } else if !STAYS_IN_THE_PROJECT.is_match(header) {
                scope = if header.contains("subprojects") {
                    Self::Modules
                } else {
                    Self::All
                };
            }
        }
        scope
    }

    fn of_script(text: &str) -> Self {
        if SHARED.is_match(text) {
            Self::All
        } else {
            Self::ThisProject
        }
    }
}

fn spotless_formatter(text: &str) -> Option<Java> {
    java_formatter(&format!("spotless {text}"))
}

fn extension(texts: &[&str]) -> (Option<Java>, Settings) {
    let text = texts.join("\n");
    let formatter = spotless_formatter(&text);
    let mut settings = in_extension(&text);
    if formatter.is_none() && IMPORT_ORDER.is_match(&without_strings(&text)) {
        _ = settings.unread.insert("importOrder".to_owned());
    }
    (formatter, settings)
}

fn in_spotless_block(block: &Block) -> (Option<Java>, Settings) {
    let (mut parts, around) = if JAVA_BLOCK.is_match(&block.header) {
        (vec![block.clone()], String::new())
    } else {
        blocks_where(&block.text, |header| JAVA_BLOCK.is_match(header))
    };
    let shared = in_extension(&around).unread;
    if parts.is_empty() {
        if spotless_formatter(&block.text).is_none() {
            return (None, Settings::default());
        }
        let whole = Block {
            text: block.text.clone(),
            ..Block::default()
        };
        parts.push(whole);
    }
    let (formats, java): (Vec<&Block>, Vec<&Block>) = parts
        .iter()
        .partition(|part| part.header.contains("JavaExtension"));
    let java: Vec<&str> = java.iter().map(|part| part.text.as_str()).collect();
    let mut found: Vec<(Option<Java>, Settings)> = (!java.is_empty())
        .then(|| extension(&java))
        .into_iter()
        .chain(formats.iter().map(|part| extension(&[&part.text])))
        .collect();
    if found.iter().any(|(formatter, _)| formatter.is_some()) {
        found.retain(|(formatter, _)| formatter.is_some());
    }
    let mut found = found.into_iter();
    let (formatter, mut settings) = found.next().unwrap_or_default();
    for (_, other) in found {
        settings.targets = settings.targets.zip(other.targets).map(|(mut own, more)| {
            own.extend(more);
            own
        });
        if settings.excludes != other.excludes {
            settings.excludes = Some(Vec::new());
            _ = settings.unread.insert("targetExclude".to_owned());
        }
        settings.unread.extend(other.unread);
    }
    settings.unread.extend(shared);
    (formatter, settings)
}

fn unread_by_the_plugin(pom: &str) -> BTreeSet<String> {
    let plugins = PLUGIN.find_iter(pom).map(|plugin| plugin.as_str());
    plugins
        .filter(|plugin| FMT_PLUGIN.is_match(plugin))
        .flat_map(|plugin| OWN_SCOPE.captures_iter(plugin))
        .filter_map(|found| Some((found.get(1)?.as_str(), found.get(2)?.as_str())))
        .filter(|(name, value)| match *name {
            "style" => value.contains('$'),
            "sourceDirectory" => !value.ends_with("src/main/java"),
            "testSourceDirectory" => !value.ends_with("src/test/java"),
            _ => *value != "false",
        })
        .map(|(name, _)| name.to_owned())
        .collect()
}

fn in_own_extension(script: &str) -> Settings {
    let (blocks, _) = blocks_where(script, |header| GOOGLE_EXTENSION.is_match(header));
    let names = blocks.iter().flat_map(|block| {
        let set = OWN_FILES.captures_iter(&block.text);
        set.filter_map(|found| Some(found.get(1)?.as_str().to_owned()))
    });
    Settings {
        unread: names.collect(),
        ..Settings::default()
    }
}

fn changes_in(path: &Path, text: &str) -> Vec<Change> {
    let change = |formatter: Option<Java>, settings: Settings, scope: Scope| Change {
        formatter,
        settings,
        scope,
        build: path.to_path_buf(),
        tool: if text.contains("potless") {
            "Spotless"
        } else {
            "google-java-format"
        },
    };
    if text.contains(PRETTIER_JAVA) {
        let tool = Some(Java::Other(PRETTIER_JAVA));
        return vec![change(tool, Settings::default(), Scope::of_script(text))];
    }
    let part = java_part(path, text);
    if is_pom(path) {
        let part = if part.contains("spotless") && SPOTLESS_GOOGLE.is_match(&part) {
            PLUGIN.replace_all(&part, |plugin: &Captures<'_>| {
                let plugin = plugin.get(0).map_or("", |plugin| plugin.as_str());
                let runs = ["<goal>", "<configuration>", "spotless"];
                let runs = runs.iter().any(|sign| plugin.contains(sign));
                if runs { plugin } else { "" }.to_owned()
            })
        } else {
            part.into()
        };
        let mut settings = in_pom(text);
        settings.unread.extend(unread_by_the_plugin(text));
        let formatter = java_formatter(&part);
        if formatter.is_none() && part.contains("<importOrder") {
            _ = settings.unread.insert("importOrder".to_owned());
        }
        return vec![change(formatter, settings, Scope::All)];
    }
    let (blocks, outside) = blocks_where(&part, |header| SPOTLESS_BLOCK.is_match(header));
    let elsewhere = java_formatter(&outside);
    if blocks.is_empty() || matches!(elsewhere, Some(Java::Other(_))) {
        let settings = if elsewhere.is_some() && part.contains("spotless") {
            in_extension(&part)
        } else {
            in_own_extension(&outside)
        };
        return vec![change(elsewhere, settings, Scope::of_script(text))];
    }
    let mut changes: Vec<Change> = blocks
        .iter()
        .map(|block| {
            let (formatter, settings) = in_spotless_block(block);
            change(formatter, settings, Scope::new(&block.around))
        })
        .collect();
    if changes.iter().all(|change| change.formatter.is_none())
        && let Some(first) = changes.first_mut()
    {
        first.formatter = java_formatter(&part);
    }
    changes
}

#[derive(Default)]
struct Scripts {
    changes: Vec<Change>,
    ktfmt: Option<PathBuf>,
    ktlint: BTreeMap<PathBuf, BTreeSet<String>>,
}

impl Change {
    fn passed_over(self, chosen: &[Self]) -> Option<Self> {
        let is_same = |other: &Self| {
            other.settings == self.settings
                && (self.formatter.is_none() || other.formatter == self.formatter)
        };
        if chosen.iter().any(is_same) {
            return None;
        }
        let mut names = self.settings.names();
        let is_other_step =
            |other: &Self| other.formatter.is_some() && other.formatter != self.formatter;
        if self.formatter.is_some() && chosen.iter().any(is_other_step) {
            _ = names.insert("googleJavaFormat".to_owned());
        }
        (!names.is_empty()).then(|| Self {
            formatter: None,
            settings: Settings {
                unread: names,
                ..Settings::default()
            },
            ..self
        })
    }
}

fn sets_up_ktfmt(text: &str, is_pom: bool) -> bool {
    if is_pom {
        return KTFMT.is_match(text);
    }
    let text = super::build_blocks::without_comments(text);
    let (_, text) = blocks_where(&text, |header| KOTLIN_SCRIPTS.is_match(header));
    KTFMT.is_match(&text)
}

fn read_scripts(scripts: Vec<PathBuf>) -> Scripts {
    let strongest = |changes: &[Change]| {
        changes
            .iter()
            .filter_map(|change| change.formatter.clone())
            .max()
    };
    let mut ktfmt = None;
    let mut ktlint = BTreeMap::new();
    let mut found: Vec<Vec<Change>> = Vec::new();
    let mut chosen = 0;
    for path in scripts {
        let text = match text_of(&path) {
            Ok(text) => without_comments(&path, &text),
            Err(error) => {
                note(&path, |build| {
                    format!(
                        "could not read {build}, so what it sets up for a formatter does not count: {error}"
                    )
                });
                continue;
            }
        };
        let is_pom = is_pom(&path);
        let text = if is_pom {
            with_properties(&text)
        } else {
            with_plugin_ids(&path, text)
        };
        if ktfmt.is_none() && text.contains("ktfmt") && sets_up_ktfmt(&text, is_pom) {
            ktfmt = Some(path.clone());
        }
        let unread = super::ktlint_options::unread(&text, is_pom);
        if !unread.is_empty() {
            drop(ktlint.insert(path.clone(), unread));
        }
        if !SIGNS.iter().any(|sign| text.contains(sign)) {
            continue;
        }
        let mut changes = changes_in(&path, &text);
        changes.retain(Change::sets_something);
        if changes.is_empty() {
            continue;
        }
        if found
            .get(chosen)
            .is_some_and(|known| strongest(&changes) > strongest(known))
        {
            chosen = found.len();
        }
        found.push(changes);
    }
    let mut changes = if found.is_empty() {
        Vec::new()
    } else {
        found.remove(chosen)
    };
    let others: Vec<Change> = found
        .into_iter()
        .flatten()
        .filter_map(|change| change.passed_over(&changes))
        .collect();
    changes.extend(others);
    Scripts {
        changes,
        ktfmt,
        ktlint,
    }
}

fn is_applied_by(dir: &Path, script: &Path) -> bool {
    let Some(name) = script.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    scripts_in(dir).iter().any(|path| {
        let text = text_of(path).unwrap_or_default();
        let text = super::build_blocks::without_comments(&text);
        let (_, outside) = blocks_where(&text, |header| SHARED.is_match(header));
        outside
            .lines()
            .any(|line| line.contains("apply") && line.contains(name))
    })
}

fn parent_poms(dir: &Path) -> Vec<PathBuf> {
    let mut poms = Vec::new();
    let mut pom = dir.join("pom.xml");
    while let Some(parent) = text_of(&pom).ok().and_then(|text| {
        let found = RELATIVE_PATH
            .captures(&without_comments(&pom, &text))?
            .get(1)?
            .as_str()
            .to_owned();
        let parent = pom.parent()?.join(found);
        let parent = if parent.is_dir() {
            parent.join("pom.xml")
        } else {
            parent
        };
        dunce::canonicalize(&parent).ok()
    }) {
        if poms.contains(&parent) {
            break;
        }
        poms.push(parent.clone());
        pom = parent;
    }
    poms
}

fn published_parents(pom: &Path) -> (Vec<PathBuf>, Option<(PathBuf, String)>) {
    let mut poms: Vec<PathBuf> = Vec::new();
    let mut pom = pom.to_path_buf();
    while let Some(parent) = published_parent(&pom) {
        if poms.contains(&parent.pom)
            || PLAIN_PARENTS
                .iter()
                .any(|name| parent.name.starts_with(name))
        {
            break;
        }
        if !parent.pom.is_file() {
            return (poms, Some((pom, parent.name)));
        }
        poms.push(parent.pom.clone());
        pom = parent.pom;
    }
    (poms, None)
}

fn apply(known: &mut Build, dir: &Path, change: &Change) {
    match &change.scope {
        Scope::Projects(names) => {
            for name in names {
                let project = known.projects.by_name.get(name).cloned();
                let project = project.unwrap_or_else(|| dir.join(name));
                known.of_modules.push((project, change.clone()));
            }
        }
        Scope::Modules => {
            let base = known.for_modules.take();
            known.for_modules = Some(JavaSetup::changed(base, change, None));
        }
        Scope::All => {
            let base = known.for_modules.take();
            known.for_modules = Some(JavaSetup::changed(base, change, None));
            known.java = Some(JavaSetup::changed(known.java.take(), change, None));
        }
        Scope::ThisProject => {
            known.java = Some(JavaSetup::changed(known.java.take(), change, Some(dir)));
            match known.for_modules.take() {
                Some(shared) if !shared.of_a_parent => {
                    let step = Change {
                        settings: Settings::default(),
                        ..change.clone()
                    };
                    known.for_modules = Some(if shared.formatter.is_none() {
                        JavaSetup::changed(Some(shared), &step, None)
                    } else {
                        shared
                    });
                }
                base => {
                    known.for_modules = Some(JavaSetup {
                        of_a_parent: true,
                        ..JavaSetup::changed(base, change, Some(dir))
                    });
                }
            }
        }
    }
}

fn by_prettier(dir: &Path) -> Option<Change> {
    let mut setups = PRETTIER_SETUPS.iter().map(|name| dir.join(name));
    let build = setups.find(|path| text_of(path).is_ok_and(|text| text.contains(PRETTIER_JAVA)))?;
    Some(Change {
        formatter: Some(Java::Other(PRETTIER_JAVA)),
        settings: Settings::default(),
        scope: Scope::All,
        build,
        tool: PRETTIER_JAVA,
    })
}

fn build_below(known: &mut Build, dir: &Path) {
    let is_anchored = ANCHORS.iter().any(|name| dir.join(name).is_file());
    let own = |(project, _): &(PathBuf, Change)| project == dir;
    if is_anchored || known.projects.folders.contains(dir) || known.of_modules.iter().any(own) {
        known.java.clone_from(&known.for_modules);
        known.project = Some(dir.to_path_buf());
    }
    for (_, change) in known.of_modules.extract_if(.., |entry| own(entry)) {
        let base = known.java.take();
        known.java = Some(JavaSetup::changed(base, &change, Some(dir)));
    }
    if !is_anchored {
        return;
    }
    let projects = included_projects(dir);
    if !projects.folders.is_empty() {
        known.projects = Arc::new(projects);
    }
    let mut conventions = read_scripts(shared_scripts(dir));
    for change in &mut conventions.changes {
        if change.scope != Scope::ThisProject || !is_applied_by(dir, &change.build) {
            change.scope = Scope::All;
        }
    }
    let mut parents = parent_poms(dir);
    let top = parents.last().cloned();
    let (published, unread) = published_parents(&top.unwrap_or_else(|| dir.join("pom.xml")));
    parents.extend(published);
    known.unread_parent = unread.or_else(|| known.unread_parent.take());
    let own = read_scripts(scripts_in(dir));
    let mut all: Vec<Scripts> = parents
        .into_iter()
        .rev()
        .map(|pom| read_scripts(vec![pom]))
        .collect();
    all.extend([conventions, own]);
    let mut has_modules = false;
    for scripts in all {
        known.ktfmt = scripts.ktfmt.or_else(|| known.ktfmt.take());
        known.ktlint.extend(scripts.ktlint);
        for change in scripts.changes {
            has_modules |= change.scope == Scope::Modules;
            apply(known, dir, &change);
        }
    }
    if has_modules && known.java.is_none() {
        known.java.clone_from(&known.for_modules);
    }
    let has_formatter = known
        .java
        .as_ref()
        .is_some_and(|java| java.formatter.is_some());
    if let Some(change) = (!has_formatter).then(|| by_prettier(dir)).flatten() {
        apply(known, dir, &change);
    }
}

fn build_of(dir: &Path) -> Build {
    static BUILDS: LazyLock<Mutex<HashMap<PathBuf, Build>>> = LazyLock::new(Mutex::default);
    let mut builds = BUILDS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut below = Vec::new();
    let mut known = Build::default();
    for dir in dir.ancestors() {
        if let Some(build) = builds.get(dir) {
            known = build.clone();
            break;
        }
        below.push(dir);
        if dir.join(".git").exists() {
            break;
        }
    }
    for dir in below.into_iter().rev() {
        build_below(&mut known, dir);
        drop(builds.insert(dir.to_path_buf(), known.clone()));
    }
    known
}

static NOTES: LazyLock<Mutex<BTreeMap<String, BTreeSet<String>>>> = LazyLock::new(Mutex::default);

const BUILD: &str = "{build}";

pub(super) fn and_more(names: &BTreeSet<String>) -> String {
    let first = names.first().map_or("", String::as_str);
    match names.len() {
        0 | 1 => first.to_owned(),
        all => format!("{first} (and {} more)", all - 1),
    }
}

pub(crate) fn take_notes() -> BTreeSet<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
        .into_iter()
        .map(|(message, builds)| message.replace(BUILD, &and_more(&builds)))
        .collect()
}

fn note(build: &Path, message: impl Fn(&str) -> String) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let build = crate::engine::relative(&cwd, dunce::simplified(build));
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(message(BUILD))
        .or_default()
        .insert(build);
}

fn shown(config: &Path, file: &Path) -> String {
    let config = dunce::simplified(config);
    std::path::absolute(file)
        .ok()
        .and_then(|file| {
            file.ancestors()
                .find(|dir| dir.join(".git").exists())
                .map(|project| crate::engine::relative(project, config))
        })
        .unwrap_or_else(|| crate::slash::path(config))
}

pub(super) fn formatted_by(tool: &str, config: &Path, file: &Path, how: &str) -> LeftAlone {
    let config = shown(config, file);
    LeftAlone::new(format!(
        "{}{tool}, which {config} sets up ({how})",
        crate::skipped::OWNED
    ))
}

fn folder(path: &Path) -> Option<PathBuf> {
    Some(std::path::absolute(path).ok()?.parent()?.to_path_buf())
}

pub(super) fn java_steps(path: &Path, configured: bool, sorts: bool) -> Result<Steps, LeftAlone> {
    let build = folder(path).map_or_else(Build::default, |dir| build_of(&dir));
    if let Some((pom, parent)) = &build.unread_parent
        && !configured
        && build
            .java
            .as_ref()
            .is_none_or(|java| java.formatter.is_none())
    {
        note(pom, |pom| {
            format!(
                "did not find {parent}, the parent of {pom}, in the local Maven repository, so a formatter that it sets up is not followed; set `style` in `[fmt.java]` to choose"
            )
        });
    }
    let Some(setup) = build.java else {
        return Ok(Steps::default());
    };
    if let Some(build) = setup.leaves_out(path, build.project.as_deref()) {
        return Err(LeftAlone::new(format!(
            "{}{}",
            crate::skipped::SPOTLESS_EXCLUDES,
            shown(build, path)
        )));
    }
    if let Some(build) = setup.is_outside(path) {
        return Err(LeftAlone::new(format!(
            "{}{}",
            crate::skipped::SPOTLESS_LACKS,
            shown(build, path)
        )));
    }
    let build = setup.build;
    let formatter = setup.formatter;
    match formatter.unwrap_or_else(|| Java::GoogleJavaFormat(Steps::default())) {
        Java::GoogleJavaFormat(mut steps) => {
            steps.fences = setup.fences;
            let has_crlf = std::cell::LazyCell::new(|| {
                rasp_write::read(path)
                    .is_ok_and(|text| memchr::memmem::find(&text, b"\r\n").is_some())
            });
            for ((build, tool), names) in &setup.unread {
                let mut names = names.clone();
                names.retain(|name| {
                    matters(name, || *has_crlf) && !(sorts && name == "importOrder")
                });
                if names.is_empty() {
                    continue;
                }
                note(build, |build| {
                    format!(
                        "did not follow {} that {build} sets for {tool}",
                        listed(&names)
                    )
                });
            }
            if steps.imports == Imports::Own && !sorts {
                note(&build, |build| {
                    format!(
                        "left the order of the Java imports that {build} sorts with importOrder as it is; set `sort_imports` in `[fmt.java]` to choose"
                    )
                });
            }
            Ok(steps)
        }
        Java::Other(_) if configured => Ok(Steps::default()),
        Java::Other(tool) => Err(formatted_by(
            tool,
            &build,
            path,
            "set `style` in `[fmt.java]` to use a google-java-format style",
        )),
    }
}

impl Change {
    fn sets_something(&self) -> bool {
        self.formatter.is_some() || self.settings != Settings::default()
    }
}

impl JavaSetup {
    fn changed(base: Option<Self>, change: &Change, folder: Option<&Path>) -> Self {
        let has_step = change.formatter.is_some();
        let mut setup = base
            .filter(|base| !(base.of_a_parent && has_step))
            .unwrap_or_default();
        let settings = &change.settings;
        let located = |patterns: &Vec<String>| Globs {
            patterns: patterns.clone(),
            build: change.build.clone(),
            folder: folder.map(Path::to_path_buf),
        };
        if has_step || setup.formatter.is_none() {
            setup.build.clone_from(&change.build);
        }
        if has_step {
            setup.formatter.clone_from(&change.formatter);
        }
        if let Some(fences) = &settings.fences {
            setup.fences.clone_from(fences);
        }
        setup.targets = settings.targets.as_ref().map(located).or(setup.targets);
        setup.excludes = settings.excludes.as_ref().map(located).or(setup.excludes);
        if !settings.unread.is_empty() {
            let build = (change.build.clone(), change.tool);
            setup
                .unread
                .entry(build)
                .or_default()
                .extend(settings.unread.clone());
        }
        setup
    }

    fn leaves_out(&self, path: &Path, project: Option<&Path>) -> Option<&Path> {
        let excludes = self.excludes.as_ref()?;
        if excludes.patterns.is_empty() {
            return None;
        }
        let path = std::path::absolute(path).ok()?;
        let folder = excludes.folder.as_deref();
        let folder = folder.filter(|dir| path.starts_with(dir));
        let folder = folder.or(project).or_else(|| excludes.build.parent())?;
        matches_below(&excludes.patterns, folder, &path).then_some(excludes.build.as_path())
    }

    fn is_outside(&self, path: &Path) -> Option<&Path> {
        let targets = self
            .targets
            .as_ref()
            .filter(|found| !found.patterns.is_empty())?;
        let path = std::path::absolute(path).ok()?;
        let top = targets.folder.as_deref().or_else(|| targets.build.parent());
        let top = top.filter(|dir| path.starts_with(dir));
        for dir in path.ancestors().skip(1) {
            if matches_below(&targets.patterns, dir, &path) {
                return None;
            }
            if top.map_or_else(|| dir.join(".git").exists(), |top| top == dir) {
                break;
            }
        }
        Some(&targets.build)
    }
}

pub(super) struct Modules {
    pub(super) folders: HashSet<PathBuf>,
    pub(super) are_all_known: bool,
}

pub(super) fn modules(root: &Path) -> Modules {
    static UNKNOWN: LazyLock<Regex> = LazyLock::new(|| {
        compile(
            r"\binclude(?:Flat)?(?:\s*\(|[ \t]+[\w\s\x22'$\[:]|[\x22'])|[&:]include\b|\binclude(?:Module|Project|Subproject)s?\s*\(\s*[^)\s,]+\s*\)|\bapply\b[^\n]*\bfrom\b|\beachDir\w*|\bfileTree\b",
        )
    });
    let is_unclear = |name: &&str| {
        text_of(&root.join(name)).is_ok_and(|text| {
            let text = super::build_blocks::without_comments(&text);
            let rest = INCLUDED_PROJECTS.replace_all(&text, |found: &Captures<'_>| {
                let names = found.get(0).map_or("", |names| names.as_str());
                if names.contains('$') {
                    names.to_owned()
                } else {
                    String::new()
                }
            });
            UNKNOWN.is_match(&rest)
        })
    };
    Modules {
        folders: included_projects(root).folders.into_iter().collect(),
        are_all_known: !["settings.gradle", "settings.gradle.kts"]
            .iter()
            .any(is_unclear),
    }
}

fn included_projects(root: &Path) -> Projects {
    let mut projects = Projects::default();
    for name in ["settings.gradle", "settings.gradle.kts"] {
        let Ok(text) = text_of(&root.join(name)) else {
            continue;
        };
        let text = super::build_blocks::without_comments(&text);
        for names in INCLUDED_PROJECTS.captures_iter(&text) {
            let names = names.get(1).map_or("", |names| names.as_str());
            for name in names.split(['"', '\'']).skip(1).step_by(2) {
                let name = name.trim_start_matches(':').replace(':', "/");
                for name in Path::new(&name).ancestors() {
                    let folder = root.join(name);
                    if let Some(name) = name.to_str().filter(|name| !name.is_empty()) {
                        _ = projects.by_name.entry(name.to_owned()).or_insert(folder);
                    }
                }
            }
        }
        for found in PROJECT_FOLDER.captures_iter(&text) {
            if let (Some(name), Some(folder)) = (found.get(1), found.get(2)) {
                let name = name.as_str().replace(':', "/");
                drop(projects.by_name.insert(name, root.join(folder.as_str())));
            }
        }
    }
    projects.folders = projects.by_name.values().cloned().collect();
    projects
}

pub(super) fn java_setup(path: &Path) -> Option<String> {
    let build = build_of(&folder(path)?);
    Some(format!("{:?} {:?}", build.java?, build.project))
}

fn ktlint_line(build: &str, names: &BTreeSet<String>) -> String {
    format!(
        "did not follow {} that {build} sets for ktlint, which reads .editorconfig only",
        listed(names)
    )
}

pub(super) fn unread_by_ktlint(root: &Path, dirs: &BTreeSet<&Path>) -> Vec<String> {
    let mut lines: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (build, names) in dirs.iter().flat_map(|dir| build_of(dir).ktlint) {
        let build = crate::engine::relative(root, &build);
        _ = lines
            .entry(ktlint_line(BUILD, &names))
            .or_default()
            .insert(build);
    }
    lines
        .into_iter()
        .map(|(line, builds)| line.replace(BUILD, &and_more(&builds)))
        .collect()
}

fn sets_up_ktlint(dir: &Path) -> bool {
    dir.ancestors().any(|dir| {
        rasp_write::read_to_string(&dir.join(".editorconfig")).is_ok_and(|text| {
            text.lines()
                .any(|line| line.trim_start().starts_with("ktlint"))
        })
    })
}

pub(crate) fn kotlin_by_ktlint(path: &Path) -> Result<(), LeftAlone> {
    let Some(dir) = folder(path) else {
        return Ok(());
    };
    let build = build_of(&dir);
    for (build, names) in &build.ktlint {
        note(build, |build| ktlint_line(build, names));
    }
    let Some(build) = build.ktfmt else {
        return Ok(());
    };
    if sets_up_ktlint(&dir) {
        return Ok(());
    }
    Err(formatted_by(
        "ktfmt",
        &build,
        path,
        "set `ktlint_code_style` in .editorconfig to use ktlint",
    ))
}

pub(crate) fn identity(files: &[PathBuf], treatment: impl Fn(&Path) -> String) -> String {
    let folders: HashMap<Option<&Path>, &PathBuf> =
        files.iter().map(|file| (file.parent(), file)).collect();
    let treated: BTreeSet<(Option<&Path>, String)> = folders
        .into_iter()
        .map(|(folder, file)| (folder, treatment(file)))
        .collect();
    format!("{treated:?}")
}

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn a_script_applied_beside_the_build_is_read_once_below_a_link() {
        let folder = tempfile::tempdir().unwrap();
        let real = folder.path().join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("build.gradle"), "apply from: 'format.gradle'\n").unwrap();
        std::fs::write(real.join("format.gradle"), "spotless { }\n").unwrap();
        let link = folder.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(super::scripts_in(&link).len(), 2);
        assert_eq!(super::shared_scripts(&link).len(), 0);
    }
}
