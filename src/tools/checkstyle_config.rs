use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use anyhow::Result;
use quick_xml::events::Event;
use quick_xml::reader::Reader;
use regex::{Captures, Regex};

const BUILT_IN: [&str; 2] = ["google_checks.xml", "sun_checks.xml"];

const USUAL: &str = "config/checkstyle/checkstyle.xml";

const USUAL_DIR: &str = "config/checkstyle";

pub(super) const CONFIG_LOC: &str = "config_loc";
pub(super) const SETS_CONFIG_LOC: &str = "-Dconfig_loc=";

const GRADLE_DIRS: [&str; 3] = ["gradle", "buildSrc", "build-logic"];

const MAX_EXPANSIONS: usize = 8;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Declared {
    pub(crate) config: String,
    pub(crate) suppressions: Option<PathBuf>,
    pub(crate) header: Option<PathBuf>,
    pub(crate) folder: Option<PathBuf>,
}

pub(crate) struct Prepared {
    pub(crate) config: String,
    pub(crate) source: PathBuf,
    pub(crate) properties: Vec<String>,
    pub(super) fails_on: Option<super::build_options::Level>,
    _dir: Option<tempfile::TempDir>,
}

impl Prepared {
    pub(crate) fn plain(config: String) -> Self {
        Self {
            source: PathBuf::from(&config),
            config,
            properties: Vec::new(),
            fails_on: None,
            _dir: None,
        }
    }

    pub(super) fn with_config(&self, config: String) -> Self {
        Self {
            config,
            source: self.source.clone(),
            properties: self.properties.clone(),
            fails_on: self.fails_on,
            _dir: None,
        }
    }

    pub(super) fn with(mut self, build: &super::build_options::Options) -> Self {
        let mut own = std::mem::take(&mut self.properties);
        if build.properties.iter().any(|(name, _)| name == CONFIG_LOC) {
            own.retain(|property| !property.starts_with(SETS_CONFIG_LOC));
        }
        self.properties = build
            .properties
            .iter()
            .map(|(name, value)| format!("-D{name}={value}"))
            .chain(own)
            .collect();
        self.fails_on = build.fails_on;
        self
    }
}

pub(crate) fn declared(root: &Path) -> Option<Declared> {
    maven(root).or_else(|| gradle(root))
}

fn checkstyle_scripts(root: &Path) -> impl Iterator<Item = String> {
    gradle_files(root).into_iter().filter_map(|path| {
        let text = rasp_write::own_text(&path)?;
        text.contains("heckstyle").then(|| for_all_files(&text))
    })
}

fn for_all_files(text: &str) -> String {
    let text = super::build_blocks::without_comments(text);
    let text = OF_A_PROJECT.replace_all(&text, |found: &Captures<'_>| {
        let part = |at| found.get(at).map_or("", |part| part.as_str());
        format!("file({}{}/", part(2), part(1).replace(':', "/"))
    });
    let mut kept = String::with_capacity(text.len());
    for (headers, text) in super::build_blocks::parts(&text) {
        if headers.iter().any(|header| ONE_TASK.is_match(header)) {
            continue;
        }
        for line in text.lines() {
            for part in line
                .split_inclusive(';')
                .filter(|part| !SETS_ONE_TASK.is_match(part))
            {
                kept.push_str(part);
            }
            kept.push('\n');
        }
    }
    with_variables(&kept).into_owned()
}

fn with_variables(text: &str) -> Cow<'_, str> {
    if !USES_A_VARIABLE.is_match(text) {
        return Cow::Borrowed(text);
    }
    let mut values: HashMap<&str, Option<&str>> = HashMap::new();
    for set in SETS_A_VARIABLE.captures_iter(text) {
        let part = |at: usize| set.get(at).map(|part| part.as_str().trim());
        if let Some(name) = part(1) {
            _ = values
                .entry(name)
                .and_modify(|known| *known = None)
                .or_insert_with(|| part(2).filter(|value| A_LITERAL.is_match(value)));
        }
    }
    USES_A_VARIABLE.replace_all(text, |found: &Captures<'_>| {
        let part = |at: usize| found.get(at).map_or("", |part| part.as_str());
        match values.get(part(2)) {
            Some(Some(value)) => format!("{}{value}{}", part(1), part(3)),
            _ => part(0).to_owned(),
        }
    })
}

pub(super) fn is_chosen(root: &Path) -> bool {
    let is_usual = || {
        !rasp_write::exists(&root.join("checkstyle.xml"))
            && rasp_write::is_file(&root.join(USUAL))
            && !rasp_write::exists(&root.join("pom.xml"))
            && !checkstyle_scripts(root).any(|text| NAMES_RULES.is_match(&text))
    };
    declared(root).is_some() || is_usual()
}

pub(super) fn names_the_same(root: &Path, build: &Path, text: &str) -> bool {
    let used = declared(root).map_or_else(|| root.join(USUAL), |own| PathBuf::from(own.config));
    let folder = build.parent().unwrap_or(root);
    let is_used = |text: &str| {
        let named = [root, folder].map(|dir| paths_in_gradle(dir, text));
        let [first, second] = &named;
        !first.is_empty()
            && first
                .iter()
                .zip(second)
                .all(|(first, second)| first.leads_to(&used) || second.leads_to(&used))
    };
    is_used(text) || rasp_write::own_text(build).is_some_and(|text| is_used(&for_all_files(&text)))
}

pub(super) fn missing(root: &Path) -> Option<String> {
    let in_gradle = || {
        checkstyle_scripts(root)
            .find_map(|text| Some(NAMED_ANYWHERE.captures(&text)?.get(1)?.as_str().to_owned()))
    };
    let in_a_variable = || {
        gradle_files(root).into_iter().find_map(|path| {
            let text = rasp_write::own_text(&path)?;
            let text = super::build_blocks::without_comments(&text);
            let blocks = super::build_blocks::parts(&text).into_iter();
            let mut blocks = blocks
                .filter(|(headers, _)| !headers.iter().any(|header| ONE_TASK.is_match(header)));
            blocks.find_map(|(headers, text)| {
                let mut own = headers.iter().rev();
                let is_own = own
                    .find(|header| !header.trim_start().starts_with("if"))
                    .is_some_and(|header| {
                        header.contains("heckstyle") && !WAITS_FOR_A_PLUGIN.is_match(header)
                    });
                let pattern = if is_own {
                    &SETS_RULES
                } else {
                    &SETS_NAMED_RULES
                };
                let found = pattern.captures(&text)?;
                Some(found.get(1)?.as_str().trim().to_owned())
            })
        })
    };
    let named = super::build_options::checkstyle_location(root)
        .or_else(in_gradle)
        .or_else(in_a_variable)?;
    declared(root).is_none().then(|| shown(root, &named))
}

fn shown(root: &Path, named: &str) -> String {
    let path = dunce::simplified(Path::new(named));
    let shown = path.strip_prefix(dunce::simplified(root)).map_or_else(
        |_| named.to_owned(),
        |inside| inside.to_string_lossy().replace('\\', "/"),
    );
    let shown = shown.trim_start_matches(['/', '\\']);
    shown.strip_prefix("./").unwrap_or(shown).to_owned()
}

pub(super) struct PassedOver {
    pub(super) names: BTreeSet<String>,
    pub(super) used: String,
}

pub(super) fn passed_over(root: &Path) -> Option<PassedOver> {
    let used = maven(root)?.config;
    let is_used = |config: String| {
        dunce::simplified(Path::new(&config)) == dunce::simplified(Path::new(&used))
    };
    let names: BTreeSet<String> = super::build_options::checkstyle_locations(root)
        .into_iter()
        .filter(|name| !checks(root, name).is_some_and(is_used))
        .map(|name| shown(root, &name))
        .collect();
    let used = shown(root, &used);
    (!names.is_empty()).then_some(PassedOver { names, used })
}

impl Declared {
    pub(crate) fn prepare(self) -> Result<Prepared> {
        let mut properties = Vec::new();
        if let Some(folder) = &self.folder {
            properties.push(property(CONFIG_LOC, folder));
        }
        if let Some(header) = &self.header {
            properties.push(property("checkstyle.header.file", header));
        }
        let Some(suppressions) = &self.suppressions else {
            return Ok(Prepared {
                source: PathBuf::from(&self.config),
                config: self.config,
                properties,
                fails_on: None,
                _dir: None,
            });
        };
        properties.push(property("checkstyle.suppressions.file", suppressions));
        let filtered = rasp_write::own_utf8(Path::new(&self.config))
            .and_then(|text| with_suppressions(&text, suppressions));
        let Some(text) = filtered else {
            return Ok(Prepared {
                source: PathBuf::from(&self.config),
                config: self.config,
                properties,
                fails_on: None,
                _dir: None,
            });
        };
        let dir = crate::crash::folder()?;
        let path = dir.path().join("checkstyle.xml");
        std::fs::write(&path, text)?;
        Ok(Prepared {
            config: path.to_string_lossy().into_owned(),
            source: PathBuf::from(&self.config),
            properties,
            fails_on: None,
            _dir: Some(dir),
        })
    }
}

fn property(name: &str, value: &Path) -> String {
    format!("-D{name}={}", dunce::simplified(value).display())
}

fn with_suppressions(config: &str, suppressions: &Path) -> Option<String> {
    #[expect(
        clippy::expect_used,
        reason = "the pattern is a constant exercised by the tests"
    )]
    static CHECKER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"<module\s+name\s*=\s*["'](?:[\w.]+\.)?Checker["']\s*>"#)
            .expect("valid checker pattern")
    });
    if config.contains("${checkstyle.suppressions.file}") {
        return None;
    }
    let at = CHECKER.find(config)?.end();
    let (head, tail) = config.split_at_checked(at)?;
    let path = dunce::simplified(suppressions).to_string_lossy();
    let path = quick_xml::escape::escape(path.as_ref());
    Some(format!(
        "{head}<module name=\"SuppressionFilter\"><property name=\"file\" value=\"{path}\"/></module>{tail}"
    ))
}

#[derive(Debug, Default, Clone)]
struct Locations {
    config: Option<String>,
    suppressions: Option<String>,
    header: Option<String>,
}

impl Locations {
    fn over(self, base: &Self) -> Self {
        Self {
            config: self.config.or_else(|| base.config.clone()),
            suppressions: self.suppressions.or_else(|| base.suppressions.clone()),
            header: self.header.or_else(|| base.header.clone()),
        }
    }
}

#[derive(Debug, Default)]
struct Pom {
    properties: HashMap<String, String>,
    plugins: Vec<Vec<Locations>>,
}

fn maven(root: &Path) -> Option<Declared> {
    let text = rasp_write::own_text(&root.join("pom.xml"))?;
    let pom = read_pom(&text)?;
    let named = |name: &str| pom.properties.get(name).cloned();
    let defaults = Locations {
        config: named("checkstyle.config.location"),
        suppressions: named("checkstyle.suppressions.location"),
        header: named("checkstyle.header.file"),
    };
    pom.plugins.iter().find_map(|configurations| {
        let base = configurations
            .first()
            .cloned()
            .unwrap_or_default()
            .over(&defaults);
        std::iter::once(base.clone())
            .chain(
                configurations
                    .iter()
                    .skip(1)
                    .map(|own| own.clone().over(&base)),
            )
            .find_map(|locations| {
                let expand = |value: String| expand(&value, root, &pom.properties);
                let file = |value: Option<String>| existing(root, &expand(value?));
                Some(Declared {
                    config: checks(root, &expand(locations.config?))?,
                    suppressions: file(locations.suppressions),
                    header: file(locations.header),
                    folder: None,
                })
            })
    })
}

fn read_pom(text: &str) -> Option<Pom> {
    let mut reader = Reader::from_str(text);
    let mut pom = Pom::default();
    let mut open: Vec<String> = Vec::new();
    let mut plugin: Option<(bool, Vec<Locations>)> = None;
    loop {
        match reader.read_event().ok()? {
            Event::Eof => return Some(pom),
            Event::Start(start) => {
                let name = start.local_name().as_ref().to_owned();
                if name == "plugin" {
                    plugin = Some((false, vec![Locations::default()]));
                } else if name == "configuration"
                    && open.last().is_some_and(|parent| parent == "execution")
                    && let Some((_, configurations)) = &mut plugin
                {
                    configurations.push(Locations::default());
                }
                open.push(name);
            }
            Event::End(end) => {
                drop(open.pop());
                if end.local_name().as_ref() == "plugin"
                    && let Some((true, configurations)) = plugin.take()
                {
                    pom.plugins.push(configurations);
                }
            }
            Event::Text(value) => {
                record(&mut pom, &mut plugin, &open, value.trim());
            }
            _ => {}
        }
    }
}

fn record(
    pom: &mut Pom,
    plugin: &mut Option<(bool, Vec<Locations>)>,
    open: &[String],
    value: &str,
) {
    if value.is_empty() {
        return;
    }
    let path: Vec<&str> = open.iter().map(String::as_str).collect();
    if let ["project", "properties", name] = path.as_slice() {
        drop(pom.properties.insert((*name).to_owned(), value.to_owned()));
        return;
    }
    let Some((checkstyle, configurations)) = plugin else {
        return;
    };
    match path.as_slice() {
        [.., "plugin", "artifactId"] => *checkstyle = value == "maven-checkstyle-plugin",
        [.., parent, "configuration", name] => {
            let locations = if *parent == "execution" {
                configurations.last_mut()
            } else {
                configurations.first_mut()
            };
            let Some(locations) = locations else {
                return;
            };
            let slot = match *name {
                "configLocation" => &mut locations.config,
                "suppressionsLocation" => &mut locations.suppressions,
                "headerLocation" => &mut locations.header,
                _ => return,
            };
            *slot = Some(value.to_owned());
        }
        _ => {}
    }
}

pub(super) fn maven_value(root: &Path, pom: &str, value: &str) -> String {
    let properties = read_pom(pom).unwrap_or_default().properties;
    expand(value, root, &properties)
}

fn expand(value: &str, root: &Path, properties: &HashMap<String, String>) -> String {
    #[expect(
        clippy::expect_used,
        reason = "the pattern is a constant exercised by the tests"
    )]
    static PLACEHOLDER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\$\{([^}]+)\}").expect("valid placeholder pattern"));
    let mut value = value.to_owned();
    for _ in 0..MAX_EXPANSIONS {
        let next = PLACEHOLDER
            .replace_all(&value, |caps: &Captures<'_>| {
                let name = caps.get(1).map_or("", |name| name.as_str());
                match name {
                    "basedir"
                    | "project.basedir"
                    | "maven.multiModuleProjectDirectory"
                    | "session.executionRootDirectory" => {
                        dunce::simplified(root).to_string_lossy().into_owned()
                    }
                    _ => properties
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| caps.get(0).map_or("", |all| all.as_str()).to_owned()),
                }
            })
            .into_owned();
        if next == value {
            break;
        }
        value = next;
    }
    value
}

pub(super) fn existing(root: &Path, value: &str) -> Option<PathBuf> {
    let value = value.strip_prefix("file:").unwrap_or(value);
    [
        root.join(value.trim_start_matches('/')),
        from_root(root, value),
    ]
    .into_iter()
    .find(|path| path.is_absolute() && rasp_write::is_file(path))
}

fn from_root(root: &Path, value: &str) -> PathBuf {
    let without = |root: &Path| value.strip_prefix(root.to_string_lossy().as_ref());
    without(root)
        .or_else(|| without(dunce::simplified(root)))
        .filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\']))
        .map_or_else(
            || root.join(value),
            |rest| {
                let mut path = root.to_path_buf();
                path.extend(
                    rest.split(std::path::is_separator)
                        .filter(|part| !part.is_empty()),
                );
                path
            },
        )
}

fn checks(root: &Path, value: &str) -> Option<String> {
    let name = value.strip_prefix('/').unwrap_or(value);
    existing(root, value)
        .or_else(|| (!BUILT_IN.contains(&name)).then(|| of_a_module(root, name))?)
        .map_or_else(
            || BUILT_IN.contains(&name).then(|| format!("/{name}")),
            |path| Some(path.to_string_lossy().into_owned()),
        )
}

pub(super) fn places(root: &Path, folder: &Path, name: &str) -> Vec<PathBuf> {
    let mut resources = folder.ancestors();
    let resources = resources.find(|folder| folder.ends_with("src/main/resources"));
    let resource = name.trim_start_matches(['/', '\\']);
    [root.join(name), folder.join(name)]
        .into_iter()
        .chain(resources.map(|folder| folder.join(resource)))
        .collect()
}

fn of_a_module(root: &Path, name: &str) -> Option<PathBuf> {
    static MODULE: LazyLock<Regex> =
        LazyLock::new(|| compile(r"<module>\s*([^<>$]+?)\s*</module>"));
    if name.is_empty() || Path::new(name).components().any(|part| !is_plain(part)) {
        return None;
    }
    let pom = rasp_write::own_text(&root.join("pom.xml"))?;
    let mut files = MODULE.captures_iter(&pom).filter_map(|found| {
        let module = Path::new(found.get(1)?.as_str());
        let resources = module.join("src/main/resources");
        let is_inside = module.components().all(is_plain);
        let path = root.join(resources).join(name);
        (is_inside && rasp_write::is_file(&path)).then_some(path)
    });
    let file = files.next()?;
    files.next().is_none().then_some(file)
}

const fn is_plain(part: Component<'_>) -> bool {
    matches!(part, Component::Normal(_) | Component::CurDir)
}

fn gradle(root: &Path) -> Option<Declared> {
    checkstyle_scripts(root)
        .find_map(|text| named_in_gradle(root, root, &text))
        .or_else(|| of_the_modules(root))
}

fn of_the_modules(root: &Path) -> Option<Declared> {
    let has = |names: &[&str]| {
        names
            .iter()
            .any(|name| rasp_write::is_file(&root.join(name)))
    };
    if !has(&["settings.gradle", "settings.gradle.kts"]) || has(&["checkstyle.xml", USUAL]) {
        return None;
    }
    let mut modules: Vec<PathBuf> = rasp_write::own_folder(root)
        .iter()
        .map(std::fs::DirEntry::path)
        .filter(|dir| dir.is_dir())
        .collect();
    modules.sort_unstable();
    let mut named = modules.iter().flat_map(|module| {
        let scripts = ["build.gradle", "build.gradle.kts"].map(|name| module.join(name));
        scripts.into_iter().filter_map(|script| {
            let text = rasp_write::own_text(&script)?;
            let text = text.contains("heckstyle").then(|| for_all_files(&text))?;
            named_in_gradle(root, root, &text).or_else(|| named_in_gradle(root, module, &text))
        })
    });
    let first = named.next()?;
    let config = Path::new(&first.config);
    named
        .all(|other| is_same(config, Path::new(&other.config)))
        .then_some(first)
}

fn is_same(path: &Path, other: &Path) -> bool {
    path == other
        || crate::canonical::simple(path)
            .is_ok_and(|path| crate::canonical::simple(other).is_ok_and(|other| path == other))
}

pub(super) fn gradle_files(root: &Path) -> Vec<PathBuf> {
    let is_script = |path: &Path| {
        let name = path
            .file_name()
            .map_or_default(|name| name.to_string_lossy());
        name.ends_with(".gradle") || name.ends_with(".gradle.kts")
    };
    let mut top: Vec<PathBuf> = rasp_write::own_folder(root)
        .iter()
        .map(std::fs::DirEntry::path)
        .filter(|path| is_script(path))
        .collect();
    top.sort_unstable();
    let starts: Vec<PathBuf> = GRADLE_DIRS
        .iter()
        .map(|dir| root.join(dir))
        .filter(|dir| dir.is_dir())
        .collect();
    let mut nested: Vec<PathBuf> = crate::engine::walk(&starts, false)
        .into_iter()
        .filter(|entry| !entry.is_dir && is_script(&entry.path))
        .map(|entry| entry.path)
        .collect();
    nested.sort_unstable();
    top.extend(nested);
    top
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static GRADLE_NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(configFile|configDirectory|fromFile)\b[^\n"']*["']([^"'\n]+)["']"#)
        .expect("valid gradle pattern")
});

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static NAMED_ANYWHERE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(?:configFile|configDirectory|fromFile|fromArchiveEntry)\b[^\n"']*(?:["'][^"'\n]*["'][^\n"']*)?["']([^"'\n]+)["']"#)
        .expect("valid gradle pattern")
});

fn named_path(root: &Path, found: &Captures<'_>) -> Option<PathBuf> {
    #[expect(
        clippy::expect_used,
        reason = "the pattern is a constant exercised by the tests"
    )]
    static ROOT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\$\{?(?:(?:project|rootProject)\.)?(?:rootDir|projectDir)\b\}?")
            .expect("valid gradle root pattern")
    });
    let here = root.to_string_lossy();
    let value = ROOT.replace_all(found.get(2)?.as_str(), regex::NoExpand(&here));
    let mut path = from_root(root, &value);
    if found.get(1)?.as_str() == "configDirectory" {
        path.push("checkstyle.xml");
    }
    Some(path)
}

struct Named {
    paths: Vec<PathBuf>,
    is_folder: bool,
}

impl Named {
    fn leads_to(&self, file: &Path) -> bool {
        let is_beside = |path: &Path| {
            let folders = path.parent().zip(file.parent());
            self.is_folder && folders.is_some_and(|(folder, own)| is_same(folder, own))
        };
        let mut paths = self.paths.iter();
        paths.any(|path| is_same(path, file) || is_beside(path))
    }
}

fn paths_in_gradle(root: &Path, text: &str) -> Vec<Named> {
    let mut folder: Option<PathBuf> = None;
    let named = GRADLE_NAMED.captures_iter(text).filter_map(|found| {
        let path = named_path(root, &found)?;
        let is_folder = found.get(1)?.as_str() == "configDirectory";
        let is_below = IN_A_FOLDER.is_match(found.get(0)?.as_str());
        let below = folder.as_ref().filter(|_| is_below);
        let below = below.map(|folder| Some(folder.join(found.get(2)?.as_str())));
        if is_folder {
            folder = path.parent().map(Path::to_path_buf);
        }
        let paths = [Some(path), below.flatten()];
        Some(Named {
            paths: paths.into_iter().flatten().collect(),
            is_folder,
        })
    });
    named.collect()
}

fn config_folder(root: &Path, text: &str, named: &[Named]) -> Option<PathBuf> {
    let mut folders = named.iter().filter(|named| named.is_folder);
    let folder = match folders.next_back() {
        Some(set) => set.paths.first()?.parent()?.to_path_buf(),
        None if text.contains("configDirectory") => return None,
        None => root.join(USUAL_DIR),
    };
    folder.is_dir().then_some(folder)
}

fn named_in_gradle(root: &Path, project: &Path, text: &str) -> Option<Declared> {
    let named = paths_in_gradle(project, text);
    let folder = config_folder(root, text, &named);
    let mut paths = named.into_iter().flat_map(|named| named.paths);
    let config = paths.find(|path| {
        rasp_write::own_text(path)
            .is_some_and(|text| text.contains("<module") && text.contains("Checker"))
    })?;
    Some(Declared {
        folder: folder.filter(|folder| config.parent().is_none_or(|own| !is_same(own, folder))),
        config: config.to_string_lossy().into_owned(),
        ..Declared::default()
    })
}

#[expect(clippy::expect_used, reason = "the patterns are literals")]
fn compile(pattern: &str) -> Regex {
    Regex::new(pattern).expect("the pattern is valid")
}

static OF_A_PROJECT: LazyLock<Regex> = LazyLock::new(|| {
    compile(r#"\b(?:rootProject\.)?project\(\s*["']:([\w.:\-]+)["']\s*\)\.file\(\s*(["'])"#)
});
static ONE_TASK: LazyLock<Regex> = LazyLock::new(|| {
    compile(r#"^[^"']*\bcheckstyle[A-Z]\w*|["']checkstyle[A-Z]\w*["']|\bproject\s*\(\s*["']:"#)
});
static SETS_ONE_TASK: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"^[^='"(]*\bcheckstyle[A-Z]\w*\s*[.{(]|["']checkstyle[A-Z]\w*["']|^[^='"]*\bproject\s*\(\s*["']:"#,
    )
});
static USES_A_VARIABLE: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"(?m)(\b(?:config|configFile|configDirectory)\b[ \t]*(?:=|\.set[ \t]*\(|[ \t])[ \t]*(?:(?:project\.|rootProject\.)?file\s*\(\s*)?)(\w+)([ \t)]*(?:[;}]|$))",
    )
});
static SETS_RULES: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"(?m)(?:^|;)[ \t]*(?:it\.|checkstyle\.)?(?:config(?:File|Directory)?\b[ \t]*(?:=|\.set\b|[ \t(])|setConfig(?:File|Directory)?[ \t]*\()[ \t]*([^\n;}]+)",
    )
});
static SETS_NAMED_RULES: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r"(?m)(?:^|;)[ \t]*checkstyle\.(?:config(?:File|Directory)?\b[ \t]*(?:=|\.set\b|[ \t(])|setConfig(?:File|Directory)?[ \t]*\()[ \t]*([^\n;}]+)",
    )
});
static IN_A_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| compile(r"^configFile\b[^\n]*\w[\w.() \t]*\.(?:file|resolve)\s*\("));
static WAITS_FOR_A_PLUGIN: LazyLock<Regex> = LazyLock::new(|| compile(r"\bwith(?:Id|Plugin)\b"));
static SETS_A_VARIABLE: LazyLock<Regex> =
    LazyLock::new(|| compile(r"(?m)\b(\w+)[ \t]*(?::[ \t]*\w+[ \t]*)?=[ \t]*([^=~\s;][^\n;]*)"));
static A_LITERAL: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"^(?:[\w.]+\s*\(\s*)*(?:(?:project\.|rootProject\.)?(?:rootDir|projectDir)\s*,\s*)?["'][^"'\n]*["'][ \t)]*$"#,
    )
});
static NAMES_RULES: LazyLock<Regex> =
    LazyLock::new(|| compile(r"\b(?:config|configDirectory|configFile)\b\s*(?:=|\(|\.set\b)"));

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::from_root;

    #[test]
    fn a_path_written_after_the_root_is_joined_part_by_part() {
        let root = Path::new(if cfg!(windows) {
            r"\\?\C:\repo"
        } else {
            "/repo"
        });
        let want = root.join("etc").join("style").join("rules.xml");
        let text = root.display();
        for value in [
            format!("{text}/etc/style/rules.xml"),
            format!("{text}//etc/style/rules.xml"),
            "etc/style/rules.xml".to_owned(),
        ] {
            assert_eq!(
                from_root(root, &value).as_os_str(),
                want.as_os_str(),
                "{value}"
            );
        }
        assert_eq!(from_root(root, &text.to_string()), root);
        let beside = format!("{text}-other/rules.xml");
        assert_eq!(from_root(root, &beside), Path::new(&beside));
    }
}
