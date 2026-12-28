use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use regex::Regex;

use crate::options::{Options, Style};
use crate::parser::Lang;
use crate::pattern::to_regex;

const MAX_NAME: usize = 4096;
const MAX_KEY: usize = 1024;
const LOWERCASED: &[&str] = &[
    "root",
    "indent_style",
    "indent_size",
    "tab_width",
    "end_of_line",
    "charset",
    "trim_trailing_whitespace",
    "insert_final_newline",
];

#[derive(Debug, Default)]
struct Properties(Vec<(String, String)>);

impl Properties {
    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn first(&self, names: &[&str]) -> Option<&str> {
        names.iter().find_map(|name| self.get(name))
    }

    fn enabled(&self, names: &[&str]) -> bool {
        self.first(names) == Some("true")
    }

    fn add(&mut self, key: &str, value: &str) {
        if self.get(key).is_none() {
            self.0.push((key.to_owned(), value.to_owned()));
        }
    }

    fn add_all(&mut self, other: &Self) {
        for (key, value) in &other.0 {
            self.add(key, value);
        }
    }
}

#[derive(Debug)]
struct Section {
    name: String,
    properties: Properties,
    matcher: OnceLock<Result<Regex, String>>,
}

impl Section {
    fn matches(&self, relative: &str, langs: &[&str]) -> Result<bool, String> {
        if let Some(lang) = self
            .name
            .strip_prefix('[')
            .and_then(|name| name.strip_suffix(']'))
            .filter(|lang| !lang.is_empty())
        {
            return Ok(langs.contains(&lang));
        }
        match self.matcher.get_or_init(|| to_regex(&self.name)) {
            Ok(matcher) => Ok(matcher.is_match(relative)),
            Err(error) => Err(format!("invalid section [{}]: {error}", self.name)),
        }
    }
}

#[derive(Debug, Default)]
struct ConfigFile {
    path: PathBuf,
    root: bool,
    sections: Vec<Section>,
}

impl ConfigFile {
    fn parse(text: &str) -> Self {
        let mut file = Self::default();
        let mut skipping = false;
        for line in text.lines() {
            let end = line.find(" #").or_else(|| line.find(" ;"));
            let line = end
                .map_or(line, |end| line.get(..end).unwrap_or(line))
                .trim();
            if let Some(name) = line
                .strip_prefix('[')
                .and_then(|name| name.strip_suffix(']'))
                .filter(|name| !name.is_empty())
            {
                skipping = name.len() > MAX_NAME;
                if !skipping {
                    file.sections.push(Section {
                        name: name.to_owned(),
                        properties: Properties::default(),
                        matcher: OnceLock::new(),
                    });
                }
                continue;
            }
            let Some((key, value)) = line.split_once(['=', ':']) else {
                continue;
            };
            let key = key.trim().to_lowercase();
            let mut value = value.trim().to_owned();
            if LOWERCASED.contains(&key.as_str()) {
                value = value.to_lowercase();
            }
            if skipping || key.len() > MAX_KEY || value.len() > MAX_NAME {
                continue;
            }
            match file.sections.last_mut() {
                Some(section) => section.properties.add(&key, &value),
                None if key == "root" => file.root = value == "true",
                None => {}
            }
        }
        file
    }

    fn collect(&self, into: &mut Properties, relative: &str, langs: &[&str]) -> Result<(), String> {
        for section in self.sections.iter().rev() {
            let matches = section
                .matches(relative, langs)
                .map_err(|error| format!("{}: {error}", self.path.display()))?;
            if matches {
                into.add_all(&section.properties);
            }
        }
        Ok(())
    }
}

type Loaded = Result<Option<Arc<ConfigFile>>, String>;

#[derive(Debug, Default)]
pub(crate) struct EditorConfigs {
    known: Mutex<HashMap<PathBuf, Known>>,
}

#[derive(Debug)]
struct Known {
    bytes: Vec<u8>,
    file: Arc<ConfigFile>,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let failed = |error: std::io::Error| format!("{}: {error}", path.display());
    match std::fs::metadata(path) {
        Ok(found) if found.is_dir() => Ok(None),
        Ok(found) if found.is_file() => rasp_write::read(path).map(Some).map_err(failed),
        Ok(_) if is_null(path) => Ok(Some(Vec::new())),
        Ok(_) => Err(format!("{}: it is not a regular file", path.display())),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(None)
        }
        Err(error) => Err(failed(error)),
    }
}

fn is_null(path: &Path) -> bool {
    std::fs::canonicalize(path).is_ok_and(|real| real == Path::new("/dev/null"))
}

fn absolute(path: &Path) -> Result<PathBuf, String> {
    let whole =
        std::path::absolute(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut clean = PathBuf::new();
    for part in whole.components() {
        if part == Component::ParentDir {
            _ = clean.pop();
        } else {
            clean.push(part);
        }
    }
    Ok(clean)
}

#[must_use]
pub fn user_file() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let dir = if cfg!(windows) {
        var("AppData")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support")
    } else {
        match var("XDG_CONFIG_HOME") {
            Some(dir) if dir.is_absolute() => dir,
            Some(_) => return None,
            None => var("HOME")?.join(".config"),
        }
    };
    Some(dir.join("shfmt").join("editorconfig"))
}

impl EditorConfigs {
    fn load(&self, path: PathBuf) -> Loaded {
        let Some(bytes) = read(&path)? else {
            return Ok(None);
        };
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = known.get(&path).filter(|known| known.bytes == bytes) {
            return Ok(Some(Arc::clone(&known.file)));
        }
        let mut file = ConfigFile::parse(&String::from_utf8_lossy(&bytes));
        file.path.clone_from(&path);
        let file = Arc::new(file);
        let entry = Known {
            bytes,
            file: Arc::clone(&file),
        };
        drop(known.insert(path, entry));
        drop(known);
        Ok(Some(file))
    }

    fn fallback(&self) -> Loaded {
        let Some(file) = user_file().map_or(Ok(None), |path| self.load(path))? else {
            return Ok(None);
        };
        match file
            .sections
            .iter()
            .find(|section| section.name.contains('/'))
        {
            Some(section) => Err(format!(
                "{}: section [{}] must not contain a slash",
                file.path.display(),
                section.name
            )),
            None => Ok(Some(file)),
        }
    }

    fn find(&self, path: &Path, langs: &[&str]) -> Result<Properties, String> {
        let path = absolute(path)?;
        let mut found = Properties::default();
        for dir in path.ancestors().skip(1) {
            let Some(file) = self.load(dir.join(".editorconfig"))? else {
                continue;
            };
            let relative = path.strip_prefix(dir).unwrap_or(&path).to_string_lossy();
            let relative = if cfg!(windows) {
                relative.replace('\\', "/").into()
            } else {
                relative
            };
            file.collect(&mut found, &relative, langs)?;
            if file.root {
                break;
            }
        }
        if let Some(file) = self.fallback()? {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            file.collect(&mut found, &name, langs)?;
        }
        Ok(found)
    }

    pub(crate) fn ignores(&self, path: &Path) -> Result<bool, String> {
        Ok(self.find(path, &["shell"])?.enabled(&["ignore"]))
    }

    pub(crate) fn options(&self, path: &Path, lang: Lang) -> Result<Options, String> {
        let found = self.find(path, lang.section_names())?;
        let size = found
            .get("indent_size")
            .and_then(|size| size.parse::<usize>().ok())
            .filter(|size| *size > 0)
            .unwrap_or(8);
        let minify = found.enabled(&["minify"]);
        Ok(Options {
            lang: found
                .first(&["language_dialect", "shell_variant"])
                .and_then(Lang::from_name),
            simplify: minify || found.enabled(&["simplify"]),
            style: Style {
                indent: if found.get("indent_style") == Some("space") {
                    size
                } else {
                    0
                },
                binary_next_line: found.enabled(&["binary_next_line"]),
                case_indent: found.enabled(&["case_indent", "switch_case_indent"]),
                space_redirects: found.enabled(&["space_redirects"]),
                keep_padding: found.enabled(&["keep_padding"]),
                func_next_line: found.enabled(&["function_next_line"]),
                block_next_line: found.enabled(&["block_next_line"]),
                minify,
            },
        })
    }
}
