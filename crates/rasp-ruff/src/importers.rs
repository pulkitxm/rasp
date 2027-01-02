use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use memchr::memmem;
use rasp_grep::ignore::WalkBuilder;

const ENDINGS: [&str; 2] = ["py", "pyi"];
const CONFIGS: [&str; 2] = ["rasp.toml", ".rasp.toml"];
const SETTINGS: [&str; 10] = [
    "cfg",
    "conf",
    "dockerfile",
    "ini",
    "json",
    "service",
    "sh",
    "toml",
    "yaml",
    "yml",
];
const COMMANDS: [&str; 5] = [
    "Containerfile",
    "Dockerfile",
    "Makefile",
    "Procfile",
    "justfile",
];
const MOST_BYTES_OF_SETTINGS: u64 = 1 << 20;
const SERVED: [&str; 3] = ["app", "application", "celery"];
const MOST_PARTS: usize = 16;
const MOST_READERS: usize = 8;
const INSTALLED: [&str; 2] = ["site-packages", "node_modules"];

#[derive(Debug)]
struct Import {
    above: usize,
    module: Vec<String>,
    names: Option<Vec<String>>,
    is_named: bool,
}

#[derive(Debug)]
struct Importer {
    path: PathBuf,
    imports: Vec<Import>,
}

#[derive(Debug)]
struct Project {
    root: PathBuf,
    importers: Vec<Importer>,
}

static PROJECTS: Mutex<Vec<Arc<Project>>> = Mutex::new(Vec::new());

pub(crate) fn forget() {
    PROJECTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn module_of(text: &str) -> Option<(usize, Vec<String>)> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let named = text.trim_start_matches('.');
    let above = text.len() - named.len();
    if !named.chars().all(|c| is_word(c) || c == '.') || text.is_empty() {
        return None;
    }
    let parts = named.split('.').filter(|part| !part.is_empty());
    Some((above, parts.map(str::to_owned).collect()))
}

fn first_word(text: &str) -> Option<String> {
    let word = text.split_whitespace().next()?;
    word.chars().all(is_word).then(|| word.to_owned())
}

fn imports_again(line: &str) -> bool {
    line.split(|c| !is_word(c)).any(|word| word == "import")
}

fn statement(text: &str) -> String {
    let mut whole = String::new();
    let mut is_open = false;
    let mut rest = text;
    loop {
        let (line, after) = rest.split_at(rest.find(['\n', '#', ';']).unwrap_or(rest.len()));
        if !whole.is_empty() && imports_again(line) {
            break;
        }
        let line = line.trim_end();
        is_open |= line.contains('(');
        let (line, goes_on) = line
            .strip_suffix('\\')
            .map_or((line, false), |line| (line, true));
        whole.push_str(line);
        whole.push(' ');
        if line.contains(')') || !is_open && !goes_on || after.starts_with(';') {
            break;
        }
        let Some((_, next)) = after.split_once('\n') else {
            break;
        };
        rest = next;
    }
    whole
}

fn starts_of_lines(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    let mut goes_on = false;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if !goes_on {
            starts.push(at);
        }
        goes_on = line.trim_end_matches(['\r', '\n']).ends_with('\\');
        at += line.len();
    }
    starts
}

fn imports_in(text: &str) -> Vec<Import> {
    let starts = starts_of_lines(text);
    let mut all = Vec::new();
    for at in memmem::find_iter(text.as_bytes(), "import") {
        let (Some(before), Some(after)) = (text.get(..at), text.get(at + "import".len()..)) else {
            continue;
        };
        if before.ends_with(is_word) || after.starts_with(is_word) {
            continue;
        }
        let names = statement(after);
        let names = names.trim().trim_start_matches('(').trim_end_matches(')');
        let line = starts.partition_point(|start| *start <= at);
        let line = starts.get(line.saturating_sub(1)).copied();
        let before = before.get(line.unwrap_or_default()..).unwrap_or_default();
        let before = before.rsplit(';').next().unwrap_or(before);
        let module = before.rfind("from").map(|from| {
            let module = before.get(from + "from".len()..).unwrap_or_default();
            module.replace("\\\r\n", " ").replace("\\\n", " ")
        });
        let module = module.filter(|module| {
            !module.contains(['\n', '\r']) && module.split_whitespace().count() == 1
        });
        if let Some(module) = module {
            if let Some((above, module)) = module_of(&module) {
                let is_star = names.trim() == "*";
                let names = names.split(',').filter_map(first_word).collect();
                all.push(Import {
                    above,
                    module,
                    names: (!is_star).then_some(names),
                    is_named: false,
                });
            }
            continue;
        }
        for name in names.split(',') {
            let whole = name.split_whitespace().next().unwrap_or_default();
            if let Some((0, mut module)) = module_of(whole)
                && let Some(last) = module.pop()
            {
                all.push(Import {
                    above: 0,
                    module,
                    names: Some(vec![last]),
                    is_named: false,
                });
            }
        }
    }
    all
}

fn leads_of(dotted: &str) -> Vec<Import> {
    let parts: Vec<&str> = dotted.split(['.', ':']).collect();
    let is_name = |part: &&str| part.starts_with(|c: char| c.is_alphabetic() || c == '_');
    if !(2..=MOST_PARTS).contains(&parts.len()) || !parts.iter().all(is_name) {
        return Vec::new();
    }
    let lead = |(at, last): (usize, &&str)| Import {
        above: 0,
        module: parts
            .iter()
            .take(at)
            .map(|part| (*part).to_owned())
            .collect(),
        names: Some(vec![(*last).to_owned()]),
        is_named: true,
    };
    parts.iter().enumerate().skip(1).map(lead).collect()
}

fn is_dotted(c: char) -> bool {
    is_word(c) || matches!(c, '.' | ':')
}

fn named_in(text: &str) -> Vec<Import> {
    let ends = text.match_indices(['"', '\'']);
    let dotted = ends.filter_map(|(end, _)| {
        let before = text.get(..end)?;
        let inside = before.char_indices().rev();
        let (start, _) = inside.take_while(|(_, c)| is_dotted(*c)).last()?;
        before.get(start..)
    });
    dotted.flat_map(leads_of).collect()
}

fn mentioned_in(text: &str) -> Vec<Import> {
    text.split(|c| !is_dotted(c))
        .map(|word| word.trim_matches(['.', ':']))
        .filter(|word| word.contains(['.', ':']))
        .flat_map(leads_of)
        .collect()
}

fn is_python(path: &Path) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str());
    ending.is_some_and(|ending| ENDINGS.contains(&ending))
}

fn is_read(path: &Path) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str());
    let name = path.file_name().and_then(|name| name.to_str());
    let is_settings = ending.is_some_and(|ending| SETTINGS.contains(&ending))
        || name.is_some_and(|name| {
            let first = name.split('.').next().unwrap_or(name);
            COMMANDS.contains(&first)
        });
    let is_small = || std::fs::metadata(path).is_ok_and(|m| m.len() <= MOST_BYTES_OF_SETTINGS);
    is_python(path) || is_settings && is_small()
}

fn project_of(path: &Path) -> PathBuf {
    let above = path.ancestors().skip(1);
    let repository = above.clone().find(|dir| dir.join(".git").exists());
    let has_config = |dir: &&Path| CONFIGS.iter().any(|name| dir.join(name).exists());
    let marked = repository.or_else(|| above.filter(has_config).last());
    let cwd = std::env::current_dir().ok();
    let cwd = cwd.as_deref().filter(|cwd| path.starts_with(cwd));
    let parent = path.parent().unwrap_or(path);
    marked.or(cwd).unwrap_or(parent).to_path_buf()
}

fn read(root: &Path) -> Vec<Importer> {
    let is_own = |dir: &Path| {
        let name = dir.file_name().unwrap_or_default();
        !INSTALLED.iter().any(|installed| name == *installed) && !dir.join("pyvenv.cfg").exists()
    };
    let files: Vec<PathBuf> = WalkBuilder::new(root)
        .filter_entry(move |entry| {
            !entry.file_type().is_some_and(|kind| kind.is_dir()) || is_own(entry.path())
        })
        .build()
        .flatten()
        .map(rasp_grep::ignore::DirEntry::into_path)
        .filter(|path| is_read(path))
        .collect();
    let read = |paths: &[PathBuf]| -> Vec<Importer> {
        let imports = |path: &PathBuf| {
            let text = rasp_write::read_to_string(path).ok()?;
            let imports = if is_python(path) {
                let mut imports = imports_in(&text);
                imports.extend(named_in(&text));
                imports
            } else {
                mentioned_in(&text)
            };
            (!imports.is_empty()).then(|| Importer {
                path: path.clone(),
                imports,
            })
        };
        paths.iter().filter_map(imports).collect()
    };
    let readers = std::thread::available_parallelism().map_or(1, usize::from);
    let share = files.len().div_ceil(readers.min(MOST_READERS)).max(64);
    let mut importers: Vec<Importer> = std::thread::scope(|scope| {
        let parts: Vec<_> = files
            .chunks(share)
            .map(|part| {
                let started = std::thread::Builder::new().spawn_scoped(scope, || read(part));
                (part, started.ok())
            })
            .collect();
        parts
            .into_iter()
            .flat_map(|(part, started)| {
                let found = started.and_then(|reader| reader.join().ok());
                found.unwrap_or_else(|| read(part))
            })
            .collect()
    });
    importers.sort_by(|one, other| one.path.cmp(&other.path));
    importers
}

fn project(path: &Path) -> Arc<Project> {
    let mut projects = PROJECTS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = projects
        .iter()
        .find(|project| path.starts_with(&project.root))
    {
        return Arc::clone(known);
    }
    let root = project_of(path);
    let importers = read(&root);
    let project = Arc::new(Project { root, importers });
    projects.push(Arc::clone(&project));
    project
}

fn module_path(path: &Path) -> PathBuf {
    let module = path.with_extension("");
    match module.parent() {
        Some(package) if module.ends_with("__init__") => package.to_path_buf(),
        _ => module,
    }
}

impl Import {
    fn leads_to(&self, importer: &Path, more: Option<&str>, module: &Path) -> bool {
        let named: PathBuf = self.module.iter().map(String::as_str).chain(more).collect();
        if self.above == 0 {
            return !named.as_os_str().is_empty() && module.ends_with(named);
        }
        let folder = importer.ancestors().nth(self.above);
        folder.is_some_and(|folder| folder.join(named) == module)
    }
}

impl Importer {
    fn takes(&self, name: &str, module: &Path) -> Option<&'static str> {
        let mut reads_through = None;
        for import in &self.imports {
            let how = if import.is_named { "names" } else { "imports" };
            if import.leads_to(&self.path, None, module) {
                match &import.names {
                    None => return Some(how),
                    Some(names) if names.iter().any(|other| other == name) => return Some(how),
                    Some(_) => {}
                }
            }
            let leads = |last: &String| import.leads_to(&self.path, Some(last.as_str()), module);
            if reads_through.is_none() && import.names.iter().flatten().any(leads) {
                reads_through = Some(how);
            }
        }
        let is_served = SERVED.contains(&name) && !is_python(&self.path);
        reads_through.filter(|_| is_served || self.reads(name))
    }

    fn reads(&self, name: &str) -> bool {
        let quoted = [format!("\"{name}\""), format!("'{name}'")];
        let dotted = format!(".{name}");
        rasp_write::read_to_string(&self.path).is_ok_and(|text| {
            quoted.iter().any(|quoted| text.contains(quoted))
                || text.match_indices(&dotted).any(|(at, _)| {
                    let after = text.get(at + dotted.len()..).unwrap_or_default();
                    !after.starts_with(is_word)
                })
        })
    }
}

pub(crate) fn of<'n>(path: &Path, names: &[&'n str]) -> BTreeMap<&'n str, String> {
    let given = std::env::current_dir().map_or_else(|_| path.to_path_buf(), |cwd| cwd.join(path));
    let path = given.canonicalize().unwrap_or(given);
    let project = project(&path);
    let module = module_path(&path);
    let others: Vec<&Importer> = project
        .importers
        .iter()
        .filter(|importer| importer.path != path)
        .collect();
    names
        .iter()
        .filter_map(|name| {
            let takes = |other: &&Importer| Some((other.path.clone(), other.takes(name, &module)?));
            let (importer, how) = others.iter().find_map(takes)?;
            let shown = importer.strip_prefix(&project.root);
            let shown = shown.unwrap_or(&importer).to_string_lossy();
            Some((*name, format!("{} {how}", shown.replace('\\', "/"))))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{imports_in, leads_of, mentioned_in, named_in};

    fn read(text: &str) -> Vec<(usize, String, Option<Vec<String>>)> {
        let all = imports_in(text).into_iter();
        all.map(|import| (import.above, import.module.join("."), import.names))
            .collect()
    }

    fn named(names: &[&str]) -> Option<Vec<String>> {
        Some(names.iter().map(|name| (*name).to_owned()).collect())
    }

    #[test]
    fn every_way_to_import_is_read() {
        for (text, expected) in [
            ("from b import f\n", (0, "b", named(&["f"]))),
            (
                "from a.b import f as g, h\n",
                (0, "a.b", named(&["f", "h"])),
            ),
            (
                "from ..b import (\n    f,  # tea\n    g,\n)\nx = 1\n",
                (2, "b", named(&["f", "g"])),
            ),
            ("from . import b\n", (1, "", named(&["b"]))),
            ("from b import *\n", (0, "b", None)),
            ("from b import \\\n    f\n", (0, "b", named(&["f"]))),
            ("from b \\\n    import f\n", (0, "b", named(&["f"]))),
            ("import a.b as c\n", (0, "a", named(&["b"]))),
            ("import b; b.f()\n", (0, "", named(&["b"]))),
            (
                "from b import (\r\n    f,\r\n    important,\r\n)\r\n",
                (0, "b", named(&["f", "important"])),
            ),
            (
                "from \\\r\n  b \\\r\n  import f\r\n",
                (0, "b", named(&["f"])),
            ),
            ("x = 1; from b import f\n", (0, "b", named(&["f"]))),
        ] {
            let (above, module, names) = expected;
            assert_eq!(read(text), [(above, module.to_owned(), names)], "{text}");
        }
        assert_eq!(read("important = 1\nreimport = 2\n"), []);
    }

    #[test]
    fn two_statements_are_two_imports() {
        for text in ["from b import f\nimport c\n", "from b import f; import c\n"] {
            let first = (0, "b".to_owned(), named(&["f"]));
            let second = (0, String::new(), named(&["c"]));
            assert_eq!(read(text), [first, second], "{text}");
        }
    }

    fn leads(all: Vec<super::Import>) -> Vec<String> {
        let all = all.into_iter();
        all.map(|import| {
            format!(
                "{}:{}",
                import.module.join("."),
                import.names.unwrap().concat()
            )
        })
        .collect()
    }

    #[test]
    fn a_dotted_name_in_a_string_leads_to_each_of_its_parts() {
        for text in ["@patch(\"a.b.f\")", "x = 'a.b.f'", "\"x = a.b:f\""] {
            assert_eq!(leads(named_in(text)), ["a:b", "a.b:f"], "{text}");
        }
        for text in ["'f'", "'1.2'", "'a..b'", "'.f'", "'a.b '", "''", "x: 'f'"] {
            assert_eq!(leads(named_in(text)), [""; 0], "{text}");
        }
        let long = "a.".repeat(100_000);
        assert_eq!(leads(named_in(&format!("'{long}'"))), [""; 0]);
        assert_eq!(leads(leads_of(&long)), [""; 0]);
    }

    #[test]
    fn a_command_that_starts_a_server_names_a_module() {
        for text in [
            "web: gunicorn a.b:f --log-file -\n",
            "CMD [\"uvicorn\", \"a.b:f\"]\r\n",
            "module = a.b:f",
            "run (a.b:f).",
        ] {
            assert_eq!(leads(mentioned_in(text)), ["a:b", "a.b:f"], "{text}");
        }
        for text in ["image: python:3.14\n", "a: b\n", "http://a/b\n"] {
            assert_eq!(leads(mentioned_in(text)), [""; 0], "{text}");
        }
    }

    fn slowest(text: &str) -> std::time::Duration {
        let started = std::time::Instant::now();
        std::hint::black_box(imports_in(text));
        started.elapsed()
    }

    #[test]
    fn many_imports_take_time_in_proportion_to_their_number() {
        for line in [
            "import a.b\n",
            "import a; ",
            "import (\n",
            "from b import f\n",
        ] {
            let text = line.repeat(200_000);
            let time = slowest(&text);
            assert!(time.as_secs() < 10, "{line}: {time:?}");
        }
    }
}
