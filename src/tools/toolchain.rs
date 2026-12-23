use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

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

fn requirement(path: &Path, name: &str) -> Option<(&'static Requirement, &'static str)> {
    let found = if ruby::is_ruby(name) {
        (&RUBOCOP, "Ruby")
    } else if rust::is_rust(name) {
        (&RUSTFMT, "Rust")
    } else if dart::is_dart(name) {
        (&DART, "Dart")
    } else if kotlin::is_kotlin(name) {
        (&JAVA, "Kotlin")
    } else if swift::is_swift(name) {
        (&SWIFT_FORMAT, "Swift")
    } else {
        return None;
    };
    let wanted = !(found.0.available)()
        && (!kotlin::is_kotlin(name) || project_formatter::formats_kotlin(path))
        && (!swift::is_swift(name) || !swift::left_to_swiftformat(path));
    wanted.then_some(found)
}

pub(crate) fn unavailable(path: &Path, rel: &str) -> Option<Unavailable> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if crate::engine::skip_by_name(rel) {
        return None;
    }
    requirement(path, name).map(|(needed, language)| Unavailable {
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
    let mut skipped: BTreeMap<&str, (&Requirement, BTreeSet<&str>)> = BTreeMap::new();
    for file in found {
        skipped
            .entry(file.needed.name)
            .or_insert_with(|| (file.needed, BTreeSet::new()))
            .1
            .extend([file.language]);
    }
    report
        .notes
        .extend(skipped.into_iter().map(|(name, (needed, languages))| {
            let languages: Vec<&str> = languages.into_iter().collect();
            format!(
                "{name} is not installed, so {} files were not formatted; {}",
                languages.join(" and "),
                needed.install
            )
        }));
}
