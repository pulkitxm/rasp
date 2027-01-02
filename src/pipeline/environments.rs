use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE;
use sha2::{Digest as _, Sha256};

use super::cache::Content;
use super::programs::{listed, name_of, packages_in, variable};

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
const SETTINGS_OF_MYPY: [&str; 4] = [".mypy.ini", "mypy.ini", "pyproject.toml", "setup.cfg"];
const SETTINGS_OF_PYRIGHT: &str = "pyrightconfig.json";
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

fn value_in<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let value = line.trim_start().strip_prefix(name)?.trim_start();
        let value = value.strip_prefix(['=', ':'])?.split(" #").next()?;
        Some(value.trim().trim_matches(['"', '\'']))
    })
}

fn expanded(path: &str) -> PathBuf {
    let of_the_home = path.strip_prefix("~/").zip(std::env::home_dir());
    of_the_home.map_or_else(|| PathBuf::from(path), |(rest, home)| home.join(rest))
}

fn named_for_pyright(folder: &Path, settings: &str, text: &str) -> Option<PathBuf> {
    let (place, name) = if settings == SETTINGS_OF_PYRIGHT {
        let json = crate::lenient_json::parse(text)?;
        let value = |name: &str| Some(json.get(name)?.as_str()?.to_owned());
        (value("venvPath"), value("venv"))
    } else {
        let own = text.split_once("[tool.pyright]")?.1;
        let own = own.split("\n[").next().unwrap_or(own);
        let value = |name: &str| value_in(own, name).map(ToOwned::to_owned);
        (value("venvPath"), value("venv"))
    };
    if place.is_none() && name.is_none() {
        return None;
    }
    let place = expanded(&place.unwrap_or_default());
    Some(folder.join(place).join(name.unwrap_or_default()))
}

fn named_in_settings(folder: &Path, dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for name in SETTINGS_OF_MYPY.into_iter().chain([SETTINGS_OF_PYRIGHT]) {
        let path = folder.join(name);
        let Some(text) = path
            .is_file()
            .then(|| rasp_write::read_to_string(&path).ok())
            .flatten()
        else {
            continue;
        };
        if let Some(python) = value_in(&text, "python_executable") {
            found.extend(around(&dir.join(expanded(python))));
        }
        if name.starts_with("py")
            && let Some(environment) = named_for_pyright(folder, name, &text)
        {
            found.push(environment);
        }
    }
    found.retain(|folder| is_one(folder));
    found
}

pub(super) struct Places<'a> {
    pub(super) dir: &'a Path,
    pub(super) top: &'a Path,
    pub(super) words: Vec<&'a str>,
    pub(super) read: &'a [(&'a Path, &'a Content)],
    pub(super) needs_python: bool,
}

impl Places<'_> {
    fn found(&self) -> BTreeSet<PathBuf> {
        let named: Vec<PathBuf> = self.words.iter().map(|word| self.dir.join(word)).collect();
        let mut found: BTreeSet<PathBuf> = named.iter().filter_map(|path| around(path)).collect();
        if !self.needs_python {
            return found;
        }
        let above = self.dir.ancestors();
        let above = above.take_while(|folder| folder.starts_with(self.top));
        let mut folders: BTreeSet<PathBuf> = above.map(Path::to_path_buf).collect();
        folders.extend(named.into_iter().filter(|path| path.is_dir()));
        for (dir, content) in self.read {
            let manifests = content.files.iter().filter(|file| {
                let name = file.rsplit('/').next().unwrap_or(file);
                MANIFESTS.contains(&name)
            });
            folders
                .extend(manifests.filter_map(|file| Some(dir.join(file).parent()?.to_path_buf())));
        }
        let named = folders
            .iter()
            .flat_map(|folder| named_in_settings(folder, self.dir));
        found.extend(named);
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
