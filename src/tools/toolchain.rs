use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_yaml_ng::Value;

use super::{DART, JAVA, RUBOCOP, Requirement, dart, kotlin, project_formatter, ruby, rust, swift};

const RUSTFMT: Requirement = Requirement {
    name: "rustfmt",
    install: "run `rustup component add rustfmt` or set RASP_RUSTFMT",
    fallback: None,
    available: rust::can_format,
};

const SWIFT_FORMAT: Requirement = Requirement {
    name: "swift-format",
    install: "install a Swift toolchain or set RASP_SWIFT_FORMAT",
    fallback: None,
    available: swift::can_format,
};

pub(crate) struct Unavailable {
    rel: String,
    needed: &'static Requirement,
    language: &'static str,
}

impl Unavailable {
    pub(crate) fn reason(&self) -> String {
        format!(
            "{} is not installed; {}",
            self.needed.name, self.needed.install
        )
    }
}

fn by_name(name: &str) -> Option<(&'static Requirement, &'static str)> {
    if ruby::is_ruby(name) {
        let document = name.ends_with(".ru") && name.starts_with(char::is_uppercase);
        (!document).then_some((&RUBOCOP, "Ruby"))
    } else if rust::is_rust(name) {
        Some((&RUSTFMT, "Rust"))
    } else if dart::is_dart(name) {
        Some((&DART, "Dart"))
    } else if kotlin::is_kotlin(name) {
        Some((&JAVA, "Kotlin"))
    } else if swift::is_swift(name) {
        Some((&SWIFT_FORMAT, "Swift"))
    } else {
        None
    }
}

pub(crate) fn covers(name: &str) -> bool {
    by_name(name).is_some()
}

fn left_alone(path: &Path, name: &str) -> bool {
    if ruby::is_ruby(name) {
        excluded_by_rubocop(path)
    } else if rust::is_rust(name) {
        left_out_by_rustfmt(path)
    } else if kotlin::is_kotlin(name) {
        !project_formatter::formats_kotlin(path)
    } else {
        swift::is_swift(name) && swift::left_to_swiftformat(path)
    }
}

fn nearest(path: &Path, names: &[&str]) -> Option<PathBuf> {
    path.ancestors()
        .skip(1)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|config| config.is_file())
}

fn left_out_by_rustfmt(path: &Path) -> bool {
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    rust::ignored_by_config(&path)
        || nearest(&path, &rust::CONFIGS)
            .and_then(|config| crate::engine::read_text(config).ok())
            .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
            .is_some_and(|table| {
                table.get("disable_all_formatting") == Some(&toml::Value::Boolean(true))
            })
}

fn excluded_by_rubocop(path: &Path) -> bool {
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    let Some(config) = nearest(&path, &[".rubocop.yml"]) else {
        return false;
    };
    let Some(project) = config.parent() else {
        return false;
    };
    excludes(&config, project, &mut BTreeSet::new())
        .unwrap_or_default()
        .iter()
        .any(|(base, pattern)| {
            path.strip_prefix(base).is_ok_and(|rel| {
                globset::GlobBuilder::new(pattern)
                    .literal_separator(true)
                    .build()
                    .is_ok_and(|glob| glob.compile_matcher().is_match(rel))
            })
        })
}

fn strings(value: &Value) -> Vec<String> {
    match value {
        Value::String(one) => vec![one.clone()],
        Value::Sequence(many) => many
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn excludes(
    config: &Path,
    project: &Path,
    seen: &mut BTreeSet<PathBuf>,
) -> Option<Vec<(PathBuf, String)>> {
    if !seen.insert(config.to_path_buf()) {
        return None;
    }
    let settings: Value = serde_yaml_ng::from_str(&crate::engine::read_text(config).ok()?).ok()?;
    let folder = config.parent()?;
    let own_folder = config
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with(".rubocop"));
    let base = if own_folder { folder } else { project };
    let own = settings
        .get("AllCops")
        .and_then(|all| all.get("Exclude"))
        .map(strings);
    let merged = settings
        .get("inherit_mode")
        .and_then(|mode| mode.get("merge"))
        .is_some_and(|keys| strings(keys).iter().any(|key| key == "Exclude"));
    let mut found: Option<Vec<(PathBuf, String)>> = None;
    if own.is_none() || merged {
        for inherited in settings
            .get("inherit_from")
            .map(strings)
            .unwrap_or_default()
        {
            if let Some(more) = excludes(&folder.join(inherited), project, seen) {
                match &mut found {
                    Some(found) if merged => found.extend(more),
                    _ => found = Some(more),
                }
            }
        }
    }
    if let Some(own) = own {
        found
            .get_or_insert_default()
            .extend(own.into_iter().map(|pattern| (base.to_path_buf(), pattern)));
    }
    found
}

pub(crate) fn unavailable(path: &Path, rel: &str) -> Option<Unavailable> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let (needed, language) = by_name(name)?;
    if (needed.available)() || crate::engine::skip_by_name(rel) || left_alone(path, name) {
        return None;
    }
    Some(Unavailable {
        rel: rel.to_owned(),
        needed,
        language,
    })
}

pub(crate) fn report(found: Vec<Unavailable>, write: bool, report: &mut crate::fmt::Report) {
    if !write {
        for file in found {
            report.files += 1;
            report.failed.push(crate::fmt::Failed {
                message: file.reason(),
                path: file.rel,
                missing: None,
            });
        }
        return;
    }
    let skipped: BTreeMap<&str, (&Requirement, &str)> = found
        .iter()
        .map(|file| (file.needed.name, (file.needed, file.language)))
        .collect();
    report
        .notes
        .extend(skipped.into_values().map(|(needed, language)| {
            format!(
                "{} is not installed, so {language} files were not formatted; {}",
                needed.name, needed.install
            )
        }));
}
