use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

const LONGEST_CALL: usize = 400;
const LOADERS: &[&str] = &[
    "autoload",
    "includeAll",
    "readdir",
    "require-all",
    "requireAll",
];

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Joined {
    pub(super) path: String,
    pub(super) is_here: bool,
    pub(super) is_open: bool,
}

pub(super) fn loads_folders(text: &str) -> bool {
    LOADERS.iter().any(|word| text.contains(word))
        || ["require(", "import("].iter().any(|load| {
            text.match_indices(load).any(|(at, _)| {
                let argument = text.get(at + load.len()..).unwrap_or_default();
                !argument.trim_start().starts_with(['"', '\''])
            })
        })
}

pub(super) fn loads_own_folder(text: &str) -> bool {
    ["__dirname", "import.meta.dirname"].iter().any(|here| {
        text.match_indices(here).any(|(at, _)| {
            let rest = text.get(at + here.len()..).unwrap_or_default().trim_start();
            let after = rest.strip_prefix(',').map(str::trim_start);
            rest.starts_with([')', ';'])
                || after.is_some_and(|next| !next.starts_with(['"', '\'', '`']))
        })
    })
}

fn literal(argument: &str) -> Option<&str> {
    let argument = argument.trim();
    let quote = argument.chars().next().filter(|c| "\"'`".contains(*c))?;
    let inner = argument.strip_prefix(quote)?.strip_suffix(quote)?;
    (!inner.contains([quote, '$', '\n'])).then_some(inner)
}

fn arguments(text: &str) -> Vec<&str> {
    let mut depth = 0_usize;
    let mut start = 0;
    let mut quote = None;
    let mut found = Vec::new();
    for (at, char) in text.char_indices().take(LONGEST_CALL) {
        match (quote, char) {
            (Some(open), _) if open == char => quote = None,
            (None, '"' | '\'' | '`') => quote = Some(char),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')') if depth == 0 => {
                found.push(text.get(start..at).unwrap_or_default());
                return found;
            }
            (None, ')' | ']' | '}') => depth = depth.saturating_sub(1),
            (None, ',') if depth == 0 => {
                found.push(text.get(start..at).unwrap_or_default());
                start = at + 1;
            }
            _ => {}
        }
    }
    Vec::new()
}

pub(super) fn joined(text: &str) -> Vec<Joined> {
    let mut found = Vec::new();
    for call in ["join(", "resolve("] {
        for (at, _) in text.match_indices(call) {
            let arguments = arguments(text.get(at + call.len()..).unwrap_or_default());
            let before = arguments
                .iter()
                .take_while(|argument| literal(argument).is_none())
                .count();
            let parts: Vec<&str> = arguments
                .iter()
                .skip(before)
                .map_while(|argument| literal(argument))
                .collect();
            let path = parts.join("/");
            if path.contains(char::is_alphabetic) && !path.contains('*') {
                let is_here = arguments
                    .iter()
                    .take(before)
                    .any(|part| part.contains("__dirname") || part.contains("import.meta"));
                found.push(Joined {
                    path,
                    is_here,
                    is_open: before + parts.len() < arguments.len(),
                });
            }
        }
    }
    found
}

fn captures<'t>(regex: &'static LazyLock<Option<Regex>>, text: &'t str) -> Vec<&'t str> {
    let regex: Option<&'static Regex> = regex.as_ref();
    regex
        .into_iter()
        .flat_map(|regex| regex.captures_iter(text))
        .filter_map(|found| found.get(1))
        .map(|name| name.as_str())
        .collect()
}

pub(super) fn loaded_folders(text: &str) -> Vec<&str> {
    static LOAD: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#"(?i)\b\w*load\w*\(\s*["'`]([\w./-]+)["'`]"#).ok());
    captures(&LOAD, text)
}

pub(super) fn stems(path: &Path, text: &str, is_code: bool) -> Vec<String> {
    static HANDLER: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#"(?i)\bhandler["']?\s*[:=]\s*["']?([\w./-]+)\.\w+"#).ok());
    static PROGRAM: LazyLock<Option<Regex>> = LazyLock::new(|| {
        let names = "node|nodemon|ts-node|tsx|bun|deno run|pm2 start|forever start";
        Regex::new(&format!(r"\b(?:{names})[ \t]+(?:-\S+[ \t]+)*([\w./-]+)")).ok()
    });
    static MODULES: LazyLock<Option<Regex>> = LazyLock::new(|| {
        let name = r#"(?:["'][^"']*["']\s*,\s*)?"#;
        Regex::new(&format!(r"\b(?:require|define)\(\s*{name}\[([^\]]*)\]")).ok()
    });
    static ASSETS: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"\bscript\(\s*\[?([^\])]*)").ok());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut found: Vec<String> = Vec::new();
    if !is_code || name.starts_with("serverless") {
        found.extend(captures(&HANDLER, text).into_iter().map(str::to_owned));
    }
    let lists = if is_code {
        captures(&MODULES, text)
    } else {
        for program in captures(&PROGRAM, text) {
            found.push(super::mentions::stem(program).to_owned());
        }
        captures(&ASSETS, text)
    };
    for list in lists {
        let names = list.split(',').filter_map(literal);
        found.extend(names.map(str::to_owned));
    }
    found.retain(|name| name.contains(char::is_alphabetic));
    found
}

pub(super) fn folder(top: &Path, from: &Path, name: &str) -> Option<PathBuf> {
    let name = name.trim_start_matches("./").trim_matches('/');
    if !name.contains(char::is_alphanumeric) {
        return None;
    }
    from.ancestors()
        .take_while(|above| above.starts_with(top))
        .map(|above| PathBuf::from(super::super::glob::absolute(above, name)))
        .find(|path| path.is_dir() && path.starts_with(top) && path != top)
}

#[cfg(test)]
mod tests {
    use super::{Joined, joined, loads_own_folder, stems};
    use std::path::Path;

    #[test]
    fn joined_paths_are_put_together() {
        let one = |path: &str, is_here, is_open| {
            vec![Joined {
                path: path.to_owned(),
                is_here,
                is_open,
            }]
        };
        assert_eq!(
            joined("path.join(__dirname, 'jobs', \"w\")"),
            one("jobs/w", true, false),
            "all"
        );
        assert_eq!(
            joined("join(dirname(fileURLToPath(import.meta.url)), 'src', 'pages', n + '.js')"),
            one("src/pages", true, true),
            "open"
        );
        assert_eq!(
            joined("path.resolve('db', 'migrations')"),
            one("db/migrations", false, false),
            "names"
        );
        for text in ["list.join(', ')", "join(a, b)", "join('a'", "join(`${a}`)"] {
            assert_eq!(joined(text), Vec::new(), "{text}");
        }
    }

    #[test]
    fn its_own_folder_is_not_a_folder_below() {
        assert!(
            loads_own_folder("fs.readdirSync(__dirname).map(f)"),
            "alone"
        );
        assert!(
            loads_own_folder("path.join(__dirname, file)"),
            "with a name"
        );
        assert!(!loads_own_folder("path.join(__dirname, 'a')"), "below");
    }

    #[test]
    fn names_without_an_extension_are_found() {
        for (path, text, is_code, expected) in [
            (
                "serverless.yml",
                "handler: handler.hello\n",
                false,
                "handler",
            ),
            ("a.tf", "  handler = \"src/main.run\"\n", false, "src/main"),
            ("x.sh", "node --inspect go\n", false, "go"),
            ("x.sh", "pm2 start api.js\n", false, "api"),
            ("a.php", "$this->Html->script('site')", false, "site"),
            ("a.js", "require(['utils'], f)", true, "utils"),
            ("a.js", "define('x', ['utils'], f)", true, "utils"),
        ] {
            assert_eq!(stems(Path::new(path), text, is_code), [expected], "{text}");
        }
        assert!(
            stems(Path::new("a.js"), "handler: a.b, node: c", true).is_empty(),
            "code"
        );
    }
}
