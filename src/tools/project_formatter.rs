use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use regex::Regex;

use super::java::Style;
use crate::fmt::LeftAlone;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Java {
    GoogleJavaFormat(Style),
    Other(&'static str),
}

#[derive(Debug, Clone, Default)]
struct Build {
    java: Option<(Java, PathBuf)>,
    ktfmt: Option<PathBuf>,
    unread: Option<PathBuf>,
}

static BUILDS: LazyLock<Mutex<HashMap<PathBuf, Build>>> = LazyLock::new(Mutex::default);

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
    (r"prettier-plugin-java\b", "prettier-plugin-java"),
];

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

static OTHERS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    OTHER_JAVA
        .iter()
        .map(|(pattern, tool)| (compile(pattern), *tool))
        .collect()
});
static SPOTLESS_ECLIPSE: LazyLock<Regex> = LazyLock::new(|| compile(r"\beclipse\s*\("));
static GOOGLE: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"\bgoogleJavaFormat\s*[("']|<googleJavaFormat\b|\bJavaFormatterOptions\.|\bfmt-maven-plugin\b"#,
    )
});
static AOSP: LazyLock<Regex> =
    LazyLock::new(|| compile(r"\baosp\(\)|\bStyle\.AOSP\b|(?i)<style>\s*aosp\s*</style>"));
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
    GOOGLE.is_match(text).then(|| {
        Java::GoogleJavaFormat(if AOSP.is_match(text) {
            Style::Aosp
        } else {
            Style::Google
        })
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
        .filter(|path| is_script(path) && path.is_file())
        .collect()
}

fn scripts_in(dir: &Path) -> Vec<PathBuf> {
    let mut scripts: Vec<PathBuf> = rasp_write::own_folder(dir)
        .iter()
        .map(std::fs::DirEntry::path)
        .filter(|path| is_script(path) && path.is_file())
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

fn read_build(scripts: Vec<PathBuf>) -> Build {
    let mut build = Build::default();
    for path in scripts {
        let Some(text) = rasp_write::own_text(&path) else {
            if path.exists() {
                build.unread = Some(path);
            }
            continue;
        };
        let text = without_comments(&path, &text);
        if build.ktfmt.is_none() && KTFMT.is_match(&text) {
            build.ktfmt = Some(path.clone());
        }
        if let Some(found) = java_formatter(&text)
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
    while let Some(parent) = rasp_write::own_text(&pom).and_then(|text| {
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
    if !ANCHORS
        .iter()
        .any(|name| rasp_write::is_there(&dir.join(name)))
    {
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
            unread: self.unread.or(other.unread),
        }
    }
}

fn build_of(dir: &Path) -> Build {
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

pub(crate) fn forget_builds() {
    let mut builds = BUILDS.lock().unwrap_or_else(PoisonError::into_inner);
    builds.clear();
}

fn without(unread: Option<PathBuf>) -> Result<(), LeftAlone> {
    unread.map_or(Ok(()), |path| Err(unread_config(&path)))
}

pub(super) fn unread_config(path: &Path) -> LeftAlone {
    LeftAlone::new(format!(
        "{} cannot be read, and it may say how to format this file",
        crate::slash::path(dunce::simplified(path))
    ))
}

pub(super) fn formatted_by(tool: &str, config: &Path, file: &Path, how: &str) -> LeftAlone {
    let config = dunce::simplified(config);
    let config = std::path::absolute(file)
        .ok()
        .and_then(|file| {
            file.ancestors()
                .find(|dir| dir.join(".git").exists())
                .map(|project| crate::engine::relative(project, config))
        })
        .unwrap_or_else(|| crate::slash::path(config));
    LeftAlone::new(format!(
        "{}{tool}, which {config} sets up ({how})",
        crate::skipped::OWNED
    ))
}

fn folder(path: &Path) -> Option<PathBuf> {
    Some(std::path::absolute(path).ok()?.parent()?.to_path_buf())
}

pub(crate) fn java_style(path: &Path, configured: Option<Style>) -> Result<Style, LeftAlone> {
    if let Some(style) = configured {
        return Ok(style);
    }
    let known = folder(path).map_or_default(|dir| build_of(&dir));
    let Some((formatter, build)) = known.java else {
        return without(known.unread).map(|()| Style::default());
    };
    match formatter {
        Java::GoogleJavaFormat(style) => Ok(style),
        Java::Other(tool) => Err(formatted_by(
            tool,
            &build,
            path,
            "set `style` in `[fmt.java]` to use google-java-format",
        )),
    }
}

fn sets_up_ktlint(dir: &Path) -> bool {
    dir.ancestors().any(|dir| {
        rasp_write::own_text(&dir.join(".editorconfig")).is_some_and(|text| {
            text.lines()
                .any(|line| line.trim_start().starts_with("ktlint"))
        })
    })
}

pub(crate) fn kotlin_by_ktlint(path: &Path) -> Result<(), LeftAlone> {
    let Some(dir) = folder(path) else {
        return Ok(());
    };
    let known = build_of(&dir);
    let Some(build) = known.ktfmt else {
        return without(known.unread);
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
                super::java_style(&source, None).map(|_| ())
            };
            let reason = left.unwrap_err().to_string();
            assert!(reason.contains("cannot be read"), "{reason}");
        }
    }
}
