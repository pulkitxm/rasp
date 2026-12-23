use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use super::Linter;
use super::java::{Engine, JavaLint};
use super::project_formatter::and_more;

type Setup = (&'static str, &'static str);

type Found = Option<(PathBuf, &'static str)>;

const PHP_FORMATTERS: &[Setup] = &[
    ("pint.json", "Laravel Pint"),
    (".php-cs-fixer.php", "PHP CS Fixer"),
    (".php-cs-fixer.dist.php", "PHP CS Fixer"),
    (".php_cs", "PHP CS Fixer"),
    (".php_cs.dist", "PHP CS Fixer"),
];

const MAGO: &str = "mago";

const PHP_CODESNIFFER: &[Setup] = &[
    ("phpcs.xml", "PHP_CodeSniffer"),
    ("phpcs.xml.dist", "PHP_CodeSniffer"),
    (".phpcs.xml", "PHP_CodeSniffer"),
    (".phpcs.xml.dist", "PHP_CodeSniffer"),
];

const DETEKT: &[Setup] = &[
    ("detekt.yml", "detekt"),
    ("detekt-config.yml", "detekt"),
    ("config/detekt.yml", "detekt"),
    ("config/detekt/detekt.yml", "detekt"),
];

const PMD: &[Setup] = &[
    ("pmd.xml", "PMD"),
    ("pmd-ruleset.xml", "PMD"),
    ("config/pmd/pmd.xml", "PMD"),
    ("config/pmd/ruleset.xml", "PMD"),
];

const CHECKSTYLE: &[Setup] = &[
    ("checkstyle.xml", "Checkstyle"),
    ("config/checkstyle/checkstyle.xml", "Checkstyle"),
];

fn found_in(dir: &Path, setups: &[Setup]) -> Option<(PathBuf, &'static str)> {
    setups
        .iter()
        .map(|(name, tool)| (dir.join(name), *tool))
        .find(|(path, _)| path.is_file())
}

const COMPOSER_FORMATTERS: &[Setup] = &[
    ("laravel/pint", "Laravel Pint"),
    ("friendsofphp/php-cs-fixer", "PHP CS Fixer"),
    ("php-cs-fixer/shim", "PHP CS Fixer"),
];

const COMPOSER_LINTERS: &[Setup] = &[
    ("squizlabs/php_codesniffer", "PHP_CodeSniffer"),
    ("doctrine/coding-standard", "PHP_CodeSniffer"),
    ("drupal/coder", "PHP_CodeSniffer"),
    ("slevomat/coding-standard", "PHP_CodeSniffer"),
    ("wp-coding-standards/wpcs", "PHP_CodeSniffer"),
];

const COMPOSER_TOOLS: [&str; 2] = ["tools", "vendor-bin"];

const JVM_BUILDS: [&str; 3] = ["build.gradle.kts", "build.gradle", "pom.xml"];

fn required(dir: &Path, packages: &[Setup]) -> Option<(PathBuf, &'static str)> {
    required_in(dir.join("composer.json"), packages).or_else(|| {
        let folders = COMPOSER_TOOLS.iter().map(|name| dir.join(name));
        let mut tools: Vec<PathBuf> = folders
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flat_map(Iterator::flatten)
            .map(|entry| entry.path().join("composer.json"))
            .filter(|path| path.is_file())
            .collect();
        tools.sort_unstable();
        tools
            .into_iter()
            .filter(|path| !holds_code(path))
            .find_map(|path| required_in(path, packages))
    })
}

fn holds_code(composer: &Path) -> bool {
    let text = std::fs::read_to_string(composer).unwrap_or_default();
    crate::lenient_json::parse(&text).is_some_and(|all| all.get("autoload").is_some())
}

fn required_in(path: PathBuf, packages: &[Setup]) -> Option<(PathBuf, &'static str)> {
    let text = std::fs::read_to_string(&path).ok()?;
    let composer = crate::lenient_json::parse(&text)?;
    let is_required = |name: &str| {
        ["require-dev", "require"]
            .iter()
            .any(|key| composer.get(key).is_some_and(|all| all.get(name).is_some()))
    };
    let (_, tool) = packages.iter().find(|(name, _)| is_required(name))?;
    Some((path, *tool))
}

fn sets_up_detekt(build: &Path) -> bool {
    static APPLIED: LazyLock<regex::Regex> = LazyLock::new(|| {
        let name = r#"["'][\w.:\-]*\bdetekt\b[^"']*["']"#;
        compile(&format!(
            r"\bid\s*\(?\s*{name}|\balias\s*\(?\s*[\w.]*\bdetekt\b|\bplugin\s*[:=(]\s*{name}|\bapply\s*\(\s*{name}|^\s*detekt\s*\{{"
        ))
    });
    static NOT_APPLIED: LazyLock<regex::Regex> =
        LazyLock::new(|| compile(r"\bapply\s*\(?\s*false\b"));
    static POM_COMMENT: LazyLock<regex::Regex> = LazyLock::new(|| compile("(?s)<!--.*?-->"));
    let is_a_setting = |name: &str| name.starts_with("settings.");
    let name = build.file_name().and_then(|name| name.to_str());
    if name.is_none_or(is_a_setting) {
        return false;
    }
    std::fs::read_to_string(build).is_ok_and(|text| {
        if !text.contains("detekt") {
            return false;
        }
        if build.extension().is_some_and(|ext| ext == "xml") {
            return POM_COMMENT
                .replace_all(&text, "")
                .contains("<artifactId>detekt-maven-plugin");
        }
        super::build_blocks::without_comments(&text)
            .lines()
            .any(|line| APPLIED.is_match(line) && !NOT_APPLIED.is_match(line))
    })
}

#[expect(clippy::expect_used, reason = "the patterns are literals")]
fn compile(pattern: &str) -> regex::Regex {
    regex::Regex::new(pattern).expect("the pattern is valid")
}

fn set_up_in_a_build(linter: Linter, dir: &Path) -> Option<PathBuf> {
    match linter {
        Linter::Mago => required(dir, COMPOSER_LINTERS).map(|(path, _)| path),
        Linter::Ktlint => {
            let mut builds = JVM_BUILDS.iter().map(|name| dir.join(name));
            builds.find(|build| sets_up_detekt(build))
        }
        _ => None,
    }
}

fn other_php_formatter(known: &mut HashMap<PathBuf, Found>, folder: &Path) -> Found {
    let mut below = Vec::new();
    let mut other = None;
    for dir in folder.ancestors() {
        if let Some(found) = known.get(dir) {
            other.clone_from(found);
            break;
        }
        below.push(dir);
        if dir.join(".git").exists() {
            break;
        }
    }
    for dir in below.into_iter().rev() {
        let has_mago = super::php::CONFIG_NAMES
            .iter()
            .any(|name| dir.join(name).is_file());
        other = match other {
            Some((_, MAGO)) => other,
            _ if has_mago => Some((dir.to_path_buf(), MAGO)),
            _ => found_in(dir, PHP_FORMATTERS)
                .or_else(|| required(dir, COMPOSER_FORMATTERS))
                .or(other),
        };
        drop(known.insert(dir.to_path_buf(), other.clone()));
    }
    other
}

pub(super) fn formats_php(path: &Path) -> bool {
    static KNOWN: LazyLock<Mutex<HashMap<PathBuf, Found>>> = LazyLock::new(Mutex::default);
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let Some(folder) = path.parent() else {
        return true;
    };
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let other = other_php_formatter(&mut known, folder).filter(|(_, tool)| *tool != MAGO);
    drop(known);
    let Some((config, tool)) = other else {
        return true;
    };
    super::project_formatter::left_alone(
        "PHP",
        &config,
        tool,
        "add a mago.toml to format them with mago",
    );
    false
}

fn unread(linter: Linter, java: &JavaLint) -> Option<(&'static [Setup], &'static str)> {
    match linter {
        Linter::Mago => Some((PHP_CODESNIFFER, "PHP files are checked with mago")),
        Linter::Ktlint => Some((DETEKT, "Kotlin files are checked with ktlint")),
        Linter::Java if java.engine == Engine::Checkstyle => Some((
            PMD,
            "Java files are checked with Checkstyle; set `engine = \"pmd\"` in `[lint.java]` to use PMD instead",
        )),
        Linter::Java => Some((
            CHECKSTYLE,
            "Java files are checked with PMD, as `[lint.java]` asks",
        )),
        _ => None,
    }
}

pub(super) fn unread_by_lint(root: &Path, files: &[PathBuf], java: &JavaLint) -> Vec<String> {
    let mut folders: BTreeMap<Linter, BTreeSet<&Path>> = BTreeMap::new();
    for file in files {
        let Some(linter) = super::linter(file).filter(|linter| unread(*linter, java).is_some())
        else {
            continue;
        };
        let seen = folders.entry(linter).or_default();
        for dir in file.ancestors().skip(1) {
            if !dir.starts_with(root) || !seen.insert(dir) {
                break;
            }
        }
    }
    let java_dirs = folders
        .get(&Linter::Java)
        .filter(|_| java.engine == Engine::Pmd && java.config.is_none());
    let mut unused = java_dirs
        .and_then(|_| super::pmd_config::declared(root))
        .map_or_default(|declared| declared.warnings);
    unused.extend(
        folders
            .get(&Linter::Java)
            .filter(|_| java.config.is_none())
            .map_or_default(|dirs| super::build_options::warnings(root, dirs, java.engine)),
    );
    if let Some(dirs) = folders.get(&Linter::Ktlint) {
        unused.extend(super::project_formatter::unread_by_ktlint(root, dirs));
    }
    let is_checkstyle = java.engine == Engine::Checkstyle && java.config.is_none();
    unused.extend(
        folders
            .get(&Linter::Java)
            .filter(|_| is_checkstyle)
            .and_then(|_| super::checkstyle_config::missing(root))
            .map(|name| {
                let used = found_in(root, CHECKSTYLE).map_or_else(
                    || "the Google rules".to_owned(),
                    |(config, _)| crate::engine::relative(root, &config),
                );
                format!("the build names the Checkstyle rules {name}, which rasp cannot find; Java files are checked with {used}")
            }),
    );
    let modules: BTreeSet<String> = java_dirs
        .into_iter()
        .flatten()
        .filter(|dir| **dir != root)
        .flat_map(|dir| ["build.gradle", "build.gradle.kts"].map(|name| dir.join(name)))
        .filter(|build| super::pmd_config::sets_rules(build))
        .map(|build| crate::engine::relative(root, &build))
        .collect();
    if !modules.is_empty() {
        unused.push(format!(
            "{} sets up PMD for one module and is not read; all Java files are checked with the same rules",
            and_more(&modules)
        ));
    }
    folders
        .into_iter()
        .filter_map(|(linter, dirs)| {
            let (setups, instead) = unread(linter, java)?;
            let named = |config: PathBuf| crate::engine::relative(root, &config);
            let mut configs: BTreeSet<String> = dirs
                .iter()
                .filter_map(|dir| found_in(dir, setups))
                .map(|(config, _)| named(config))
                .collect();
            if configs.is_empty() {
                let builds = dirs.iter().filter_map(|dir| set_up_in_a_build(linter, dir));
                configs.extend(builds.map(named));
            }
            if configs.is_empty() && matches!(linter, Linter::Ktlint) {
                let mut scripts = super::checkstyle_config::gradle_files(root).into_iter();
                let build = scripts.find(|build| sets_up_detekt(build));
                configs.extend(build.map(named));
            }
            let (_, tool) = setups.first().filter(|_| !configs.is_empty())?;
            let configs = and_more(&configs);
            Some(format!(
                "{configs} sets up {tool} and is not read; {instead}"
            ))
        })
        .chain(unused)
        .collect()
}

const OXLINT: &[&str] = &[
    ".oxlintrc.json",
    ".oxlintrc.jsonc",
    "oxlint.config.ts",
    "oxlint.config.mts",
];

const STYLES: &[&str] = &[
    "css", "less", "sass", "scss", "vue", "svelte", "astro", "html",
];

const STYLELINT: &[&str] = &[
    ".stylelintrc",
    ".stylelintrc.cjs",
    ".stylelintrc.js",
    ".stylelintrc.json",
    ".stylelintrc.mjs",
    ".stylelintrc.yaml",
    ".stylelintrc.yml",
    "stylelint.config.cjs",
    "stylelint.config.cts",
    "stylelint.config.js",
    "stylelint.config.mjs",
    "stylelint.config.mts",
    "stylelint.config.ts",
];

fn eslint_config(dir: &Path) -> Option<PathBuf> {
    config_in(dir, crate::hooks::ESLINT_CONFIGS, "eslintConfig")
}

fn config_in(dir: &Path, names: &[&str], key: &str) -> Option<PathBuf> {
    let file = names
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file());
    file.or_else(|| {
        let package = dir.join("package.json");
        let text = std::fs::read_to_string(&package).ok()?;
        let settings: serde_json::Value = serde_json::from_str(&text).ok()?;
        settings.get(key).map(|_| package)
    })
}

fn has_oxlint_config(dir: &Path) -> bool {
    OXLINT.iter().any(|name| dir.join(name).is_file())
}

fn is_named(path: &Path, names: &[&str]) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| names.contains(&name))
}

fn is_a_script_config(path: &Path) -> bool {
    is_named(path, crate::hooks::ESLINT_CONFIGS)
        || is_named(path, crate::fmt::BIOME_FILES)
        || is_named(path, &["package.json"])
            && std::fs::read_to_string(path).is_ok_and(|text| {
                text.contains("\"eslintConfig\"")
                    && crate::lenient_json::parse(&text)
                        .is_some_and(|package| package.get("eslintConfig").is_some())
            })
}

fn script_configs_below(dir: &Path) -> Vec<PathBuf> {
    super::paths(&[dir.to_path_buf()], |walk| {
        _ = walk.hidden(false).max_depth(Some(5)).filter_entry(|entry| {
            !matches!(entry.file_name().to_str(), Some(".git" | "node_modules"))
        });
    })
    .filter(|path| is_a_script_config(path))
    .collect()
}

pub(crate) fn stylelint_left_unread(root: &Path, targets: &[PathBuf]) -> Option<String> {
    let holds_styles = |target: &PathBuf| {
        let extension = target.extension().and_then(|ext| ext.to_str());
        target.is_dir() || extension.is_some_and(|ext| STYLES.contains(&ext))
    };
    let config = targets
        .iter()
        .filter(|target| holds_styles(target))
        .find_map(|target| {
            std::path::absolute(target)
                .ok()?
                .ancestors()
                .take_while(|dir| dir.starts_with(root))
                .find_map(|dir| config_in(dir, STYLELINT, "stylelint"))
        })?;
    Some(format!(
        "{} sets up Stylelint and is not read; rasp formats style sheets and does not lint them",
        crate::engine::relative(root, &config)
    ))
}

fn biome_config(dir: &Path) -> Option<PathBuf> {
    let mut names = crate::fmt::BIOME_FILES.iter().map(|name| dir.join(name));
    names.find(|path| path.is_file())
}

fn script_configs(root: &Path, targets: &[PathBuf]) -> BTreeSet<PathBuf> {
    let is_covered = |config: &Path| {
        let mut dirs = config.ancestors().take_while(|dir| dir.starts_with(root));
        dirs.any(has_oxlint_config)
    };
    if targets.iter().any(|target| has_oxlint_config(target)) {
        return BTreeSet::new();
    }
    targets
        .iter()
        .filter_map(|target| std::path::absolute(target).ok())
        .filter(|target| !is_covered(target))
        .flat_map(|target| {
            let mut above = target.ancestors().take_while(|dir| dir.starts_with(root));
            let eslint = above.clone().find_map(eslint_config);
            let biome = above
                .find_map(biome_config)
                .filter(|config| sets_lint_rules(config));
            let mut configs = Vec::new();
            if target.is_dir() && (eslint.is_none() || biome.is_none()) {
                configs = script_configs_below(&target);
                configs.retain(|config| {
                    if is_named(config, crate::fmt::BIOME_FILES) {
                        biome.is_none() && sets_lint_rules(config)
                    } else {
                        eslint.is_none()
                    }
                });
            }
            configs.extend(eslint.into_iter().chain(biome));
            configs
        })
        .filter(|config| !is_covered(config))
        .collect()
}

fn sets_lint_rules(config: &Path) -> bool {
    let Some(settings) = crate::fmt::biome_settings(config) else {
        return std::fs::read_to_string(config).is_ok_and(|text| text.contains("\"rules\""));
    };
    let sets_rules = |all: &serde_json::Value| {
        let linter = all.get("linter").and_then(serde_json::Value::as_object);
        linter.is_some_and(|linter| {
            linter.get("enabled").and_then(serde_json::Value::as_bool) != Some(false)
                && linter.keys().any(|key| key != "enabled")
        })
    };
    let overrides = settings.get("overrides").and_then(|all| all.as_array());
    sets_rules(&settings) || overrides.into_iter().flatten().any(sets_rules)
}

pub(crate) fn script_setups_left_unread(root: &Path, targets: &[PathBuf]) -> Vec<String> {
    let named = |configs: BTreeSet<PathBuf>| {
        let configs: BTreeSet<String> = configs
            .iter()
            .map(|config| crate::engine::relative(root, config))
            .collect();
        (!configs.is_empty()).then(|| and_more(&configs))
    };
    let (biome, eslint): (BTreeSet<PathBuf>, BTreeSet<PathBuf>) = script_configs(root, targets)
        .into_iter()
        .partition(|config| is_named(config, crate::fmt::BIOME_FILES));
    let eslint = named(eslint).map(|configs| {
        format!(
            "{configs} sets up ESLint and is not read; JavaScript and TypeScript files are checked with oxlint. Run `rasp config migrate` to import its rules"
        )
    });
    let biome = named(biome).map(|configs| {
        format!(
            "did not read the lint rules that {configs} sets for Biome; JavaScript and TypeScript files are checked with oxlint"
        )
    });
    eslint.into_iter().chain(biome).collect()
}
