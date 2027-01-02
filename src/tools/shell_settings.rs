use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Result, anyhow};
use rasp_shell_lint::{Problem, Setting, Settings, SettingsFile};

use crate::config::Home;
use crate::diagnostic::Severity;
use crate::fmt::editorconfig::EditorConfig;

const NAMES: [&str; 2] = [".shellcheckrc", "shellcheckrc"];
const FOR_EDITORS: &str = ".editorconfig";
const PREFIX: &str = "shellcheck.";
const OPTIONS: &str = "SHELLCHECK_OPTS";

struct ForEditors {
    path: PathBuf,
    text: String,
    config: EditorConfig,
}

#[derive(Default)]
struct Folder {
    own: Option<PathBuf>,
    for_editors: Option<ForEditors>,
}

pub(super) struct Chosen {
    pub(super) settings: Settings,
    pub(super) problems: Vec<Misread>,
}

pub(super) struct Misread {
    pub(super) path: PathBuf,
    pub(super) text: String,
    pub(super) problem: Problem,
}

pub(super) struct Lookup {
    options: Settings,
    file: SettingsFile,
    shared: Vec<PathBuf>,
    personal: Option<ForEditors>,
    folders: Mutex<HashMap<PathBuf, Arc<Folder>>>,
}

pub(super) fn from_options() -> Result<(Settings, SettingsFile)> {
    let mut settings = Settings::default();
    let options = std::env::var_os(OPTIONS).unwrap_or_default();
    let file = settings
        .read_options(&options.to_string_lossy())
        .map_err(|reason| anyhow!("{OPTIONS} cannot be used: {reason}"))?;
    Ok((settings, file))
}

pub(super) fn named_by_options() -> Option<PathBuf> {
    match from_options() {
        Ok((_, SettingsFile::Named(path))) => Some(path),
        _ => None,
    }
}

impl Lookup {
    pub(super) fn new((options, file): (Settings, SettingsFile)) -> Self {
        let home = std::env::home_dir();
        let shared = ["XDG_CONFIG_HOME", "APPDATA"]
            .into_iter()
            .filter_map(|name| std::env::var_os(name).filter(|value| !value.is_empty()))
            .map(PathBuf::from)
            .chain(home.as_ref().map(|home| home.join(".config")));
        let shared: Vec<PathBuf> = shared.collect();
        let personal = shared
            .iter()
            .find_map(|folder| ForEditors::read(folder.join("editorconfig.ini")));
        let own = home.map(|home| home.join(".shellcheckrc"));
        Self {
            options,
            file,
            personal,
            shared: own
                .into_iter()
                .chain(shared.iter().map(|folder| folder.join("shellcheckrc")))
                .filter(|path| rasp_write::is_there(path))
                .collect(),
            folders: Mutex::default(),
        }
    }

    fn folder(&self, path: &Path) -> Arc<Folder> {
        let known = |folders: &HashMap<PathBuf, Arc<Folder>>| folders.get(path).map(Arc::clone);
        let folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(folder) = known(&folders) {
            return folder;
        }
        drop(folders);
        let folder = Arc::new(Folder::read(path));
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        drop(folders.insert(path.to_path_buf(), Arc::clone(&folder)));
        folder
    }

    pub(super) fn of(&self, file: &Path) -> Chosen {
        let mut settings = self.options.clone();
        let mut problems = Vec::new();
        if self.file == SettingsFile::Unused {
            return Chosen { settings, problems };
        }
        let above = file.ancestors().skip(1);
        let folders: Vec<Arc<Folder>> = above.map(|folder| self.folder(folder)).collect();
        let is_top = |folder: &Arc<Folder>| {
            let config = folder.for_editors.as_ref();
            config.is_some_and(|config| config.config.root)
        };
        let top = folders.iter().position(is_top);
        let below = top.map_or(folders.len(), |top| top + 1);
        let for_editors = folders
            .iter()
            .take(below)
            .rev()
            .filter_map(|folder| folder.for_editors.as_ref());
        for config in self
            .personal
            .iter()
            .filter(|_| top.is_none())
            .chain(for_editors)
        {
            problems.extend(config.apply(file, &mut settings));
        }
        let own = match &self.file {
            SettingsFile::Named(path) => Some(path.clone()),
            _ => folders
                .iter()
                .find_map(|folder| folder.own.clone())
                .or_else(|| self.shared.first().cloned()),
        };
        if let Some(path) = own
            && let Some(bytes) = rasp_write::own_file(&path)
        {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let found = settings.read_rc(&text);
            problems.extend(found.into_iter().map(|problem| Misread {
                path: path.clone(),
                text: text.clone(),
                problem,
            }));
        }
        let is_useless = |misread: &Misread| misread.problem.is_fatal();
        if problems.iter().any(is_useless) {
            problems.retain(is_useless);
            settings = self.options.clone();
        }
        settings.external_sources |= self.options.external_sources;
        settings.extended_analysis &= self.options.extended_analysis;
        Chosen { settings, problems }
    }
}

impl Folder {
    fn read(path: &Path) -> Self {
        Self {
            own: NAMES
                .into_iter()
                .map(|name| path.join(name))
                .find(|path| rasp_write::is_there(path)),
            for_editors: ForEditors::read(path.join(FOR_EDITORS)),
        }
    }
}

impl ForEditors {
    fn read(path: PathBuf) -> Option<Self> {
        if !rasp_write::is_there(&path) {
            return None;
        }
        let text = rasp_write::own_text(&path)?;
        let config = EditorConfig::parse(&text, path.parent()?)?;
        Some(Self { path, text, config })
    }

    fn apply(&self, file: &Path, settings: &mut Settings) -> Vec<Misread> {
        let named = crate::fmt::editorconfig::properties(file, [&self.config]);
        let own = named
            .into_iter()
            .filter_map(|(key, value)| Some((key.strip_prefix(PREFIX)?, value)));
        let mut problems = Vec::new();
        for (key, value) in own {
            let setting = Setting::new(key, value.trim_matches(['"', '\'']));
            let problem = match setting {
                Ok(Setting::Unknown(_)) => Problem::unknown(key, self.place(key)),
                Ok(setting) => {
                    settings.apply(&setting);
                    continue;
                }
                Err(reason) => Problem::fatal(self.place(key), &reason),
            };
            problems.push(Misread {
                path: self.path.clone(),
                text: self.text.clone(),
                problem,
            });
        }
        problems
    }

    fn place(&self, key: &str) -> usize {
        let name = format!("{PREFIX}{key}");
        self.text.to_ascii_lowercase().rfind(&name).unwrap_or(0)
    }
}

pub(super) fn codes_without_a_rule(homes: &[Arc<Home>]) -> Vec<String> {
    let mut told = Vec::new();
    for home in homes {
        let config = &home.config;
        let all = config
            .overrides
            .iter()
            .map(|part| &part.rules)
            .chain([&config.rules]);
        let missing: BTreeSet<&str> = all
            .flatten()
            .filter(|(_, setting)| setting.level() != Some(Severity::Off))
            .map(|(name, _)| name.as_str())
            .filter(|name| is_without_a_rule(name))
            .collect();
        told.extend(missing.into_iter().map(|name| {
            format!(
                "`{name}` in {} has no effect: rasp has no rule for it",
                home.shown_file()
            )
        }));
    }
    told
}

fn is_without_a_rule(name: &str) -> bool {
    let number = |code: &str| code.strip_prefix("SC").and_then(|code| code.parse().ok());
    let is_missing = |code| {
        number(code)
            .and_then(rasp_shell_lint::rules::rule)
            .is_none()
    };
    match name.split_once('/') {
        Some(("shellcheck", code)) => is_missing(code),
        Some(("hadolint", code)) => code.starts_with("SC") && is_missing(code),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use rasp_shell_lint::{Dialect, Settings, SettingsFile};

    use super::{Chosen, Lookup};

    fn chosen(files: &[(&str, &str)], options: &str) -> Chosen {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join(".editorconfig"), "root = true\n").unwrap();
        for (name, text) in files {
            std::fs::write(root.join(name), text).unwrap();
        }
        let mut settings = Settings::default();
        let file = settings.read_options(options).unwrap();
        Lookup {
            shared: Vec::new(),
            personal: None,
            ..Lookup::new((settings, file))
        }
        .of(&root.join("sub/a.sh"))
    }

    fn turned_off(files: &[(&str, &str)]) -> Vec<u16> {
        let settings = chosen(files, "").settings;
        let codes = [2006, 2034, 2086, 2154];
        let off = codes.into_iter().filter(|code| !settings.reports(*code));
        off.collect()
    }

    #[test]
    fn settings_for_editors_add_up_from_the_outside_in() {
        let outer = "root=true\n[*]\nshellcheck.disable = SC2086\n[*.sh]\nshellcheck.disable = \"SC2006\"\n[*.bash]\nshellcheck.disable=SC2154\n";
        assert_eq!(turned_off(&[(".editorconfig", outer)]), [2006]);
        let inner = "[a.sh]\nshellcheck.disable=SC2034\n";
        assert_eq!(
            turned_off(&[(".editorconfig", outer), ("sub/.editorconfig", inner)]),
            [2006, 2034]
        );
        let top = "root=true\n[a.sh]\nshellcheck.disable=SC2034\n";
        assert_eq!(
            turned_off(&[
                (".editorconfig", outer),
                ("sub/.editorconfig", top),
                (".shellcheckrc", "disable=SC2154\n")
            ]),
            [2034, 2154]
        );
    }

    #[test]
    fn the_nearest_settings_file_is_the_only_one() {
        assert_eq!(
            turned_off(&[
                (".shellcheckrc", "disable=SC2086\n"),
                ("sub/shellcheckrc", "disable=SC2034\n")
            ]),
            [2034]
        );
    }

    #[test]
    fn one_wrong_line_leaves_all_settings_out() {
        let found = chosen(
            &[
                (
                    ".editorconfig",
                    "root=true\n[*]\nshellcheck.disable=SC2086\nshellcheck.foo=1\n",
                ),
                (".shellcheckrc", "disable=SC2034\ndisable=foo\n"),
            ],
            "-e SC2006",
        );
        assert!(!found.settings.reports(2006) && found.settings.reports(2086));
        let codes: Vec<u16> = found.problems.iter().map(|one| one.problem.code).collect();
        assert_eq!(codes, [1134]);
        let found = chosen(
            &[(".editorconfig", "root=true\n[*]\nshellcheck.foo=1\n")],
            "",
        );
        let place = found.problems.first().map(|one| one.problem.start);
        assert_eq!(place, Some(14));
    }

    #[test]
    fn options_win_over_files() {
        let files = [(".shellcheckrc", "shell=sh\nexternal-sources=false\n")];
        let found = chosen(&files, "-s bash -x").settings;
        assert_eq!(found.dialect, Some(Dialect::Bash));
        assert_eq!(found.usual_dialect, Some(Dialect::Sh));
        assert!(found.external_sources);
        assert_eq!(chosen(&files, "--norc").settings.usual_dialect, None);
        assert_eq!(
            Settings::default().read_options("--norc"),
            Ok(SettingsFile::Unused)
        );
    }
}
