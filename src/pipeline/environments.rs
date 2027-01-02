use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE;
use sha2::{Digest as _, Sha256};

use super::cache::Content;
use super::programs::{homes_of, listed, name_of, packages_in, variable};

const SIGN: &str = "pyvenv.cfg";
const VERSIONS: [&str; 2] = ["version", "version_info"];
const FOLDERS_INSIDE: usize = 3;
const MANIFESTS: [&str; 8] = [
    ".mypy.ini",
    "Pipfile",
    "mypy.ini",
    "pyproject.toml",
    "pyrightconfig.json",
    "requirements.txt",
    "setup.cfg",
    "setup.py",
];
const SETTINGS: [&str; 5] = [
    ".mypy.ini",
    "mypy.ini",
    "pyproject.toml",
    "pyrightconfig.json",
    "setup.cfg",
];
const CHOSEN_FOR_UV: &str = "UV_PROJECT_ENVIRONMENT";
const SOURCES: [&str; 2] = [".py", ".pyi"];

static KNOWN: Mutex<BTreeMap<PathBuf, Arc<[u8]>>> = Mutex::new(BTreeMap::new());

pub(super) fn forget() {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

pub(super) fn has_python(read: &[(&Path, &Content)]) -> bool {
    let mut files = read.iter().flat_map(|(_, content)| &content.files);
    files.any(|file| SOURCES.iter().any(|end| file.ends_with(end)))
}

fn is_one(folder: &Path) -> bool {
    folder.join(SIGN).is_file()
}

fn around(path: &Path) -> Option<PathBuf> {
    let folders = path.ancestors().take(FOLDERS_INSIDE);
    folders.map(Path::to_path_buf).find(|at| is_one(at))
}

fn homes_of_the_managers() -> Vec<PathBuf> {
    let home = std::env::home_dir();
    let below_home = |folder: &str| home.as_ref().map(|home| home.join(folder));
    let caches = variable("POETRY_CACHE_DIR")
        .or_else(|| Some(variable("XDG_CACHE_HOME")?.join("pypoetry")))
        .into_iter()
        .chain(below_home(".cache/pypoetry"))
        .chain(below_home("Library/Caches/pypoetry"))
        .chain(variable("LOCALAPPDATA").map(|home| home.join("pypoetry").join("Cache")));
    caches
        .map(|cache| cache.join("virtualenvs"))
        .chain(variable("POETRY_VIRTUALENVS_PATH"))
        .chain(variable("WORKON_HOME"))
        .chain(below_home(".local/share/virtualenvs"))
        .chain(below_home(".virtualenvs"))
        .collect()
}

fn sign_of(path: &Path) -> String {
    let digest = Sha256::digest(path.to_string_lossy().as_bytes());
    let sign = URL_SAFE.encode(digest);
    format!("-{}", sign.get(..8).unwrap_or(&sign))
}

fn of_the_managers(homes: &[PathBuf], folders: &BTreeSet<PathBuf>) -> Vec<PathBuf> {
    let real = folders.iter().filter_map(|at| dunce::canonicalize(at).ok());
    let signs: Vec<String> = real
        .flat_map(|at| [sign_of(&at), sign_of(&at.join("Pipfile"))])
        .collect();
    homes
        .iter()
        .flat_map(|home| listed(home))
        .filter(|at| {
            let name = name_of(at);
            signs.iter().any(|sign| name.contains(sign.as_str()))
        })
        .collect()
}

const FOLDER_OF_THE_SETTINGS: &str = "MYPY_CONFIG_FILE_DIR";

const OF_MYPY: [&str; 2] = ["[mypy]", "[tool.mypy]"];
const OF_PYRIGHT: [&str; 2] = ["[tool.basedpyright]", "[tool.pyright]"];

fn values_in<'a>(text: &'a str, sections: &[&str], name: &str) -> impl Iterator<Item = &'a str> {
    let mut is_inside = false;
    text.lines().filter_map(move |line| {
        let line = line.split(" #").next()?.trim();
        if line.starts_with('[') && line.ends_with(']') {
            is_inside = sections.contains(&line);
            return None;
        }
        let (before, value) = line.split_once(['=', ':'])?;
        let is_it = is_inside && before.trim().eq_ignore_ascii_case(name);
        is_it.then(|| value.trim().trim_matches(['"', '\'']))
    })
}

fn expanded(text: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let home = || Some(std::env::home_dir()?.to_string_lossy().into_owned());
    let after_home = text
        .strip_prefix('~')
        .filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\']));
    let (mut all, mut rest) = match after_home.zip(after_home.and_then(|_| home())) {
        Some((rest, home)) => (home, rest),
        None => (String::new(), text),
    };
    while let Some((before, after)) = rest.split_once('$') {
        all.push_str(before);
        let in_braces = after
            .strip_prefix('{')
            .and_then(|name| name.split_once('}'));
        let (name, left) = in_braces.unwrap_or_else(|| {
            let is_in_a_name = |sign: char| sign.is_ascii_alphanumeric() || sign == '_';
            let end = after.find(|sign| !is_in_a_name(sign));
            after
                .split_at_checked(end.unwrap_or(after.len()))
                .unwrap_or((after, ""))
        });
        match value(name) {
            Some(value) => all.push_str(&value),
            None => {
                all.push('$');
                rest = after;
                continue;
            }
        }
        rest = left;
    }
    all + rest
}

fn named_for_pyright(folder: &Path, settings: &Path, text: &str) -> Option<PathBuf> {
    let is_json = settings.extension().is_some_and(|end| end == "json");
    let json = is_json.then(|| crate::lenient_json::parse(text)).flatten();
    let value = |name: &str| match &json {
        Some(json) => Some(json.get(name)?.as_str()?.to_owned()),
        None => values_in(text, &OF_PYRIGHT, name)
            .next()
            .map(ToOwned::to_owned),
    };
    let (place, name) = (value("venvPath"), value("venv"));
    if place.is_none() && name.is_none() {
        return None;
    }
    let place = expanded(&place.unwrap_or_default(), |_| None);
    Some(folder.join(place).join(name.unwrap_or_default()))
}

fn may_be_settings(path: &Path) -> bool {
    let end = path.extension().and_then(|end| end.to_str());
    matches!(end, Some("cfg" | "ini" | "json" | "toml"))
}

fn homes_of_python(python: &Path) -> Vec<PathBuf> {
    match around(python) {
        Some(environment) => vec![environment],
        None if python.is_file() => homes_of(python),
        None => Vec::new(),
    }
}

pub(super) struct Places<'a> {
    pub(super) dir: &'a Path,
    pub(super) top: &'a Path,
    pub(super) set: &'a BTreeMap<String, String>,
    pub(super) words: Vec<&'a str>,
    pub(super) read: &'a [(&'a Path, &'a Content)],
    pub(super) needs_python: bool,
}

impl Places<'_> {
    fn named_in(&self, settings: &Path, starts: &[PathBuf]) -> Vec<PathBuf> {
        let folder = settings.parent().unwrap_or(self.dir);
        let Ok(text) = rasp_write::read_to_string(settings) else {
            return Vec::new();
        };
        let value = |name: &str| {
            if name == FOLDER_OF_THE_SETTINGS {
                return Some(folder.to_string_lossy().into_owned());
            }
            let set = self.set.get(name).cloned();
            set.or_else(|| std::env::var(name).ok())
        };
        let pythons = values_in(&text, &OF_MYPY, "python_executable");
        let mut found = Vec::new();
        for python in pythons.map(|python| expanded(python, value)) {
            let places = starts.iter().map(|start| start.join(&python));
            found.extend(places.flat_map(|python| homes_of_python(&python)));
        }
        let of_pyright = named_for_pyright(folder, settings, &text);
        found.extend(of_pyright.filter(|environment| environment.is_dir()));
        found
    }

    fn found(&self) -> BTreeSet<PathBuf> {
        let named: Vec<PathBuf> = self.words.iter().map(|word| self.dir.join(word)).collect();
        let mut found: BTreeSet<PathBuf> = named.iter().filter_map(|path| around(path)).collect();
        if !self.needs_python {
            return found;
        }
        let above = self.dir.ancestors();
        let above = above.take_while(|folder| folder.starts_with(self.top));
        let mut folders: BTreeSet<PathBuf> = above.map(Path::to_path_buf).collect();
        let mut starts: Vec<PathBuf> = named.iter().filter(|at| at.is_dir()).cloned().collect();
        folders.extend(starts.iter().cloned());
        starts.push(self.dir.to_path_buf());
        for (dir, content) in self.read {
            let manifests = content.files.iter().filter(|file| {
                let name = file.rsplit('/').next().unwrap_or(file);
                MANIFESTS.contains(&name)
            });
            folders
                .extend(manifests.filter_map(|file| Some(dir.join(file).parent()?.to_path_buf())));
        }
        let usual = folders
            .iter()
            .flat_map(|folder| SETTINGS.map(|name| folder.join(name)));
        let settings: BTreeSet<PathBuf> = named
            .into_iter()
            .filter(|path| may_be_settings(path))
            .chain(usual)
            .filter(|path| path.is_file())
            .collect();
        found.extend(
            settings
                .iter()
                .flat_map(|path| self.named_in(path, &starts)),
        );
        found.extend(of_the_managers(&homes_of_the_managers(), &folders));
        let inside = folders.iter().flat_map(|folder| listed(folder));
        found.extend(inside.filter(|folder| is_one(folder)));
        if let Some(chosen) = variable(CHOSEN_FOR_UV) {
            let chosen = folders.iter().map(|folder| folder.join(&chosen));
            found.extend(chosen.filter(|folder| is_one(folder)));
        }
        found
    }

    pub(super) fn add_to(&self, seen: &mut Vec<u8>) {
        for environment in self.found() {
            seen.extend(described(&environment).iter());
        }
    }
}

fn described(environment: &Path) -> Arc<[u8]> {
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(seen) = known().get(environment) {
        return Arc::clone(seen);
    }
    let text = rasp_write::read_to_string(&environment.join(SIGN)).unwrap_or_default();
    let versions = text.lines().filter(|line| {
        let name = line.split_once('=').map_or(*line, |(name, _)| name);
        VERSIONS.contains(&name.trim())
    });
    let mut seen = b"environment\0".to_vec();
    let packages = packages_in(&[environment.to_path_buf()]);
    let lines = versions.chain(packages.iter().map(String::as_str));
    for line in lines {
        seen.extend(line.as_bytes());
        seen.push(0);
    }
    let seen: Arc<[u8]> = Arc::from(seen);
    drop(known().insert(environment.to_path_buf(), Arc::clone(&seen)));
    seen
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::{of_the_managers, sign_of};

    #[test]
    fn a_folder_has_the_sign_that_poetry_and_pipenv_give_it() {
        assert_eq!(sign_of(Path::new("/srv/tea")), "-OlhSy72m");
    }

    #[test]
    fn an_environment_that_poetry_or_pipenv_keeps_elsewhere_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let top = dunce::canonicalize(dir.path()).unwrap();
        let [tea, home] = ["tea", "home"].map(|name| top.join(name));
        std::fs::create_dir_all(&tea).unwrap();
        let poetry = home.join(format!("tea{}-py3.13", sign_of(&tea)));
        let pipenv = home.join(format!("tea{}", sign_of(&tea.join("Pipfile"))));
        let other = home.join("tea-AAAAAAAA-py3.13");
        for folder in [&poetry, &pipenv, &other] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let found = of_the_managers(&[home], &BTreeSet::from([tea]));
        assert_eq!(
            found.into_iter().collect::<BTreeSet<_>>(),
            BTreeSet::from([poetry, pipenv])
        );
    }
}
