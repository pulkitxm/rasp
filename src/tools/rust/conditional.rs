use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use rustfix::Suggestion;

use crate::lang::Lang;

fn is_part_of_a_name(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn names(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text.get(..at).and_then(|before| before.chars().next_back());
        let after = text
            .get(at + name.len()..)
            .and_then(|after| after.chars().next());
        ![before, after].into_iter().flatten().any(is_part_of_a_name)
    })
}

fn end_of(text: &str, is_end: impl Fn(char, isize) -> bool) -> usize {
    let mut depth = 0_isize;
    for (at, letter) in text.char_indices() {
        match letter {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        if depth < 0 || is_end(letter, depth) {
            return at + letter.len_utf8();
        }
    }
    text.len()
}

fn code_of(text: &str) -> String {
    let lexed = crate::comments::lex(text, Lang::Rust);
    let mut bytes = text.as_bytes().to_vec();
    let comments = lexed
        .every_comment()
        .map(|comment| (comment.start, comment.end));
    for (start, end) in comments.chain(lexed.strings.iter().copied()) {
        if let Some(hidden) = bytes.get_mut(start..end) {
            hidden.fill(b' ');
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned())
}

fn below_a_condition(code: &str, at: usize) -> Option<Range<usize>> {
    let rest = code.get(at..)?;
    let length = end_of(rest, |letter, depth| letter == ']' && depth == 0);
    let attribute = rest.get(..length)?;
    let condition: String = attribute.split_whitespace().collect();
    if condition.starts_with("#[cfg_attr(") {
        return Some(at..at + length);
    }
    let is_checked = ["#[cfg(test)]", "#[cfg(not(test))]"].contains(&&*condition);
    if is_checked || !condition.starts_with("#[cfg(") {
        return None;
    }
    let below = rest.get(length..)?;
    let end = end_of(below, |letter, depth| {
        depth == 0 && matches!(letter, ';' | '}')
    });
    Some(at + length..at + length + end)
}

fn chosen_by_a_macro(code: &str, at: usize) -> Option<Range<usize>> {
    let rest = code.get(at..)?;
    let body = at + rest.find(['{', '(', '['])?;
    let end = end_of(code.get(body..)?, |letter, depth| {
        depth == 0 && matches!(letter, '}' | ')' | ']')
    });
    Some(body..body + end)
}

fn conditional(code: &str) -> impl Iterator<Item = Range<usize>> {
    let attributes = code
        .match_indices("#[")
        .filter_map(|(at, _)| below_a_condition(code, at));
    let macros = ["cfg_if!", "cfg_select!"]
        .into_iter()
        .flat_map(|name| code.match_indices(name))
        .filter_map(|(at, _)| chosen_by_a_macro(code, at));
    attributes.chain(macros)
}

fn is_a_module_elsewhere(item: &str) -> bool {
    item.trim_end().ends_with(';')
        && item
            .rsplit(']')
            .next()
            .is_some_and(|item| names(item, "mod"))
}

const TYPES_OF_STD: [&str; 34] = [
    "Arc",
    "AtomicBool",
    "AtomicUsize",
    "BTreeMap",
    "BTreeSet",
    "BinaryHeap",
    "Cell",
    "Command",
    "Cow",
    "Duration",
    "File",
    "Formatter",
    "HashMap",
    "HashSet",
    "Instant",
    "IpAddr",
    "LazyLock",
    "Mutex",
    "NonNull",
    "OnceLock",
    "Ordering",
    "OsStr",
    "OsString",
    "Path",
    "PathBuf",
    "PhantomData",
    "Pin",
    "Rc",
    "RefCell",
    "RwLock",
    "Stdio",
    "SystemTime",
    "VecDeque",
    "Weak",
];

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static MEMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:\.|::)\s*[a-z_]\w*\s*(?:\(|::\s*<)|\bwrite(?:ln)?!").expect("valid pattern")
});

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Import {
    name: String,
    is_a_trait: bool,
}

impl Import {
    fn of(path: &str) -> Option<Self> {
        let (item, alias) = path
            .split_once(" as ")
            .map_or((path, None), |(item, alias)| (item, Some(alias.trim())));
        let mut parts = item.rsplit("::").map(str::trim);
        let last = parts.find(|part| !part.is_empty() && *part != "self")?;
        let is_a_trait = last.starts_with(char::is_uppercase) && !TYPES_OF_STD.contains(&last);
        Some(Self {
            name: alias.unwrap_or(last).to_owned(),
            is_a_trait,
        })
    }

    fn may_serve(&self, code: &str) -> bool {
        self.name != "_" && names(code, &self.name) || self.is_a_trait && MEMBER.is_match(code)
    }
}

pub(super) fn imported(message: &str) -> impl Iterator<Item = Import> {
    let quoted = message.split('`').skip(1).step_by(2);
    quoted.filter_map(Import::of)
}

pub(super) fn may_reach(text: &str, imports: &[Import]) -> bool {
    let code = code_of(text);
    ["super", "crate"].iter().any(|above| names(&code, above))
        && imports
            .iter()
            .any(|import| import.name == "*" || import.may_serve(&code))
}

pub(super) fn may_need(text: &str, code: &str, message: &str, fix: &Suggestion) -> bool {
    if !matches!(code, "unused_imports" | "unused_mut") {
        return false;
    }
    let plain = &code_of(text);
    let is_named = |within: Range<usize>, name: &str| {
        let (Some(source), Some(plain)) = (text.get(within.clone()), plain.get(within)) else {
            return true;
        };
        conditional(plain).any(|item| source.get(item).is_none_or(|item| names(item, name)))
    };
    match code {
        "unused_imports" => {
            conditional(plain).any(|item| plain.get(item).is_none_or(is_a_module_elsewhere))
                || imported(message).any(|import| {
                    if import.name == "*" {
                        conditional(plain).next().is_some()
                    } else {
                        is_named(0..text.len(), &import.name)
                            || conditional(plain)
                                .filter_map(|item| plain.get(item))
                                .any(|item| import.may_serve(item))
                    }
                })
        }
        "unused_mut" => fix
            .solutions
            .iter()
            .flat_map(|solution| &solution.replacements)
            .any(|replacement| {
                let start = replacement.snippet.range.end;
                let rest = plain.get(start..).unwrap_or_default();
                let name = rest
                    .trim_start()
                    .split(|letter| !is_part_of_a_name(letter))
                    .next();
                let block = start..start + end_of(rest, |_, _| false);
                name.is_some_and(|name| !name.is_empty() && is_named(block, name))
            }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{code_of, conditional, imported, is_a_module_elsewhere, may_reach, names};

    fn found(text: &str) -> Vec<&str> {
        conditional(&code_of(text))
            .filter_map(|item| text.get(item))
            .map(str::trim)
            .collect()
    }

    #[test]
    fn only_items_below_a_condition_are_conditional() {
        let text = "use a::B;\n#[cfg(test)]\nmod t { B }\n#[cfg(windows)]\n#[inline]\nfn a(x: [u8; 3]) -> B { x }\nfn b() { C }\n#[cfg_attr(\n    x,\n    derive(D)\n)]\nstruct E;\n#[cfg( any(unix, x) )]\nuse f::F;\nfn g() {\n    #[cfg(x)]\n    h();\n    i()\n}\n";
        assert_eq!(
            found(text),
            [
                "#[inline]\nfn a(x: [u8; 3]) -> B { x }",
                "#[cfg_attr(\n    x,\n    derive(D)\n)]",
                "use f::F;",
                "h();",
            ]
        );
    }

    #[test]
    fn brackets_in_strings_characters_and_comments_end_nothing() {
        let item = "fn a() { p(\"}\", r#\"}\"\"#, '}', b'}'); /* } */ // }\n B }";
        let text = format!("#[cfg(windows)]\n{item}\nfn b() {{ C }}\n// #[cfg(unix)] D;\n");
        assert_eq!(found(&text), [item]);
        let named = "#[cfg(windows)]\nfn a() { p(\"{MAX}\") }\n";
        assert_eq!(found(named), ["fn a() { p(\"{MAX}\") }"]);
    }

    #[test]
    fn every_branch_of_a_choosing_macro_is_conditional() {
        let body = "{ if #[cfg(unix)] { a() } else { b() } }";
        let text = format!("use cfg_if::cfg_if;\ncfg_if! {body}\nfn c() {{}}\n");
        assert_eq!(found(&text), ["{ a() }", body]);
        let chosen = "cfg_select! { unix => { a() } _ => { b() } }\nfn c() {}\n";
        assert_eq!(found(chosen), ["{ unix => { a() } _ => { b() } }"]);
    }

    #[test]
    fn a_module_in_another_file_is_told_from_one_below() {
        for item in ["mod a;", "#[path = \"b.rs\"]\npub(crate) mod a;"] {
            assert!(is_a_module_elsewhere(item), "{item}");
        }
        for item in ["mod a { fn b() {} }", "use a::mode;", "let a = 1;"] {
            assert!(!is_a_module_elsewhere(item), "{item}");
        }
    }

    #[test]
    fn a_name_is_a_whole_word() {
        assert!(names("x: Map<u8>", "Map"));
        assert!(!names("x: HashMap<u8>, Maps", "Map"));
    }

    #[test]
    fn the_names_of_imports_are_read_from_the_message() {
        let found: Vec<(String, bool)> = imported(
            "unused imports: `HashMap`, `a::B as C`, `std::fmt::self`, `crate::x::*`, `std::io::Read as _` and `d`",
        )
        .map(|import| (import.name, import.is_a_trait))
        .collect();
        let expected = [
            ("HashMap", false),
            ("C", true),
            ("fmt", false),
            ("*", false),
            ("_", true),
            ("d", false),
        ];
        assert_eq!(found, expected.map(|(name, is)| (name.to_owned(), is)));
    }

    #[test]
    fn a_trait_serves_code_that_calls_a_method_and_never_names_it() {
        let serves = |path: &str, code: &str| {
            let message = format!("unused import: `{path}`");
            imported(&message).any(|import| import.may_serve(code))
        };
        for code in [
            "a.b()",
            "a\n    . b (1)",
            "u8::from_str(a)",
            "a.sum::<u8>()",
        ] {
            assert!(serves("c::D", code), "{code}");
            assert!(serves("c::D as _", code), "{code}");
            assert!(!serves("std::collections::HashMap", code), "{code}");
            assert!(!serves("c::d", code), "{code}");
        }
        assert!(serves("std::fmt::Write", "write!(a, )"));
        for code in ["b(1)", "a.b", "0..1", "A::B", "_"] {
            assert!(!serves("c::D", code), "{code}");
            assert!(!serves("c::D as _", code), "{code}");
        }
    }

    #[test]
    fn a_file_reaches_an_import_only_through_a_module_above_it() {
        let imports: Vec<_> = imported("unused imports: `Map` and `a::*`")
            .take(1)
            .collect();
        assert!(may_reach("use super::Map;", &imports));
        assert!(may_reach("fn a() -> crate::b::Map {}", &imports));
        assert!(!may_reach("use b::Map;", &imports));
        assert!(!may_reach("use super::Other; // Map", &imports));
    }
}
