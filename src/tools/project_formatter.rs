use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use regex::Regex;

use super::build_blocks::{java_part_of_pom, java_part_of_script};
use super::java::{Imports, Steps, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Java {
    GoogleJavaFormat(Steps),
    Other(&'static str),
}

#[derive(Debug, Clone, Default)]
struct Build {
    java: Option<(Java, PathBuf)>,
    ktfmt: Option<PathBuf>,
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
        r"<eclipse>|<artifactId>\s*formatter-maven-plugin\s*<",
        "the Eclipse formatter",
    ),
];

const PRETTIER_JAVA: &str = "prettier-plugin-java";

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
static KTFMT: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"\bktfmt\s*\(|<ktfmt\b|\bcom\.ncorti\.ktfmt\.gradle\b|\bplugins\.ktfmt\b")
});
static XML_COMMENT: LazyLock<Regex> = LazyLock::new(|| compile("(?s)<!--.*?-->"));
static RELATIVE_PATH: LazyLock<Regex> =
    LazyLock::new(|| compile(r"<relativePath>\s*([^<\s]+)\s*</relativePath>"));
static INCLUDED_BUILD: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"\bincludeBuild\s*\(?\s*["']([^"'$]+)["']"#));

fn without_comments(path: &Path, text: &str) -> String {
    if path.extension().is_some_and(|ext| ext == "xml") {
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
    let plain = Steps {
        style,
        ..Steps::default()
    };
    let Some(call) = SPOTLESS_GOOGLE
        .find(text)
        .filter(|_| SPOTLESS.is_match(text))
    else {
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
        format_javadoc: !KEEP_JAVADOC.is_match(text),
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
    if path.extension().is_some_and(|ext| ext == "xml") {
        java_part_of_pom(text)
    } else {
        java_part_of_script(text)
    }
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
        .filter(|path| is_script(path) && path.is_file())
        .collect()
}

fn scripts_in(dir: &Path) -> Vec<PathBuf> {
    let mut scripts: Vec<PathBuf> = std::fs::read_dir(dir)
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
        let text = std::fs::read_to_string(&path).unwrap_or_default();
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

fn read_build(scripts: Vec<PathBuf>) -> Build {
    let mut build = Build::default();
    for path in scripts {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let text = without_comments(&path, &text);
        if build.ktfmt.is_none() && KTFMT.is_match(&text) {
            build.ktfmt = Some(path.clone());
        }
        let found = if text.contains(PRETTIER_JAVA) {
            Some(Java::Other(PRETTIER_JAVA))
        } else {
            java_formatter(&java_part(&path, &text))
        };
        if let Some(found) = found
            && build.java.as_ref().is_none_or(|(known, _)| *known < found)
        {
            build.java = Some((found, path));
        }
    }
    build
}

fn parent_poms(dir: &Path) -> Vec<PathBuf> {
    let mut poms = Vec::new();
    let mut pom = dir.join("pom.xml");
    while let Some(parent) = std::fs::read_to_string(&pom).ok().and_then(|text| {
        let found = RELATIVE_PATH.captures(&text)?.get(1)?.as_str().to_owned();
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

fn build_at(dir: &Path) -> Build {
    if !ANCHORS.iter().any(|name| dir.join(name).is_file()) {
        return Build::default();
    }
    [scripts_in, convention_scripts, parent_poms]
        .iter()
        .map(|scripts| read_build(scripts(dir)))
        .fold(Build::default(), Build::or)
}

impl Build {
    fn or(self, other: Self) -> Self {
        Self {
            java: self.java.or(other.java),
            ktfmt: self.ktfmt.or(other.ktfmt),
        }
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
        known = build_at(dir).or(known);
        drop(builds.insert(dir.to_path_buf(), known.clone()));
    }
    known
}

static NOTES: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn take_notes() -> BTreeSet<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
}

fn note(build: &Path, message: impl Fn(&str) -> String) {
    let cwd = std::env::current_dir().unwrap_or_default();
    let build = crate::engine::relative(&cwd, dunce::simplified(build));
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(message(&build));
}

fn left_alone(language: &str, build: &Path, tool: &str, how: &str) {
    note(build, |build| {
        format!("left the {language} files that {build} formats with {tool} as they are; {how}")
    });
}

fn folder(path: &Path) -> Option<PathBuf> {
    Some(std::path::absolute(path).ok()?.parent()?.to_path_buf())
}

pub(super) fn java_steps(path: &Path, configured: bool, sorts: bool) -> Option<Steps> {
    let Some((formatter, build)) = folder(path).and_then(|dir| build_of(&dir).java) else {
        return Some(Steps::default());
    };
    match formatter {
        Java::GoogleJavaFormat(steps) => {
            if steps.imports == Imports::Own && !sorts {
                note(&build, |build| {
                    format!(
                        "left the order of the Java imports that {build} sorts with importOrder as it is; set `sort_imports` in `[fmt.java]` to choose"
                    )
                });
            }
            Some(steps)
        }
        Java::Other(_) if configured => Some(Steps::default()),
        Java::Other(tool) => {
            left_alone(
                "Java",
                &build,
                tool,
                "set `style` in `[fmt.java]` to format them with google-java-format",
            );
            None
        }
    }
}

fn sets_up_ktlint(dir: &Path) -> bool {
    dir.ancestors().any(|dir| {
        std::fs::read_to_string(dir.join(".editorconfig")).is_ok_and(|text| {
            text.lines()
                .any(|line| line.trim_start().starts_with("ktlint"))
        })
    })
}

pub(crate) fn formats_kotlin(path: &Path) -> bool {
    let Some(dir) = folder(path) else {
        return true;
    };
    let Some(build) = build_of(&dir).ktfmt else {
        return true;
    };
    if sets_up_ktlint(&dir) {
        return true;
    }
    left_alone(
        "Kotlin",
        &build,
        "ktfmt",
        "set `ktlint_code_style` in .editorconfig to format them with ktlint",
    );
    false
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
