use std::path::{Path, PathBuf};

use super::{Lang, discover};

const EVERY: [Lang; 3] = [Lang::Js, Lang::Python, Lang::Rust];

const NOT_READ_BY_JS: [&str; 12] = [
    "py", "pyi", "rs", "go", "rb", "java", "kt", "swift", "c", "h", "cpp", "php",
];

const READ_BY_PYTHON: [&str; 7] = ["py", "pyi", "ipynb", "toml", "cfg", "txt", "in"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unit {
    pub(crate) lang: &'static str,
    pub(crate) lang_is_found: bool,
    pub(crate) name: String,
    pub(crate) folder: Option<PathBuf>,
    root: PathBuf,
}

impl Unit {
    fn new(lang: Lang, base: &Path, folder: Option<PathBuf>) -> Self {
        let lang = match lang {
            Lang::Js => "js",
            Lang::Python => "python",
            Lang::Rust => "rust",
        };
        let root = folder.clone().unwrap_or_else(|| base.to_path_buf());
        Self {
            name: format!("{lang}:{}", crate::engine::relative(base, &root)),
            lang,
            lang_is_found: false,
            folder,
            root,
        }
    }

    fn is_analyzable(&self) -> bool {
        match self.lang {
            "js" => cfg!(feature = "js"),
            "python" => cfg!(feature = "python"),
            _ => true,
        }
    }

    pub(crate) fn reads(&self, path: &Path) -> bool {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default();
        path.starts_with(&self.root)
            && match self.lang {
                "js" => !NOT_READ_BY_JS.contains(&extension),
                "python" => READ_BY_PYTHON.contains(&extension),
                _ => matches!(extension, "rs" | "toml"),
            }
    }
}

pub(crate) fn units(base: &Path) -> Vec<Unit> {
    let here: Vec<Unit> = EVERY
        .into_iter()
        .filter(|lang| discover::has_manifest(base, *lang))
        .map(|lang| Unit::new(lang, base, None))
        .collect();
    if !here.is_empty() {
        return here.into_iter().filter(Unit::is_analyzable).collect();
    }
    let mut nested = discover::nested(base, &EVERY);
    let lang_is_found = nested.roots.is_empty();
    let projects = nested.roots.entry(Lang::Python).or_default();
    if discover::has_loose(&nested.python_files, projects) {
        *projects = vec![base.to_path_buf()];
    }
    nested
        .roots
        .into_iter()
        .flat_map(|(lang, folders)| {
            folders.into_iter().map(move |folder| Unit {
                lang_is_found,
                ..Unit::new(lang, base, (folder != base).then_some(folder))
            })
        })
        .filter(Unit::is_analyzable)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(feature = "js", feature = "python"))]
    fn names(files: &[&str]) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        units(dir.path())
            .into_iter()
            .map(|unit| unit.name)
            .collect()
    }

    #[test]
    #[cfg(all(feature = "js", feature = "python"))]
    fn units_are_the_projects_that_deadcode_would_analyze() {
        assert_eq!(names(&["package.json", "api/setup.py"]), ["js:"]);
        assert_eq!(
            names(&["web/package.json", "api/setup.py", "cli/Cargo.toml"]),
            ["js:web", "python:api", "rust:cli"]
        );
        assert_eq!(names(&["a.py"]), ["python:"]);
        assert_eq!(names(&["a.py", "api/setup.py"]), ["python:"]);
        assert_eq!(names(&["web/package.json", "a.py"]), ["js:web", "python:"]);
        assert_eq!(names(&["a.txt"]), [""; 0]);
    }

    #[test]
    fn a_unit_reads_the_files_of_its_language_in_its_folder() {
        let unit = Unit::new(Lang::Js, Path::new("/r"), Some(PathBuf::from("/r/web")));
        assert!(unit.reads(Path::new("/r/web/a.vue")));
        assert!(!unit.reads(Path::new("/r/web/a.py")));
        assert!(!unit.reads(Path::new("/r/api/a.ts")));
    }
}
