use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use regex::{Captures, Regex};

use super::build_blocks::{
    Block, blocks_where, java_part_of_pom, java_part_of_script, without_strings,
};
use super::build_scripts::{applied_by, with_plugin_ids, with_properties};
use super::java::{Imports, Steps, Style};
use super::plugin_pom::published_parent;
use super::spotless::{Fence, Settings, in_extension, in_pom, listed, matches_below, matters};
use super::spotless_ktlint::{CODE_STYLE, KTFMT, OTHERS as OTHER_KOTLIN, OVERRIDE};
use crate::fmt::LeftAlone;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Java {
    GoogleJavaFormat(Steps),
    Other(&'static str),
}

#[derive(Debug, Clone, Default)]
struct Setup {
    formatter: Option<Java>,
    build: PathBuf,
    of_a_parent: bool,
    fences: Vec<Fence>,
    targets: Option<Globs>,
    excludes: Option<Globs>,
    overrides: Vec<(String, String)>,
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
struct Lane {
    own: Option<Setup>,
    for_modules: Option<Setup>,
    of_modules: Vec<(PathBuf, Change)>,
}

#[derive(Debug, Clone, Default)]
struct Build {
    java: Lane,
    kotlin: Lane,
    kotlin_scripts: Lane,
    root: Option<PathBuf>,
    project: Option<PathBuf>,
    projects: Arc<Projects>,
    ktfmt: Option<PathBuf>,
    ktlint: BTreeMap<PathBuf, BTreeSet<String>>,
    unread_parent: Option<(PathBuf, String)>,
    unread_script: Option<PathBuf>,
}

#[derive(Debug, Default)]
struct Projects {
    folders: HashSet<PathBuf>,
    by_name: HashMap<String, PathBuf>,
}

const SETTINGS: &[&str] = &["settings.gradle", "settings.gradle.kts"];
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

const STEPS_OF_OTHERS: &[(&str, &str)] = &[
    ("clangFormat", "clang-format"),
    ("idea", "the formatter of IntelliJ IDEA"),
    ("prettier", "Prettier"),
    ("princeOfSpace", "prince-of-space"),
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
static KTFMT_SETUP: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"\bktfmt\s*\(|\bktfmt[ \t]+["']|<ktfmt\b|\bcom\.ncorti\.ktfmt\.gradle\b|\bplugins\.ktfmt\b|\bktfmt\.cli\.Main\b"#,
    )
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
        && rasp_write::own_text(path).is_some_and(|text| {
            text.contains("SpotlessExtension") || text.contains("ktfmt.cli.Main")
        })
}

fn is_script(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name == "pom.xml" || name.ends_with(".gradle") || name.ends_with(".gradle.kts")
        })
}

fn scripts_below(dir: &Path) -> Vec<PathBuf> {
    let mut walk = rasp_grep::ignore::WalkBuilder::new(dir);
    _ = walk
        .filter_entry(|entry| entry.file_name() != "build")
        .sort_by_file_name(Ord::cmp);
    walk.own()
        .into_iter()
        .map(rasp_grep::ignore::DirEntry::into_path)
        .filter(|path| rasp_write::is_file(path) && (is_script(path) || is_plugin_source(path)))
        .collect()
}

fn scripts_in(dir: &Path) -> Vec<PathBuf> {
    let mut scripts: Vec<PathBuf> = rasp_write::own_folder(dir)
        .iter()
        .map(std::fs::DirEntry::path)
        .filter(|path| is_script(path) && rasp_write::is_file(path))
        .collect();
    scripts.sort();
    scripts
}

fn convention_scripts(dir: &Path) -> Vec<PathBuf> {
    let mut names: BTreeSet<String> = ["gradle", "buildSrc"].map(str::to_owned).into();
    for settings in ["settings.gradle", "settings.gradle.kts"] {
        let path = dir.join(settings);
        let text = rasp_write::own_text(&path).unwrap_or_default();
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
        .filter_map(|script| crate::canonical::simple(script).ok())
        .collect();
    let mut scripts = convention_scripts(dir);
    for script in &own {
        let text = rasp_write::own_text(script).unwrap_or_default();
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
    java: Vec<Change>,
    kotlin: Vec<Change>,
    gradle_files: Vec<Change>,
    ktfmt: Option<PathBuf>,
    ktlint: BTreeMap<PathBuf, BTreeSet<String>>,
    unread_script: Option<PathBuf>,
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
        return KTFMT_SETUP.is_match(text);
    }
    let text = super::build_blocks::without_comments(text);
    let (_, text) = blocks_where(&text, |header| KOTLIN_SCRIPTS.is_match(header));
    KTFMT_SETUP.is_match(&text)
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
    let mut kotlin = Vec::new();
    let mut gradle_files = Vec::new();
    let mut found: Vec<Vec<Change>> = Vec::new();
    let mut chosen = 0;
    let mut unread_script = None;
    for path in scripts {
        let Some(text) = rasp_write::own_text(&path) else {
            if rasp_write::exists(&path) {
                unread_script = Some(path);
            }
            continue;
        };
        let text = without_comments(&path, &text);
        let is_pom = is_pom(&path);
        let text = if is_pom {
            with_properties(&text)
        } else {
            with_plugin_ids(&path, text)
        };
        if ktfmt.is_none() && text.contains("ktfmt") && sets_up_ktfmt(&text, is_pom) {
            ktfmt = Some(path.clone());
        }
        let unread = super::ktlint_options::unread(&path, &text, is_pom);
        if !unread.is_empty() {
            drop(ktlint.insert(path.clone(), unread));
        }
        for step in super::spotless_ktlint::steps(&path, &text, is_pom) {
            let lane = if step.is_for_scripts {
                &mut gradle_files
            } else {
                &mut kotlin
            };
            lane.push(Change {
                formatter: Some(Java::Other(step.tool)),
                settings: step.settings,
                scope: Scope::new(&step.around),
                build: path.clone(),
                tool: "Spotless",
            });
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
        java: changes,
        kotlin,
        gradle_files,
        ktfmt,
        ktlint,
        unread_script,
    }
}

fn is_applied_by(dir: &Path, script: &Path) -> bool {
    let Some(name) = script.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    scripts_in(dir).iter().any(|path| {
        let text = rasp_write::own_text(path).unwrap_or_default();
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
    while let Some(parent) = rasp_write::own_text(&pom).and_then(|text| {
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
        crate::canonical::simple(&parent).ok()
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
        if !rasp_write::is_file(&parent.pom) {
            return (poms, Some((pom, parent.name)));
        }
        poms.push(parent.pom.clone());
        pom = parent.pom;
    }
    (poms, None)
}

impl Lane {
    fn names(&self, dir: &Path) -> bool {
        self.of_modules.iter().any(|(project, _)| project == dir)
    }

    fn enter(&mut self, dir: &Path) {
        for (_, change) in self
            .of_modules
            .extract_if(.., |(project, _)| project == dir)
        {
            let base = self.own.take();
            self.own = Some(Setup::changed(base, &change, Some(dir)));
        }
    }

    fn follow(&mut self, projects: &Projects, dir: &Path, changes: &[Change]) {
        for change in changes {
            self.apply(projects, dir, change);
        }
        if self.own.is_none() && changes.iter().any(|change| change.scope == Scope::Modules) {
            self.own.clone_from(&self.for_modules);
        }
    }

    fn apply(&mut self, projects: &Projects, dir: &Path, change: &Change) {
        match &change.scope {
            Scope::Projects(names) => {
                for name in names {
                    let project = projects.by_name.get(name).cloned();
                    let project = project.unwrap_or_else(|| dir.join(name));
                    self.of_modules.push((project, change.clone()));
                }
            }
            Scope::Modules => {
                let base = self.for_modules.take();
                self.for_modules = Some(Setup::changed(base, change, None));
            }
            Scope::All => {
                let base = self.for_modules.take();
                self.for_modules = Some(Setup::changed(base, change, None));
                self.own = Some(Setup::changed(self.own.take(), change, None));
            }
            Scope::ThisProject => {
                self.own = Some(Setup::changed(self.own.take(), change, Some(dir)));
                match self.for_modules.take() {
                    Some(shared) if !shared.of_a_parent => {
                        let step = Change {
                            settings: Settings::default(),
                            ..change.clone()
                        };
                        self.for_modules = Some(if shared.formatter.is_none() {
                            Setup::changed(Some(shared), &step, None)
                        } else {
                            shared
                        });
                    }
                    base => {
                        self.for_modules = Some(Setup {
                            of_a_parent: true,
                            ..Setup::changed(base, change, Some(dir))
                        });
                    }
                }
            }
        }
    }
}

fn by_prettier(dir: &Path) -> Option<Change> {
    let mut setups = PRETTIER_SETUPS.iter().map(|name| dir.join(name));
    let build = setups
        .find(|path| rasp_write::own_text(path).is_some_and(|text| text.contains(PRETTIER_JAVA)))?;
    Some(Change {
        formatter: Some(Java::Other(PRETTIER_JAVA)),
        settings: Settings::default(),
        scope: Scope::All,
        build,
        tool: PRETTIER_JAVA,
    })
}

fn shared_with_all(dir: &Path, changes: &mut [Change]) {
    for change in changes {
        if change.scope != Scope::ThisProject || !is_applied_by(dir, &change.build) {
            change.scope = Scope::All;
        }
    }
}

fn together(changes: Vec<Change>) -> Vec<Change> {
    let (shared, mut own): (Vec<_>, Vec<_>) = changes
        .into_iter()
        .partition(|change| change.scope == Scope::All);
    let settings = shared.iter().map(|change| change.settings.clone());
    let settings = super::spotless_ktlint::merged(settings);
    if let Some(first) = shared.into_iter().next() {
        own.insert(0, Change { settings, ..first });
    }
    own
}

fn ktfmt_of_kempt(dir: &Path) -> Option<PathBuf> {
    let path = dir.join(".kempt.toml");
    let config: toml::Table = toml::from_str(&rasp_write::own_text(&path)?).ok()?;
    config.contains_key(KTFMT).then_some(path)
}

fn build_below(known: &mut Build, dir: &Path) {
    known.ktfmt = ktfmt_of_kempt(dir).or_else(|| known.ktfmt.take());
    let is_anchored = ANCHORS
        .iter()
        .any(|name| rasp_write::is_there(&dir.join(name)));
    let projects = Arc::clone(&known.projects);
    let mut lanes = [
        &mut known.java,
        &mut known.kotlin,
        &mut known.kotlin_scripts,
    ];
    if is_anchored || projects.folders.contains(dir) || lanes.iter().any(|lane| lane.names(dir)) {
        for lane in &mut lanes {
            lane.own.clone_from(&lane.for_modules);
        }
        known.project = Some(dir.to_path_buf());
    }
    for lane in lanes {
        lane.enter(dir);
    }
    if !is_anchored {
        if dir.join(".git").exists() {
            known.follow_prettier(dir);
        }
        return;
    }
    if known.root.is_none()
        || SETTINGS
            .iter()
            .any(|name| rasp_write::is_there(&dir.join(name)))
    {
        known.root = Some(dir.to_path_buf());
    }
    let projects = included_projects(dir);
    if !projects.folders.is_empty() {
        known.projects = Arc::new(projects);
    }
    let mut conventions = read_scripts(shared_scripts(dir));
    shared_with_all(dir, &mut conventions.java);
    for changes in [&mut conventions.kotlin, &mut conventions.gradle_files] {
        shared_with_all(dir, changes);
        *changes = together(std::mem::take(changes));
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
    let mut found = Scripts::default();
    for scripts in all {
        known.ktfmt = scripts.ktfmt.or_else(|| known.ktfmt.take());
        known.unread_script = scripts.unread_script.or_else(|| known.unread_script.take());
        known.ktlint.extend(scripts.ktlint);
        found.java.extend(scripts.java);
        found.kotlin.extend(scripts.kotlin);
        found.gradle_files.extend(scripts.gradle_files);
    }
    known.java.follow(&known.projects, dir, &found.java);
    known.kotlin.follow(&known.projects, dir, &found.kotlin);
    known
        .kotlin_scripts
        .follow(&known.projects, dir, &found.gradle_files);
    known.follow_prettier(dir);
}

impl Build {
    fn follow_prettier(&mut self, dir: &Path) {
        let is_set = |setup: &Setup| setup.formatter.is_some();
        if !self.java.own.as_ref().is_some_and(is_set)
            && let Some(change) = by_prettier(dir)
        {
            self.java.apply(&self.projects, dir, &change);
        }
    }
}

static BUILDS: LazyLock<Mutex<HashMap<PathBuf, Arc<Build>>>> = LazyLock::new(Mutex::default);

fn build_of(dir: &Path) -> Arc<Build> {
    let mut builds = BUILDS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut below = Vec::new();
    let mut known = Arc::new(Build::default());
    for dir in dir.ancestors() {
        if let Some(build) = builds.get(dir) {
            known = Arc::clone(build);
            break;
        }
        below.push(dir);
        if dir.join(".git").exists() {
            break;
        }
    }
    for dir in below.into_iter().rev() {
        build_below(Arc::make_mut(&mut known), dir);
        drop(builds.insert(dir.to_path_buf(), Arc::clone(&known)));
    }
    known
}

pub(crate) fn forget_builds() {
    let mut builds = BUILDS.lock().unwrap_or_else(PoisonError::into_inner);
    builds.clear();
}

pub(super) fn unread_config(path: &Path) -> LeftAlone {
    LeftAlone::new(format!(
        "{} cannot be read, and it may say how to format this file",
        crate::slash::path(dunce::simplified(path))
    ))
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
    let build = folder(path).map_or_default(|dir| build_of(&dir));
    let own = build.java.own.as_ref();
    if !configured && own.is_none_or(|java| java.formatter.is_none()) {
        build.note_unread_parent("set `style` in `[fmt.java]` to choose");
    }
    if !configured && own.is_none_or(|java| java.formatter.is_none()) {
        build.is_known()?;
    }
    let Some(setup) = own.cloned() else {
        return Ok(Steps::default());
    };
    setup.covers(path, build.project.as_deref())?;
    let build = setup.build;
    let formatter = setup.formatter.or_else(|| {
        let mut names = setup.unread.values().flatten();
        names.find_map(|name| {
            let (_, tool) = STEPS_OF_OTHERS.iter().find(|(step, _)| step == name)?;
            Some(Java::Other(tool))
        })
    });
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

impl Setup {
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
        if let Some(overrides) = &settings.overrides {
            setup.overrides.clone_from(overrides);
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

    fn covers(&self, path: &Path, project: Option<&Path>) -> Result<(), LeftAlone> {
        let (reason, build) = if let Some(build) = self.leaves_out(path, project) {
            (crate::skipped::SPOTLESS_EXCLUDES, build)
        } else if let Some(build) = self.is_outside(path) {
            (crate::skipped::SPOTLESS_LACKS, build)
        } else {
            return Ok(());
        };
        Err(LeftAlone::new(format!("{reason}{}", shown(build, path))))
    }

    fn uses(&self, tool: &str) -> bool {
        matches!(&self.formatter, Some(Java::Other(used)) if *used == tool)
    }

    fn unread_overrides(&self) -> Option<&Path> {
        let unread = |names: &BTreeSet<String>| names.contains(OVERRIDE);
        let mut builds = self.unread.iter().filter(|(_, names)| unread(names));
        builds.next().map(|((build, _), _)| build.as_path())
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
        rasp_write::own_text(&root.join(name)).is_some_and(|text| {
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
    for name in SETTINGS {
        let Some(text) = rasp_write::own_text(&root.join(name)) else {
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
    Some(format!(
        "{:?} {:?}",
        build.java.own.as_ref()?,
        build.project
    ))
}

fn ktlint_line(build: &str, names: &BTreeSet<String>) -> String {
    format!(
        "did not follow {} that {build} sets for ktlint, which reads .editorconfig only",
        listed(names)
    )
}

pub(super) fn unread_by_ktlint(root: &Path, dirs: &BTreeSet<&Path>) -> Vec<String> {
    let mut lines: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (build, names) in dirs.iter().flat_map(|dir| build_of(dir).ktlint.clone()) {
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
        rasp_write::own_text(&dir.join(".editorconfig")).is_some_and(|text| {
            text.lines()
                .any(|line| line.trim_start().starts_with("ktlint"))
        })
    })
}

impl Build {
    fn is_known(&self) -> Result<(), LeftAlone> {
        self.unread_script
            .as_deref()
            .map_or(Ok(()), |script| Err(unread_config(script)))
    }

    fn note_unread_parent(&self, way_out: &str) {
        let Some((pom, parent)) = &self.unread_parent else {
            return;
        };
        note(pom, |pom| {
            format!(
                "did not find {parent}, the parent of {pom}, in the local Maven repository, so a formatter that it sets up is not followed; {way_out}"
            )
        });
    }

    fn kotlin(&self, path: &Path) -> Option<&Setup> {
        let is_script = path.extension().is_some_and(|ext| ext == "kts");
        let scripts = self.kotlin_scripts.own.as_ref().filter(|_| is_script);
        scripts.or(self.kotlin.own.as_ref())
    }

    fn other_kotlin(&self, path: &Path) -> Option<(&'static str, &Path)> {
        if let Some(build) = self.ktfmt_of(path) {
            return Some((KTFMT, build));
        }
        let setup = self.kotlin(path)?;
        let mut others = OTHER_KOTLIN.iter().filter(|tool| setup.uses(tool));
        others.next().map(|tool| (*tool, setup.build.as_path()))
    }

    fn ktfmt_of(&self, path: &Path) -> Option<&Path> {
        let is_script = path.extension().is_some_and(|ext| ext == "kts");
        let scripts = self.kotlin_scripts.own.as_ref().filter(|_| is_script);
        scripts.map_or(self.ktfmt.as_deref(), |setup| {
            setup.uses(KTFMT).then_some(&setup.build)
        })
    }
}

fn sets_code_style(dir: &Path) -> bool {
    rasp_write::own_text(&dir.join(".editorconfig")).is_some_and(|text| {
        text.lines()
            .map(str::trim_start)
            .skip_while(|line| !line.starts_with('['))
            .filter_map(|line| line.split(['=', ':']).next())
            .any(|name| name.trim_end().eq_ignore_ascii_case(CODE_STYLE))
    })
}

pub(crate) type Overrides = Vec<(String, String)>;

pub(super) fn ktlint_overrides(path: &Path) -> Overrides {
    let build = folder(path).map_or_default(|dir| build_of(&dir));
    let mut overrides = build
        .kotlin(path)
        .map_or_default(|setup| setup.overrides.clone());
    let has_style = |overrides: &Overrides| overrides.iter().any(|(name, _)| name == CODE_STYLE);
    if !overrides.is_empty()
        && !has_style(&overrides)
        && !build.root.as_deref().is_some_and(sets_code_style)
    {
        overrides.push((CODE_STYLE.to_owned(), "intellij_idea".to_owned()));
    }
    overrides
}

pub(crate) fn kotlin_setup(path: &Path) -> String {
    let Some(dir) = folder(path) else {
        return String::new();
    };
    let build = build_of(&dir);
    format!(
        "{:?} {:?} {:?} {:?} {:?} {}",
        ktlint_overrides(path),
        build.kotlin.own,
        build.kotlin_scripts.own,
        build.project,
        build.ktfmt,
        sets_up_ktlint(&dir)
    )
}

pub(crate) fn kotlin_by_ktlint(path: &Path) -> Result<(), LeftAlone> {
    let Some(dir) = folder(path) else {
        return Ok(());
    };
    let build = build_of(&dir);
    for (build, names) in &build.ktlint {
        note(build, |build| ktlint_line(build, names));
    }
    if let Some((tool, build)) = build.other_kotlin(path)
        && !sets_up_ktlint(&dir)
    {
        return Err(formatted_by(
            tool,
            build,
            path,
            "set `ktlint_code_style` in .editorconfig to use ktlint",
        ));
    }
    let Some(setup) = build.kotlin(path) else {
        if !sets_up_ktlint(&dir) {
            build.note_unread_parent("set `ktlint_code_style` in .editorconfig to choose");
        }
        return build.is_known();
    };
    setup.covers(path, build.project.as_deref())?;
    match setup.unread_overrides() {
        Some(build) if !sets_up_ktlint(&dir) => Err(LeftAlone::new(format!(
            "{}Spotless, which gives ktlint an `{OVERRIDE}` in {} that rasp cannot read (set `ktlint_code_style` in .editorconfig to format without it)",
            crate::skipped::OWNED,
            shown(build, path)
        ))),
        _ => Ok(()),
    }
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
    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn a_file_is_left_alone_when_its_build_cannot_be_read() {
        for (build, source) in [("pom.xml", "A.java"), ("build.gradle.kts", "A.kt")] {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(dir.path().join(".git")).unwrap();
            let build = dir.path().join(build);
            std::fs::write(&build, "").unwrap();
            std::fs::set_permissions(&build, std::fs::Permissions::from_mode(0o000)).unwrap();
            if std::fs::File::open(&build).is_ok() {
                return;
            }
            let source = dir.path().join(source);
            let left = if source.extension().is_some_and(|ext| ext == "kt") {
                super::kotlin_by_ktlint(&source)
            } else {
                super::java_steps(&source, false, false).map(|_| ())
            };
            let reason = left.unwrap_err().to_string();
            assert!(reason.contains("cannot be read"), "{reason}");
        }
    }
}
