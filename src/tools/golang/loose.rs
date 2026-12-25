use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use rayon::prelude::*;

use super::module::Module;
use super::{Linted, go_binary, is_go, is_vetted, skip};
use crate::diagnostic::Severity;
use crate::tools::{FileFailure, Found, Linter};

pub(super) type Folders<'a> = BTreeMap<&'a Path, Vec<&'a Path>>;

pub(super) fn folders<'a>(files: impl IntoIterator<Item = &'a PathBuf>) -> Folders<'a> {
    let mut folders = Folders::new();
    for file in files {
        if let Some(dir) = file.parent() {
            folders.entry(dir).or_default().push(file);
        }
    }
    folders
}

const CONTEXT: &str = "{{with context}}{{.GOOS}} {{.GOARCH}} {{.CgoEnabled}}{{range .BuildTags}} {{.}}{{end}}{{range .ToolTags}} {{.}}{{end}}{{range .ReleaseTags}} {{.}}{{end}}{{end}}";

pub(super) const LIST_CONTEXT: [&str; 5] = ["list", "-find", "-f", CONTEXT, "unsafe"];

pub(super) fn platform_of(output: &std::process::Output) -> Option<rasp_go::Platform> {
    if !output.status.success() {
        return None;
    }
    let context = String::from_utf8_lossy(&output.stdout);
    let mut words = context.split_whitespace();
    let (os, arch, cgo) = (words.next()?, words.next()?, words.next()?);
    let tags = words.map(str::to_owned).collect();
    Some(rasp_go::Platform::exact(os, arch, cgo == "true", tags))
}

pub(super) fn platform() -> &'static rasp_go::Platform {
    static PLATFORM: OnceLock<rasp_go::Platform> = OnceLock::new();
    PLATFORM.get_or_init(|| {
        let outside_modules = go_binary().and_then(|go| {
            let mut command = Command::new(go);
            _ = command
                .args(LIST_CONTEXT)
                .current_dir(std::env::temp_dir())
                .env_remove("PWD")
                .env("GOTOOLCHAIN", "local")
                .env("GOWORK", "off");
            platform_of(&command.output().ok()?)
        });
        outside_modules.unwrap_or_else(|| rasp_go::Platform::named(|name| std::env::var(name).ok()))
    })
}

fn ignored(module: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(module.join("go.mod")).unwrap_or_default();
    let mut paths = Vec::new();
    let mut in_block = false;
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or_default();
        let line = line.replace('(', " ( ");
        let words: Vec<&str> = line.split_whitespace().collect();
        let path = match *words {
            [")", ..] => {
                in_block = false;
                continue;
            }
            ["ignore", "(", ..] => {
                in_block = true;
                continue;
            }
            ["ignore", path, ..] if !in_block => path,
            [path, ..] if in_block => path,
            _ => continue,
        };
        paths.push(path.trim_matches(['"', '`']).to_owned());
    }
    paths
}

fn is_ignored(module: &Path, dir: &Path, ignored: &[String]) -> bool {
    let dir = format!("/{}/", crate::engine::relative(module, dir));
    ignored.iter().any(|path| {
        let path = path.trim_end_matches('/');
        let folder = format!(
            "/{}/",
            path.trim_start_matches("./").trim_start_matches('/')
        );
        if path.starts_with("./") {
            dir.starts_with(&folder)
        } else {
            dir.contains(&folder)
        }
    })
}

pub(super) fn is_left_out(root: &Path, module: Option<&Path>, dir: &Path) -> bool {
    if let Some(module) = module {
        return !is_vetted(module, dir);
    }
    dir.strip_prefix(root).is_ok_and(|dir| {
        dir.components()
            .any(|part| part.as_os_str() == "testdata" || part.as_os_str() == "vendor")
    })
}

fn is_hidden(file: &Path) -> bool {
    name(file).starts_with(['_', '.'])
}

fn name(file: &Path) -> String {
    file.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn siblings(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if is_go(&name(&path)) && path.is_file() {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

struct Folder {
    texts: Vec<(String, String)>,
    not_text: HashSet<String>,
    is_whole: bool,
}

impl Folder {
    fn read(dir: &Path, files: &[&Path]) -> Self {
        let mut folder = Self {
            texts: Vec::new(),
            not_text: HashSet::new(),
            is_whole: true,
        };
        let paths = siblings(dir).unwrap_or_else(|_| {
            folder.is_whole = false;
            files.iter().map(|file| file.to_path_buf()).collect()
        });
        for path in paths {
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    if matches!(text, std::borrow::Cow::Owned(_)) {
                        _ = folder.not_text.insert(name(&path));
                    }
                    folder.texts.push((name(&path), text.into_owned()));
                }
                Err(error) => {
                    folder.is_whole = false;
                    if files.contains(&&*path) {
                        crate::skipped::unread(&path, &error);
                    }
                }
            }
        }
        folder
    }

    fn sources(&self) -> Vec<rasp_go::Source<'_>> {
        self.texts
            .iter()
            .map(|(name, text)| rasp_go::Source { name, text })
            .collect()
    }
}

const NOT_TEXT: &str = "not UTF-8 text";

fn report(
    root: &Path,
    dir: &Path,
    files: &[&Path],
    findings: Option<Vec<rasp_go::Finding>>,
) -> Linted {
    let Some(findings) = findings else {
        let mut linted = Linted::default();
        linted.failed.extend(files.iter().map(|file| FileFailure {
            tool: Linter::Govet.tool(),
            path: crate::engine::relative(root, file),
            reason: "the checks that need no types stopped".to_owned(),
        }));
        return linted;
    };
    let asked: HashSet<String> = files.iter().map(|file| name(file)).collect();
    let found: Vec<Found> = findings
        .into_iter()
        .filter(|finding| asked.contains(&finding.file))
        .map(|finding| Found {
            rule: format!("govet/{}", finding.analyzer),
            severity: Severity::Error,
            path: crate::engine::relative(root, &dir.join(&finding.file)),
            line: finding.line,
            column: finding.column,
            end_line: finding.line,
            end_column: finding.column,
            message: finding.message,
            fixes: Vec::new(),
        })
        .collect();
    found.into()
}

fn gathered(parts: Vec<Linted>) -> Linted {
    let mut all = Linted::default();
    for part in parts {
        all.found.extend(part.found);
        all.failed.extend(part.failed);
        all.skipped.extend(part.skipped);
    }
    all
}

pub(super) fn vet(platform: &rasp_go::Platform, root: &Path, folders: Folders<'_>) -> Linted {
    let folders: Vec<_> = folders.into_iter().collect();
    gathered(
        folders
            .into_par_iter()
            .map(|(dir, mut files)| {
                let mut folder = Folder::read(dir, &files);
                let not_text = std::mem::take(&mut folder.not_text);
                folder.is_whole &= not_text.is_empty();
                folder.texts.retain(|(name, _)| !not_text.contains(name));
                let unread: Vec<&Path> = files
                    .extract_if(.., |file| not_text.contains(&name(file)))
                    .collect();
                let findings = rasp_go::vet_loose(platform, &folder.sources(), folder.is_whole);
                let mut linted = report(root, dir, &files, findings);
                linted
                    .skipped
                    .extend(unread.into_iter().map(|file| skip(root, file, NOT_TEXT)));
                linted
            })
            .collect(),
    )
}

pub(super) fn vet_left_out(
    platform: &rasp_go::Platform,
    root: &Path,
    module: &Path,
    mut folders: Folders<'_>,
) -> Linted {
    let ignored = ignored(module);
    folders.retain(|dir, files| {
        files.retain(|file| !is_hidden(file));
        !files.is_empty() && !is_ignored(module, dir, &ignored)
    });
    let folders: Vec<_> = folders.into_iter().collect();
    gathered(
        folders
            .into_par_iter()
            .map(|(dir, mut files)| {
                let mut folder = Folder::read(dir, &files);
                folder
                    .texts
                    .retain(|(name, _)| !name.starts_with(['_', '.']));
                let mut unread: HashSet<String> = folder
                    .sources()
                    .iter()
                    .filter(|source| !platform.builds(source))
                    .map(|source| source.name.to_owned())
                    .collect();
                unread.retain(|name| folder.not_text.contains(name));
                folder.texts.retain(|(name, _)| !unread.contains(name));
                let skipped: Vec<&Path> = files
                    .extract_if(.., |file| unread.contains(&name(file)))
                    .collect();
                let findings = rasp_go::vet_left_out(platform, &folder.sources());
                let mut linted = report(root, dir, &files, findings);
                linted
                    .skipped
                    .extend(skipped.into_iter().map(|file| skip(root, file, NOT_TEXT)));
                linted
            })
            .collect(),
    )
}

pub(super) fn vet_package(
    platform: &rasp_go::Platform,
    root: &Path,
    folders: Folders<'_>,
) -> Linted {
    let folders: Vec<_> = folders.into_iter().collect();
    gathered(
        folders
            .into_par_iter()
            .map(|(dir, files)| {
                let folder = Folder::read(dir, &files);
                let sources = folder.sources();
                let findings = rasp_go::vet(platform, &sources)
                    .or_else(|| rasp_go::vet_loose(platform, &sources, false));
                report(root, dir, &files, findings)
            })
            .collect(),
    )
}

pub(super) fn refused(
    module: &Module<'_>,
    sources: &[&PathBuf],
    built: &HashSet<PathBuf>,
) -> BTreeSet<PathBuf> {
    let mut refused = BTreeSet::new();
    let loaded: HashSet<&Path> = built.iter().filter_map(|file| file.parent()).collect();
    let ignored = ignored(module.dir);
    for file in sources {
        let Some(dir) = file.parent().map(dunce::simplified) else {
            continue;
        };
        let is_known = loaded.contains(dir) || refused.contains(dir);
        if !is_known && !is_ignored(module.dir, dir, &ignored) && is_buildable(module, file) {
            _ = refused.insert(dir.to_path_buf());
        }
    }
    refused
}

fn is_buildable(module: &Module<'_>, file: &Path) -> bool {
    let name = name(file);
    !name.starts_with(['_', '.'])
        && std::fs::read_to_string(file).is_ok_and(|text| {
            if text.contains("\"C\"") {
                return false;
            }
            let source = rasp_go::Source {
                name: &name,
                text: &text,
            };
            module.platform().builds(&source)
        })
}

pub(super) fn is_built(platform: &rasp_go::Platform, root: &Path, path: &str) -> bool {
    let path = root.join(path);
    std::fs::read_to_string(&path).is_ok_and(|text| {
        let source = rasp_go::Source {
            name: &name(&path),
            text: &text,
        };
        platform.builds(&source)
    })
}
