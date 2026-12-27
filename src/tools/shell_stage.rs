use std::cell::Cell;
use std::collections::{BTreeSet, HashSet};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};

use anyhow::{Context as _, Result};
use rayon::prelude::*;

use super::shell::SHELLCHECK;
use super::shell_sources::{CONFIGS, Library};
use crate::child::{Limits, Scratch};
use crate::confined::Confined;

pub(super) struct Stage {
    _scratch: Scratch,
    top: PathBuf,
    root: PathBuf,
    launch: PathBuf,
    shellcheck: Confined,
}

impl Stage {
    pub(super) fn new(project: &Path, library: &Library) -> Option<Self> {
        let project = dunce::canonicalize(project).ok()?;
        let scratch = Scratch::new().ok()?;
        let top = dunce::canonicalize(scratch.path()).ok()?;
        let launch = std::path::absolute(SHELLCHECK.binary().ok()?).ok()?;
        let program = dunce::canonicalize(&launch).ok()?;
        if top.ancestors().any(has_config) {
            return None;
        }
        let root = top.join(project.strip_prefix("/").ok()?);
        std::fs::create_dir_all(&root).ok()?;
        let stage = Self {
            _scratch: scratch,
            shellcheck: Confined {
                folder: top.clone(),
                program,
            },
            top,
            root,
            launch,
        };
        let version = stage.run(&["--version".to_owned()], Limits::per_file(1));
        let names_itself =
            |output: &Output| output.status.success() && output.stdout.starts_with(b"ShellCheck");
        if !version.as_ref().is_ok_and(names_itself) {
            return None;
        }
        stage.mirror(&project, library)?;
        Some(stage)
    }

    fn mirror(&self, project: &Path, library: &Library) -> Option<()> {
        let here = Here::new(project)?;
        let leaves = |folder: &&String| {
            let folder = dunce::canonicalize(project.join(folder));
            folder.is_ok_and(|folder| !folder.starts_with(project))
        };
        if library.searches().iter().any(leaves) {
            return None;
        }
        let folders: BTreeSet<&Path> = library
            .scripts
            .iter()
            .flat_map(|script| Path::new(&script.rel).ancestors().skip(1))
            .collect();
        let mut names: HashSet<String> = HashSet::new();
        let above = project.ancestors().skip(1).map(Path::to_path_buf);
        for folder in folders
            .iter()
            .map(|folder| project.join(folder))
            .chain(above)
        {
            let copy = self.top.join(folder.strip_prefix("/").ok()?);
            std::fs::create_dir_all(&copy).ok()?;
            for text in copy_configs(&folder, &copy).ok()? {
                if is_encoded(&text) {
                    return None;
                }
                let text = unquoted(&text);
                if !here.knows(&text) {
                    return None;
                }
                names.extend(names_in(&text));
            }
        }
        let texts: Option<Vec<HashSet<String>>> = library
            .scripts
            .par_iter()
            .map(|script| {
                let bytes = rasp_write::read(&project.join(&script.rel)).ok()?;
                std::fs::write(self.root.join(&script.rel), &bytes).ok()?;
                let text = String::from_utf8_lossy(&bytes);
                let encoded = is_encoded(&text);
                let text = unquoted(&text);
                let known = !encoded && here.knows(&text);
                known.then(|| names_in(&text))
            })
            .collect();
        names.extend(texts?.into_iter().flatten());
        self.mirror_folders(project, library, folders, &names)
    }

    fn mirror_folders(
        &self,
        project: &Path,
        library: &Library,
        folders: BTreeSet<&Path>,
        names: &HashSet<String>,
    ) -> Option<()> {
        let scripts = library.scripts.iter().map(|script| script.size).sum();
        let most = most_folders(folders.len(), scripts);
        let mut links = Vec::new();
        let mut outside = Outside {
            project,
            names,
            seen: HashSet::new(),
        };
        let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
        let mut pending: Vec<PathBuf> = folders.into_iter().map(Path::to_path_buf).collect();
        while let Some(folder) = pending.pop() {
            if !seen.insert(folder.clone()) {
                continue;
            }
            if seen.len() > most {
                return None;
            }
            pending.extend(folder.parent().map(Path::to_path_buf));
            let entries = rasp_write::list(&project.join(&folder)).ok()?;
            _ = project.join(&folder).join("..").metadata().ok()?;
            for entry in entries {
                let kind = entry.file_type().ok()?;
                let name = entry.file_name();
                let below = folder.join(&name);
                let mentioned = is_mentioned(&name, names);
                if kind.is_dir() {
                    pending.extend(mentioned.then_some(below));
                } else if kind.is_symlink() {
                    match follow_link(library, &below, &mut outside)? {
                        Link::Nowhere => {}
                        Link::Script(target) => links.push((target, below)),
                        Link::Folder(target) => {
                            pending.push(target.clone());
                            links.push((target, below));
                        }
                    }
                }
            }
        }
        for folder in seen {
            std::fs::create_dir_all(self.root.join(folder)).ok()?;
        }
        for (target, link) in links {
            std::os::unix::fs::symlink(self.root.join(target), self.root.join(link)).ok()?;
        }
        Some(())
    }

    pub(super) fn run(&self, args: &[String], limits: Limits) -> Result<Output> {
        let mut command = Command::new(&self.launch);
        let stdin = rasp_write::once_a_file_is_free(|| std::fs::File::open(&self.root))?;
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("LC_ALL", "C.UTF-8")
            .env("HOME", &self.top)
            .env("XDG_CONFIG_HOME", &self.top)
            .stdin(Stdio::from(stdin));
        let mut output = crate::child::output_confined(&mut command, &self.shellcheck, limits)
            .with_context(|| format!("cannot run {}", self.launch.display()))?;
        let copy = self.top.to_string_lossy();
        let message = String::from_utf8_lossy(&output.stderr).replace(&*copy, "");
        output.stderr = message.into_bytes();
        Ok(output)
    }

    pub(super) fn original(&self, copy: &str) -> Option<String> {
        let below = Path::new(copy).strip_prefix(&self.top).ok()?;
        Some(Path::new("/").join(below).to_str()?.to_owned())
    }
}

const MOST_FOLDERS: usize = 20_000;

const BYTES_PER_FOLDER: usize = 256;

fn most_folders(with_scripts: usize, script_bytes: usize) -> usize {
    let worth = script_bytes.div_euclid(BYTES_PER_FOLDER);
    MOST_FOLDERS.min(
        with_scripts
            .saturating_mul(4)
            .saturating_add(worth)
            .saturating_add(1_000),
    )
}

const MOST_FOLDERS_OUTSIDE: usize = 2_000;

enum Link {
    Nowhere,
    Script(PathBuf),
    Folder(PathBuf),
}

fn follow_link(library: &Library, link: &Path, outside: &mut Outside<'_>) -> Option<Link> {
    let project = outside.project;
    let Ok(target) = dunce::canonicalize(project.join(link)) else {
        return Some(Link::Nowhere);
    };
    let is_folder = target.is_dir();
    let Ok(rel) = target.strip_prefix(project) else {
        let mentioned = link
            .file_name()
            .is_some_and(|name| is_mentioned(name, outside.names));
        let returns = is_folder && mentioned && outside.leads_back(target);
        return (!returns).then_some(Link::Nowhere);
    };
    Some(if is_folder {
        Link::Folder(rel.to_path_buf())
    } else if rel.to_str().is_some_and(|rel| library.is_script(rel)) {
        Link::Script(rel.to_path_buf())
    } else {
        Link::Nowhere
    })
}

fn is_mentioned(name: &OsStr, names: &HashSet<String>) -> bool {
    name.to_str()
        .is_none_or(|name| names.contains(name) || !name.chars().all(is_plain))
}

struct Outside<'a> {
    project: &'a Path,
    names: &'a HashSet<String>,
    seen: HashSet<PathBuf>,
}

impl Outside<'_> {
    fn leads_back(&mut self, folder: PathBuf) -> bool {
        let mut pending = vec![folder];
        while let Some(folder) = pending.pop() {
            if folder.starts_with(self.project) || self.seen.len() > MOST_FOLDERS_OUTSIDE {
                return true;
            }
            if !self.seen.insert(folder.clone()) {
                continue;
            }
            pending.extend(folder.parent().map(Path::to_path_buf));
            let entries = match rasp_write::list(&folder) {
                Ok(entries) => entries,
                Err(error) if is_shut(&error) => Vec::new(),
                Err(_) => return true,
            };
            for entry in entries
                .into_iter()
                .filter(|entry| is_mentioned(&entry.file_name(), self.names))
            {
                let real = dunce::canonicalize(entry.path());
                pending.extend(
                    real.ok()
                        .filter(|real| real.starts_with(self.project) || real.is_dir()),
                );
            }
        }
        false
    }
}

fn is_shut(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::PermissionDenied || rasp_write::is_absent(error)
}

fn is_plain(c: char) -> bool {
    c.is_alphanumeric() || "_-.+@%~".contains(c)
}

fn is_encoded(text: &str) -> bool {
    let codes = |line: &str| {
        line.split("$'").skip(1).any(|rest| {
            rest.split('\\')
                .skip(1)
                .any(|code| code.starts_with(|c: char| c.is_ascii_digit() || "xuUc".contains(c)))
        })
    };
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#') || line.contains("shellcheck"))
        .filter(|line| super::shell_sources::may_source(line))
        .any(|line| line.contains('\u{fffd}') || codes(line))
}

fn unquoted(text: &str) -> String {
    let mut joined = String::with_capacity(text.len());
    for line in text.lines() {
        let continued = line.strip_suffix('\\');
        joined.push_str(continued.unwrap_or(line));
        if continued.is_none() || line.trim_start().starts_with('#') {
            joined.push('\n');
        }
    }
    joined.replace(['"', '\'', '\\'], "")
}

struct Here<'a> {
    project: &'a Path,
    first: &'a str,
    depth: usize,
}

impl<'a> Here<'a> {
    fn new(project: &'a Path) -> Option<Self> {
        Some(Self {
            project,
            first: project.components().nth(1)?.as_os_str().to_str()?,
            depth: project.components().count(),
        })
    }

    fn knows(&self, text: &str) -> bool {
        let left = Cell::new(MOST_LOOKUPS);
        text.lines().all(|line| self.is_known(line, &left))
    }

    fn is_known(&self, line: &str, left: &Cell<usize>) -> bool {
        let start = line.trim_start();
        if start.starts_with('#') && !line.contains("shellcheck") {
            return true;
        }
        let sources = super::shell_sources::may_source(line);
        let may_end_a_path = start.starts_with(|c| ")}`./".contains(c));
        if !sources && !may_end_a_path {
            return true;
        }
        let returns = line.matches("../").count() >= self.depth
            && (line.contains(self.first) || line.contains("source-path"));
        let odd = returns || line.contains("shellcheckrc") || names_a_device(line);
        !(sources && odd || self.is_entered_by(line, sources, left))
    }

    fn is_entered_by(&self, line: &str, sources: bool, left: &Cell<usize>) -> bool {
        line.match_indices('/').any(|(at, _)| {
            let (before, rest) = line.split_at(at);
            if before.ends_with('/') {
                return false;
            }
            let below = rest.trim_start_matches('/');
            if before.ends_with("..") {
                let mut above = self.project.ancestors().skip(1);
                return above.any(|folder| self.is_reached(folder, below, left));
            }
            let absolute = sources && !before.ends_with(|c| is_plain(c) || "/})".contains(c));
            absolute && self.is_reached(Path::new("/"), below, left)
        })
    }

    fn is_reached(&self, from: &Path, below: &str, left: &Cell<usize>) -> bool {
        let mut name = 0;
        for (at, c) in below.char_indices().chain([(below.len(), '/')]) {
            if at - name > LONGEST_NAME {
                return false;
            }
            if c != '/' && is_plain(c) {
                continue;
            }
            let path = from.join(below.get(..at).unwrap_or_default());
            if path.starts_with(self.project) {
                return from.parent().is_none();
            }
            if left.get() == 0 {
                return true;
            }
            left.set(left.get() - 1);
            match dunce::canonicalize(&path) {
                Ok(real) if real.starts_with(self.project) => return true,
                Err(_) if c == '/' => return false,
                _ => {}
            }
            if c == '/' {
                name = at + 1;
            }
        }
        false
    }
}

fn names_a_device(line: &str) -> bool {
    let word = line.match_indices("source").map(|(at, _)| at).find(|at| {
        let before = line.split_at(*at).0;
        !before.ends_with(|c: char| c.is_alphanumeric() || c == '_')
    });
    let dot = super::shell_sources::dot_command(line);
    let Some((_, sourced)) = [word, dot]
        .into_iter()
        .flatten()
        .min()
        .and_then(|at| line.split_at_checked(at))
    else {
        return false;
    };
    ["/dev/", "/proc/"].iter().any(|folder| {
        sourced.match_indices(folder).any(|(at, _)| {
            let (before, rest) = sourced.split_at(at);
            let known = ["/dev/null", "/dev/stdin", "/dev/tty", "/dev/zero"];
            !known.iter().any(|device| rest.starts_with(device))
                && !before.trim_end().ends_with(['<', '>'])
        })
    })
}

const MOST_LOOKUPS: usize = 10_000;

const LONGEST_NAME: usize = 255;

fn names_in(text: &str) -> HashSet<String> {
    text.split(|c| !is_plain(c))
        .filter(|name| {
            let mut parts = Path::new(name).components();
            matches!(parts.next(), Some(Component::Normal(_)))
        })
        .map(str::to_owned)
        .collect()
}

fn has_config(folder: &Path) -> bool {
    CONFIGS
        .iter()
        .any(|name| folder.join(name).symlink_metadata().is_ok())
}

fn copy_configs(from: &Path, to: &Path) -> std::io::Result<Vec<String>> {
    let mut texts = Vec::new();
    for name in CONFIGS {
        let config = from.join(name);
        if config.symlink_metadata().is_ok() {
            let bytes = rasp_write::read(&config)?;
            std::fs::write(to.join(name), &bytes)?;
            texts.push(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    Ok(texts)
}

#[cfg(test)]
mod tests {

    use super::{Here, MOST_FOLDERS, most_folders, names_in, unquoted};

    #[test]
    fn many_long_scripts_are_worth_a_copy_of_more_folders() {
        assert_eq!(most_folders(10, 100), 1_040);
        assert!(most_folders(100, 1_900_000) > 6_200);
        assert_eq!(most_folders(1, usize::MAX), MOST_FOLDERS);
        assert_eq!(most_folders(usize::MAX, 1), MOST_FOLDERS);
    }

    #[test]
    fn every_folder_a_script_names_is_known() {
        let text = ". \"$D/bi\"n/../'my lib'/x-1.0/a.sh\nb\\\nin2 =c/..";
        let mut names: Vec<String> = names_in(&unquoted(text)).into_iter().collect();
        names.sort_unstable();
        assert_eq!(
            names,
            ["D", "a.sh", "bin", "bin2", "c", "lib", "my", "x-1.0"]
        );
    }

    #[test]
    fn a_source_that_comes_back_from_outside_is_told() {
        let above = tempfile::tempdir().unwrap();
        let above = dunce::canonicalize(above.path()).unwrap();
        let project = above.join("x");
        std::fs::create_dir_all(&project).unwrap();
        let here = Here::new(&project).unwrap();
        let (project, up) = (project.display(), "../".repeat(here.depth));
        for line in [
            &format!(
                ". {up}{}/lib.sh",
                project.to_string().trim_start_matches('/')
            ),
            &format!(". {project}/lib.sh"),
            ". ./.shellcheckrc",
            ". /dev/fd/2",
            "x && source /dev/fd/2",
            "case $1 in a). /dev/fd/2;; esac",
            ".>/dev/null /dev/fd/2",
            &unquoted("# options \\\n. /dev/fd/2"),
            &format!("# shellcheck source-path={up}etc"),
        ] {
            assert!(!here.knows(line), "{line}");
        }
        for line in [
            ". ../x/lib.sh",
            &format!(". {up}etc/passwd"),
            &format!("cd {project}"),
            "# as with . /dev/fd/63",
            ". ./x 2>/dev/fd/9 < /dev/fd/8",
            "run a.framework/Resources/bin /dev/disk8s1",
            "shellcheck --rcfile=.shellcheckrc",
        ] {
            assert!(here.knows(line), "{line}");
        }
    }
}
