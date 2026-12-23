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

fn requires_pint(dir: &Path) -> Option<(PathBuf, &'static str)> {
    let path = dir.join("composer.json");
    let text = std::fs::read_to_string(&path).ok()?;
    let package: serde_json::Value = serde_json::from_str(&text).ok()?;
    ["require-dev", "require"]
        .iter()
        .any(|key| {
            package
                .get(key)
                .is_some_and(|all| all.get("laravel/pint").is_some())
        })
        .then_some((path, "Laravel Pint"))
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
                .or_else(|| requires_pint(dir))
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
        .filter_map(|(linter, dirs)| Some((unread(linter, java)?, dirs)))
        .filter_map(|((setups, instead), dirs)| {
            let configs: BTreeSet<String> = dirs
                .into_iter()
                .filter_map(|dir| found_in(dir, setups))
                .map(|(config, _)| crate::engine::relative(root, &config))
                .collect();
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

fn eslint_configs_below(dir: &Path) -> Vec<PathBuf> {
    super::paths(&[dir.to_path_buf()], |walk| {
        _ = walk.hidden(false).max_depth(Some(5)).filter_entry(|entry| {
            !matches!(entry.file_name().to_str(), Some(".git" | "node_modules"))
        });
    })
    .filter(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| crate::hooks::ESLINT_CONFIGS.contains(&name))
    })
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

pub(crate) fn eslint_left_unread(root: &Path, targets: &[PathBuf]) -> Option<String> {
    let configs: BTreeSet<String> = targets
        .iter()
        .filter_map(|target| std::path::absolute(target).ok())
        .flat_map(|target| {
            let above = target
                .ancestors()
                .take_while(|dir| dir.starts_with(root))
                .find_map(eslint_config);
            match above {
                Some(config) => vec![config],
                None if target.is_dir() => eslint_configs_below(&target),
                None => Vec::new(),
            }
        })
        .filter(|config| {
            !config
                .ancestors()
                .skip(1)
                .take_while(|dir| dir.starts_with(root))
                .chain(targets.iter().map(PathBuf::as_path))
                .any(has_oxlint_config)
        })
        .map(|config| crate::engine::relative(root, &config))
        .collect();
    (!configs.is_empty()).then(|| {
        format!(
            "{} sets up ESLint and is not read; JavaScript and TypeScript files are checked with oxlint. Run `rasp config migrate` to import its rules",
            and_more(&configs)
        )
    })
}
