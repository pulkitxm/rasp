use std::collections::BTreeSet;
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

pub(super) fn prefixes(text: &str) -> Vec<&str> {
    static COMPUTED: LazyLock<Option<Regex>> = LazyLock::new(|| {
        let start = r"(?-u:\b)(?:require|import)\(\s*(?:/\*.{0,200}?\*/\s*)?";
        Regex::new(&format!(
            r#"{start}(?:"(\.[^"\n]*)"\s*\+|'(\.[^'\n]*)'\s*\+|`(\.[^`$\n]*)\$)"#
        ))
        .ok()
    });
    let regex = COMPUTED.as_ref().into_iter();
    regex
        .flat_map(|regex| regex.captures_iter(text))
        .filter_map(|found| found.iter().skip(1).flatten().next())
        .map(|start| start.as_str())
        .collect::<BTreeSet<&str>>()
        .into_iter()
        .collect()
}

pub(super) fn imports(text: &str) -> Vec<&str> {
    static IMPORT: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"(?:from|import|require)\s*\(?\s*["']([\w@][\w./@-]*)["']"#).ok()
    });
    captures(&IMPORT, text)
}

pub(super) fn assets(text: &str) -> Vec<&str> {
    static ASSET: LazyLock<Option<Regex>> = LazyLock::new(|| {
        let tag = r#"(?:include|pack)_tag\s*\(?\s*:?["']?"#;
        Regex::new(&format!(
            r"(?:(?m:^)\s*(?://|\*|#)=\s*(?:require|link)\s+|{tag})([\w./-]+)"
        ))
        .ok()
    });
    captures(&ASSET, text)
}

pub(super) fn tags(text: &str) -> Vec<String> {
    static TAG: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"<([A-Z]\w*|[a-z][a-z0-9]*(?:-[a-z0-9]+)+)[\s/>]").ok());
    let mut found: Vec<String> = captures(&TAG, text).into_iter().map(tag_name).collect();
    found.sort();
    found.dedup();
    found
}

pub(super) fn tag_name(name: &str) -> String {
    name.replace(['-', '_'], "").to_lowercase()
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

pub(super) fn loaded_folders(text: &str, is_code: bool) -> Vec<&str> {
    static LOAD: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#"(?i)load\w*\(\s*["'`]([\w./-]+)["'`]"#).ok());
    static CONTEXT: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"(?-u:\b)require\.context\(\s*["'`](?:[^"'`]*!)?([\w./-]+)["'`]"#).ok()
    });
    static DIRS: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"(?-u:\b)dirs\s*:\s*\[([^\]]*)\]").ok());
    static FUNCTIONS: LazyLock<Option<Regex>> = LazyLock::new(|| {
        let key = r#"(?:directory|source)["']?\s*[:=]\s*["']([\w./-]+)"#;
        Regex::new(&format!(
            r#"(?:\[functions\]|"functions"\s*:\s*[\[{{])[^\[\]]{{0,400}}?{key}"#
        ))
        .ok()
    });
    static SETTING: LazyLock<Option<Regex>> = LazyLock::new(|| {
        let what = "(?:functions|handlers|commands|events|plugins|migrations|seeds|tasks|jobs)";
        let key = format!("{what}(?:[_-]?(?:dir|directory|folder|path))?");
        Regex::new(&format!(
            r#"(?i)(?-u:\b){key}["']?\s*[:=]\s*\[?["']?([\w./-]+)"#
        ))
        .ok()
    });
    if is_code {
        let listed = captures(&DIRS, text);
        let listed = listed.into_iter().flat_map(|list| {
            list.split(',')
                .map(|name| name.trim().trim_matches(['"', '\'', '`']))
                .map(|name| name.trim_end_matches(['*', '/']))
        });
        let mut found = [captures(&LOAD, text), captures(&CONTEXT, text)].concat();
        found.extend(listed.filter(|name| !name.is_empty()));
        found
    } else {
        [captures(&SETTING, text), captures(&FUNCTIONS, text)].concat()
    }
}

pub(super) fn stems(text: &str, is_code: bool) -> Vec<String> {
    static QUOTED_HANDLER: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?-u:\b)handler["']?\s*[:=]\s*["']([\w./-]+)\.\w+["']"#).ok()
    });
    static HANDLER: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?-u:\b)handler["']?\s*[:=]\s*["']?([\w./-]+)\.\w+"#).ok()
    });
    static PROGRAM: LazyLock<Option<Regex>> = LazyLock::new(|| {
        let names = "node|nodemon|ts-node|tsx|bun|deno run|pm2 start|forever start";
        Regex::new(&format!(
            r#"(?-u:\b)(?:{names})["', \t]+(?:-[^\s"']+["', \t]+)*([\w./-]+)"#
        ))
        .ok()
    });
    static MODULES: LazyLock<Option<Regex>> = LazyLock::new(|| {
        let name = r#"(?:["'][^"']*["']\s*,\s*)?"#;
        Regex::new(&format!(
            r"(?-u:\b)(?:require|define)\(\s*{name}\[([^\]]*)\]"
        ))
        .ok()
    });
    static ASSETS: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"(?-u:\b)script\(\s*\[?([^\])]*)").ok());
    let quoted = captures(&QUOTED_HANDLER, text);
    let mut found: Vec<String> = quoted.into_iter().map(str::to_owned).collect();
    if !is_code {
        found.extend(captures(&HANDLER, text).into_iter().map(str::to_owned));
    }
    let lists = if is_code {
        captures(&MODULES, text)
    } else {
        for program in captures(&PROGRAM, text) {
            let stem = super::mentions::stem(program).trim_start_matches("./");
            let is_built = ["build/", "dist/", "lib/", "out/"]
                .iter()
                .any(|start| stem.starts_with(start));
            if is_built {
                found.push(stem.rsplit('/').next().unwrap_or(stem).to_owned());
            }
            found.push(stem.to_owned());
        }
        captures(&ASSETS, text)
    };
    for list in lists {
        let names = list.split(',').filter_map(literal);
        found.extend(names.map(str::to_owned));
    }
    found.retain(|name| name.contains(char::is_alphabetic));
    found.sort();
    found.dedup();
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
    use super::{Joined, assets, imports, joined, loads_own_folder, prefixes, stems, tags};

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
        for (text, is_code, expected) in [
            ("handler: handler.hello\n", false, "handler"),
            ("  handler = \"src/main.run\"\n", false, "src/main"),
            ("{ handler: 'hello.run' }", true, "hello"),
            ("node --inspect go\n", false, "go"),
            ("pm2 start api.js\n", false, "api"),
            ("$this->Html->script('site')", false, "site"),
            ("require(['utils'], f)", true, "utils"),
            ("define('x', ['utils'], f)", true, "utils"),
        ] {
            assert_eq!(stems(text, is_code), [expected], "{text}");
        }
        assert_eq!(
            stems("CMD [\"node\", \"dist/worker\"]", false),
            ["dist/worker", "worker"],
            "built"
        );
        assert!(stems("handler: a.b, node: c", true).is_empty(), "code");
    }

    #[test]
    fn the_start_of_a_computed_name_is_found() {
        for (text, expected) in [
            ("require('./' + n)", "./"),
            ("import(`./${n}.js`)", "./"),
            (
                "import(/* webpackChunkName: \"x\" */ \"../a/b-\" + n)",
                "../a/b-",
            ),
        ] {
            assert_eq!(prefixes(text), [expected], "{text}");
        }
        for text in ["require('./a')", "import(name)", "require('x' + n)"] {
            assert!(prefixes(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn imports_and_assets_are_found() {
        let text = "import 'a'; import { b } from \"b/c\"; require('d'); import('./e');";
        assert_eq!(imports(text), ["a", "b/c", "d"], "imports");
        let text = "//= require users\n *= require site\n<%= javascript_include_tag 'admin' %>\nstylesheet_pack_tag(\"x/y\")";
        assert_eq!(assets(text), ["users", "site", "admin", "x/y"], "assets");
        assert!(assets("// require x").is_empty(), "comment");
    }

    #[test]
    fn a_tag_names_a_component_in_both_ways() {
        assert_eq!(
            tags("<MyButton/><my-card a><div>"),
            ["mybutton", "mycard"],
            "tags"
        );
    }
}
