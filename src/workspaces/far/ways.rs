use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::Path;

const CODE: [&str; 49] = [
    "astro", "bash", "bats", "c", "cc", "cjs", "cpp", "css", "cts", "cxx", "dart", "erl", "ex",
    "exs", "gemspec", "go", "groovy", "h", "hh", "hpp", "html", "hxx", "inl", "java", "js", "jsx",
    "ksh", "kt", "less", "lua", "m", "mdx", "mjs", "mm", "mts", "php", "py", "rake", "rb", "rs",
    "sass", "scala", "scss", "sh", "svelte", "swift", "ts", "tsx", "vue",
];

const SEEN_FROM_THE_PACKAGE: [&str; 6] = ["dart", "groovy", "java", "kt", "scala", "swift"];

const SETTINGS: [&str; 11] = [
    "cfg", "dist", "ini", "json", "json5", "jsonc", "neon", "toml", "xml", "yaml", "yml",
];

const BEFORE_A_RELEASE: [&str; 9] = [
    "postpack",
    "postpublish",
    "postversion",
    "prepack",
    "prepublish",
    "prepublishOnly",
    "preversion",
    "publish",
    "version",
];

const LOCKS: [&str; 4] = [
    "package-lock.json",
    "pnpm-lock.yaml",
    "npm-shrinkwrap.json",
    "deno.lock",
];

const WRITES: [&str; 14] = [
    "-d",
    "-o",
    "--declarationdir",
    "--dest",
    "--destination",
    "--dist",
    "--out",
    "--out-dir",
    "--outdir",
    "--outfile",
    "--output",
    "--output-dir",
    "--target-dir",
    "--tsbuildinfofile",
];

fn end_of(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(_, end)| end)
}

pub(crate) fn is_code(name: &str) -> bool {
    CODE.contains(&end_of(name)) || name.ends_with(".gradle") || name.ends_with(".kts")
}

fn may_name_others(file: &str) -> bool {
    let (folder, name) = file.rsplit_once('/').unwrap_or(("", file));
    let end = end_of(name);
    if CODE.contains(&end) || name.starts_with("Gemfile") && end != "lock" {
        return true;
    }
    let is_settings = SETTINGS.contains(&end) || name.starts_with('.') && name.ends_with("rc");
    folder.is_empty()
        && is_settings
        && !LOCKS.contains(&name)
        && (matches!(name, "package.json" | "pyproject.toml") || !super::is_manifest(name))
}

fn without_releases(text: &[u8]) -> Vec<u8> {
    let mut left = text.to_vec();
    for name in BEFORE_A_RELEASE {
        let key = format!("\"{name}\"");
        for at in memchr::memmem::find_iter(text, key.as_bytes()) {
            let start = at + key.len();
            let rest = text.get(start..).unwrap_or_default();
            let spaces = rest.iter().take_while(|byte| byte.is_ascii_whitespace());
            let colon = spaces.count();
            if rest.get(colon) != Some(&b':') {
                continue;
            }
            let end = rest.iter().position(|byte| *byte == b'\n');
            let end = start + end.unwrap_or(rest.len());
            if let Some(line) = left.get_mut(start + colon + 1..end) {
                let mut quotes = 0_usize;
                let mut is_escaped = false;
                for byte in line {
                    let is_the_end = *byte == b'"' && !is_escaped;
                    is_escaped = *byte == b'\\' && !is_escaped;
                    quotes += usize::from(is_the_end);
                    if quotes == 1 && !is_the_end {
                        *byte = b' ';
                    } else if quotes == 2 {
                        break;
                    }
                }
            }
        }
    }
    left
}

pub(super) fn inherited_by_rubocop(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut is_inside = false;
    for line in text.lines() {
        let value = if let Some(value) = line.strip_prefix("inherit_from:") {
            is_inside = true;
            value.trim()
        } else if let Some(value) = line.trim_start().strip_prefix("- ").filter(|_| is_inside) {
            value.trim()
        } else {
            is_inside &= line.trim().is_empty();
            continue;
        };
        let parts = value.trim_matches(['[', ']']).split(',');
        let parts = parts.map(|part| part.trim().trim_matches(['"', '\'']));
        found.extend(parts.filter(|part| !part.is_empty()).map(str::to_owned));
    }
    found
}

const fn is_an_edge(byte: u8) -> bool {
    matches!(
        byte,
        b'"' | b'\'' | b'`' | b'(' | b')' | b'<' | b'>' | b',' | b';' | b'=' | b'[' | b']' | b'|'
    ) || byte.is_ascii_whitespace()
}

fn word_before(text: &[u8]) -> String {
    let text = text.trim_ascii_end();
    let text = text.strip_suffix(b"=").unwrap_or(text);
    let start = text.iter().rposition(|byte| is_an_edge(*byte));
    let word = text.get(start.map_or(0, |at| at + 1)..).unwrap_or_default();
    String::from_utf8_lossy(word).to_ascii_lowercase()
}

pub(super) fn writes_to(option: &str) -> bool {
    WRITES.contains(&option.to_ascii_lowercase().as_str())
}

fn is_written(before: &[u8]) -> bool {
    let ends_with_an_arrow = before.trim_ascii_end().ends_with(b">");
    let is_apart = before
        .last()
        .is_some_and(|last| *last == b' ' || *last == b'=');
    is_apart && (ends_with_an_arrow || WRITES.contains(&word_before(before).as_str()))
}

fn is_seen_from_the_file(after: &[u8]) -> bool {
    let after = after.get(1..).unwrap_or_default().trim_ascii_start();
    let after = after.strip_prefix(b",").unwrap_or_default();
    after.trim_ascii_start().starts_with(b"__FILE__")
}

fn is_after_a_variable(before: &[u8]) -> bool {
    let is_in_a_name = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
    let start = before.iter().rposition(|byte| !is_in_a_name(byte));
    start.is_some_and(|at| at + 1 < before.len() && before.get(at) == Some(&b'$'))
}

fn whole_folders(path: &str) -> &str {
    let Some(cut) = ["${", "$(", "#{", "{{", "\\", "%"]
        .iter()
        .filter_map(|sign| path.find(sign))
        .min()
    else {
        return path;
    };
    let start = path.get(..cut).unwrap_or_default();
    start
        .rfind('/')
        .and_then(|end| start.get(..end))
        .unwrap_or_default()
}

fn paths(text: &[u8]) -> impl Iterator<Item = (&str, bool)> {
    let mut passed = 0;
    memchr::memmem::find_iter(text, "./").filter_map(move |at| {
        if at < passed {
            return None;
        }
        let before = text.get(..at)?;
        let start = before
            .iter()
            .rposition(|byte| !matches!(byte, b'.' | b'/'))
            .map_or(0, |at| at + 1);
        let length = text.get(at..)?.iter().position(|byte| is_an_edge(*byte));
        let end = length.map_or(text.len(), |length| at + length);
        passed = end;
        let before = text.get(..start)?;
        let is_open = before
            .last()
            .is_none_or(|last| is_an_edge(*last) || matches!(last, b'}' | b'!'));
        let path = std::str::from_utf8(text.get(start..end)?).ok()?;
        let is_below_a_name = path.starts_with('/');
        let is_open = is_open || is_below_a_name && is_after_a_variable(before);
        let is_named = before.last().is_some_and(|last| *last != b'=');
        let is_wanted = is_open && !is_written(before) && (!is_below_a_name || is_named);
        let path = path.split(['?', '#']).next().unwrap_or(path);
        let path = match path.strip_prefix("../") {
            Some(path) if is_seen_from_the_file(text.get(end..)?) => path,
            _ => path,
        };
        is_wanted.then(|| (whole_folders(path), is_below_a_name))
    })
}

fn skipped(text: &[u8], at: usize, signs: &[u8]) -> usize {
    let rest = text.get(at..).unwrap_or_default();
    let count = rest
        .iter()
        .take_while(|byte| byte.is_ascii_whitespace() || signs.contains(byte))
        .count();
    at + count
}

fn literal(text: &[u8], at: usize) -> Option<(&str, usize)> {
    const LONGEST: usize = 300;
    let quote = text.get(at).filter(|byte| is_a_quote(**byte))?;
    let rest = text.get(at + 1..)?;
    let length = rest.iter().take(LONGEST).position(|byte| byte == quote)?;
    let inner = std::str::from_utf8(rest.get(..length)?).ok()?;
    Some((inner, at + 1 + length + 1))
}

const fn is_a_quote(byte: u8) -> bool {
    matches!(byte, b'"' | b'\'' | b'`')
}

fn goes_up(text: &str) -> bool {
    !text.is_empty() && text.split('/').all(|part| matches!(part, ".." | "." | ""))
}

fn with_what_follows(text: &[u8], end: usize, mut path: String) -> (String, bool, usize) {
    let mut at = end;
    let mut has_more = false;
    loop {
        let closed = skipped(text, at, b")");
        let is_added = matches!(text.get(closed), Some(b',' | b'/' | b'+'));
        let next = skipped(text, closed + 1, b"");
        let Some((part, end)) = literal(text, next).filter(|_| is_added) else {
            return (path, has_more, at);
        };
        let part = whole_folders(part);
        path.push('/');
        path.push_str(part);
        has_more |= !goes_up(part) && !part.is_empty();
        at = end;
    }
}

fn from_the_file(text: &[u8], at: usize) -> Option<(String, usize)> {
    let mut end = at + "__file__".len();
    let mut folders = 0_usize;
    loop {
        let rest = text.get(end..)?;
        let steps: [(&[u8], usize); 5] = [
            (b")", 0),
            (b".resolve()", 0),
            (b".absolute()", 0),
            (b".parents[", 0),
            (b".parent", 1),
        ];
        let Some((step, count)) = steps.iter().find(|(step, _)| rest.starts_with(step)) else {
            break;
        };
        end += step.len();
        folders += count;
        if step.ends_with(b"[") {
            let digit = text.get(end).filter(|byte| byte.is_ascii_digit())?;
            folders += usize::from(digit - b'0') + 1;
            end += 2;
        }
    }
    let above = folders.checked_sub(1).filter(|above| *above > 0)?;
    Some((vec![".."; above].join("/"), end))
}

fn name_given(text: &[u8], at: usize) -> Option<&str> {
    let before = text.get(..at)?;
    let start = before.iter().rposition(|byte| matches!(byte, b'\n' | b';'));
    let line = before.get(start.map_or(0, |at| at + 1)..)?;
    let equals = line.iter().position(|byte| *byte == b'=')?;
    let name = line.get(..equals)?.trim_ascii();
    let is_in_a_name = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
    let start = name.iter().rposition(|byte| !is_in_a_name(byte));
    let name = name.get(start.map_or(0, |at| at + 1)..)?;
    let name = std::str::from_utf8(name).ok()?;
    (name.len() > 1).then_some(name)
}

fn below_a_name(text: &[u8], name: &str, above: &str, found: &mut Vec<String>) {
    let is_in_a_name = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
    for at in memchr::memmem::find_iter(text, name.as_bytes()) {
        let end = at + name.len();
        let before = at.checked_sub(1).and_then(|at| text.get(at));
        if before.is_some_and(is_in_a_name) || text.get(end).is_some_and(is_in_a_name) {
            continue;
        }
        if text.get(end..end + 2) == Some(b"}/") {
            let rest = text.get(end + 2..).unwrap_or_default();
            let length = rest.iter().position(|byte| is_an_edge(*byte));
            let inner = rest.get(..length.unwrap_or(rest.len()));
            let inner = inner.and_then(|inner| std::str::from_utf8(inner).ok());
            let inner = whole_folders(inner.unwrap_or_default());
            if !inner.is_empty() {
                found.push(format!("{above}/{inner}"));
            }
            continue;
        }
        let (path, has_more, _) = with_what_follows(text, end, above.to_owned());
        found.extend(has_more.then_some(path));
    }
}

fn put_together(text: &[u8]) -> Vec<String> {
    let mut found = Vec::new();
    let mut names = BTreeSet::new();
    let mut add = |start: usize, end: usize, above: String| {
        let (path, has_more, end) = with_what_follows(text, end, above);
        if has_more {
            found.push(path);
        } else if let Some(name) = name_given(text, start) {
            _ = names.insert((name, path));
        }
        end
    };
    let mut passed = 0;
    for at in memchr::memmem::find_iter(text, b"..") {
        let Some(start) = at.checked_sub(1).filter(|start| *start >= passed) else {
            continue;
        };
        if let Some((inner, end)) = literal(text, start).filter(|(inner, _)| goes_up(inner)) {
            passed = add(start, end, inner.to_owned());
        }
    }
    for at in memchr::memmem::find_iter(text, b"__file__") {
        if let Some((above, end)) = from_the_file(text, at) {
            _ = add(at, end, above);
        }
    }
    for (name, above) in names {
        below_a_name(text, name, &above, &mut found);
    }
    found
}

fn is_extended(before: &[u8]) -> bool {
    let signs =
        |byte: &u8| byte.is_ascii_whitespace() || matches!(byte, b'"' | b'\'' | b'[' | b':' | b'=');
    let end = before.iter().rposition(|byte| !signs(byte));
    let before = before.get(..end.map_or(0, |at| at + 1));
    before.is_some_and(|before| before.ends_with(b"extends"))
}

fn extended_by(text: &[u8]) -> impl Iterator<Item = &str> {
    memchr::memmem::find_iter(text, b"extends").filter_map(|at| {
        let value = skipped(text, at + b"extends".len(), b"\"':=[");
        let rest = text.get(value..)?;
        let length = rest.iter().position(|byte| is_an_edge(*byte));
        let path = std::str::from_utf8(rest.get(..length.unwrap_or(rest.len()))?).ok()?;
        let is_one = is_extended(text.get(..value)?) && path.starts_with("../");
        is_one.then_some(path)
    })
}

fn joined(folder: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => _ = parts.pop(),
            _ => parts.push(part),
        }
    }
    let leads_somewhere = parts.last().is_some_and(|last| *last != "..");
    let is_installed = parts
        .iter()
        .any(|part| matches!(*part, "node_modules" | ".git" | ".rasp"));
    (leads_somewhere && !is_installed).then(|| parts.join("/"))
}

const UNREAD_BY_OTHERS: [&[u8]; 4] = [b"tests/", b"benches/", b"examples/", b".md"];

fn inside(file: &str, text: &[u8], found: &mut BTreeSet<String>) {
    let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut add = |folder: &str, path: &str| {
        let path = joined(folder, whole_folders(path));
        let path = path.filter(|path| !path.starts_with("../"));
        found.extend(path.map(|path| format!("./{path}")));
    };
    if end_of(file) == "go" {
        for at in memchr::memmem::find_iter(text, "//go:embed ") {
            let line = text.get(at..).unwrap_or_default();
            let line = line.split(|byte| *byte == b'\n').next().unwrap_or_default();
            let line = String::from_utf8_lossy(line);
            for pattern in line.split_whitespace().skip(1) {
                let pattern = pattern.trim_matches(['"', '`']);
                let pattern = pattern.strip_prefix("all:").unwrap_or(pattern);
                add(folder, super::without_glob(pattern));
            }
        }
        return;
    }
    for sign in UNREAD_BY_OTHERS {
        for at in memchr::memmem::find_iter(text, sign) {
            let before = text.get(..at).unwrap_or_default();
            let start = before.iter().rposition(|byte| is_an_edge(*byte));
            let Some(start) = start.filter(|at| matches!(before.get(*at), Some(b'"' | b'=')))
            else {
                continue;
            };
            let rest = text.get(start + 1..).unwrap_or_default();
            let length = rest.iter().position(|byte| is_an_edge(*byte));
            let path = rest.get(..length.unwrap_or(rest.len())).unwrap_or_default();
            if let Ok(path) = std::str::from_utf8(path) {
                let path = path.trim_start_matches('/');
                add(folder, path);
                add("", path);
            }
        }
    }
}

pub(crate) fn out_of(file: &str, text: &[u8], found: &mut BTreeSet<String>) {
    if matches!(end_of(file), "go" | "rs") {
        inside(file, text, found);
    }
    let has = |sign: &[u8]| memchr::memmem::find(text, sign).is_some();
    if !may_name_others(file) {
        if SETTINGS.contains(&end_of(file)) && !super::is_manifest(file) && has(b"extends") {
            let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
            let all = extended_by(text).filter_map(|path| joined(folder, path));
            found.extend(all.filter(|path| path.starts_with("../")));
        }
        return;
    }
    let is_python = end_of(file) == "py" && has(b"__file__");
    if CODE.contains(&end_of(file)) && (is_python || has(b"..\"") || has(b"..'")) {
        let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
        let all = put_together(text).into_iter();
        let all = all.filter_map(|path| joined(folder, &path));
        found.extend(all.filter(|path| path.starts_with("../")));
    }
    if !has(b"../") {
        return;
    }
    let text = if file == "package.json" {
        Cow::Owned(without_releases(text))
    } else {
        Cow::Borrowed(text)
    };
    let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
    let may_be_either = SEEN_FROM_THE_PACKAGE.contains(&end_of(file)) && !folder.is_empty();
    for (path, is_below_a_name) in paths(&text) {
        let is_from_the_package = is_below_a_name && end_of(file) == "rs";
        let folders = match (is_from_the_package, may_be_either) {
            (true, _) => &[""][..],
            (_, true) => &[folder, ""],
            _ => &[folder],
        };
        let all = folders.iter().filter_map(|folder| joined(folder, path));
        found.extend(all.filter(|path| path.starts_with("../")));
    }
}

pub(crate) fn of_a_command(command: &str) -> BTreeSet<String> {
    let paths = paths(command.as_bytes());
    let found = paths.filter_map(|(path, _)| joined("", path));
    found.filter(|path| path.starts_with("../")).collect()
}

pub(super) fn named_by(name: &str, text: &[u8]) -> Vec<String> {
    if !may_name_others(name) {
        return Vec::new();
    }
    paths(text)
        .filter_map(|(path, _)| joined("", path))
        .collect()
}

pub(super) fn packages_named_by<'t>(name: &str, text: &'t [u8]) -> BTreeSet<&'t str> {
    const LONGEST: usize = 200;
    if !may_name_others(name) {
        return BTreeSet::new();
    }
    let after = |at: usize| {
        let rest = text.get(at + 1..)?;
        let end = rest.iter().take(LONGEST).position(|byte| is_an_edge(*byte));
        let name = std::str::from_utf8(rest.get(..end?)?).ok()?;
        let first = name.chars().next()?;
        let is_scoped = first == '@' && name.contains('/');
        let is_named = || {
            let before = text.get(..at).unwrap_or_default().trim_ascii_end();
            let ends = [
                "from",
                "import",
                "require(",
                "import(",
                "extends\":",
                "extends:",
            ];
            ends.iter().any(|end| before.ends_with(end.as_bytes()))
        };
        (is_scoped || first.is_ascii_alphanumeric() && is_named()).then_some(name)
    };
    memchr::memchr3_iter(b'"', b'\'', b'`', text)
        .filter_map(after)
        .collect()
}

pub(super) fn folder_of_headers(path: &Path) -> Option<&Path> {
    let end = path.extension()?.to_str()?;
    matches!(end, "h" | "hh" | "hpp" | "hxx" | "inl")
        .then(|| path.parent())
        .flatten()
}

const ENDINGS: [&str; 22] = [
    ".ts", ".tsx", ".d.ts", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".json", ".vue",
    ".svelte", ".scss", ".css", ".sass", ".less", ".rb", ".php", ".py", ".ex", ".lua", ".sh",
];

const WRITTEN_AS: [(&str, &[&str]); 4] = [
    (".js", &[".ts", ".tsx"]),
    (".jsx", &[".tsx"]),
    (".mjs", &[".mts"]),
    (".cjs", &[".cts"]),
];

pub(super) fn other_names(path: &str) -> impl Iterator<Item = String> {
    let ended = ENDINGS.iter().map(move |end| format!("{path}{end}"));
    let source = WRITTEN_AS.iter().filter_map(move |(made, sources)| {
        let start = path.strip_suffix(made)?;
        Some(sources.iter().map(move |source| format!("{start}{source}")))
    });
    let part = path
        .rsplit_once('/')
        .into_iter()
        .flat_map(|(folder, name)| [".scss", ".sass"].map(|end| format!("{folder}/_{name}{end}")));
    ended.chain(source.flatten()).chain(part)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{inherited_by_rubocop, of_a_command, out_of, packages_named_by};

    fn found(file: &str, text: &str) -> Vec<String> {
        let mut found = BTreeSet::new();
        out_of(file, text.as_bytes(), &mut found);
        found.into_iter().collect()
    }

    #[test]
    fn only_paths_that_leave_the_package_are_found() {
        for (file, text, wanted) in [
            ("a.ts", "import a from \"../b/c\";", &["../b/c"][..]),
            (
                "src/a.ts",
                "import a from '../b'; import('../../c/d.js')",
                &["../c/d.js"],
            ),
            (
                "src/a.ts",
                "x = `../../../locales/${lang}.json`",
                &["../../locales"],
            ),
            (
                "src/a.ts",
                "// see ../../docs, \"..\" and \"../..\"",
                &["../docs"],
            ),
            ("src/a.ts", "'../../node_modules/left/a.js'", &[]),
            (
                "src/lib.rs",
                "#[path = \"../../b/c.rs\"] mod c;",
                &["../b/c.rs"],
            ),
            (
                "src/lib.rs",
                "include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../b.txt\"))",
                &["../b.txt"],
            ),
            (
                "lib/a.php",
                "require __DIR__ . '/../../b/c.php';",
                &["../b/c.php"],
            ),
            (
                "a.sh",
                ". \"$HERE/../b.sh\"\ncp a ../c/d",
                &["../b.sh", "../c/d"],
            ),
            ("src/a.h", "#include \"../../b/b.h\"", &["../b/b.h"]),
            (
                ".eslintrc.json",
                "{\"extends\": [\"../../.eslintrc.json\"]}",
                &["../../.eslintrc.json"],
            ),
            ("data/a.json", "{\"a\": \"../../b\"}", &[]),
            (
                "package.json",
                "{\"build\": \"node ../s/b.js --outDir ../../out/a > ../log\"}",
                &["../s/b.js"],
            ),
            ("tsconfig.json", "{\"extends\": \"../a.json\"}", &[]),
            ("a.go", "\"../b\"", &[]),
            (
                "lib/a.rb",
                "require File.expand_path('../../../b/c', __FILE__)",
                &["../b/c"],
            ),
            (
                "Gemfile",
                "eval_gemfile File.expand_path(\"../../Gemfile.b\", __FILE__)",
                &["../Gemfile.b"],
            ),
            ("a.css", "@import url(../b/c.css?x);", &["../b/c.css"]),
        ] {
            assert_eq!(found(file, text), wanted, "{file}: {text}");
        }
    }

    #[test]
    fn a_package_names_files_of_its_own_that_others_do_not_read() {
        for (file, text, wanted) in [
            (
                "src/lib.rs",
                "#![doc = include_str!(\"../README.md\")]",
                &["./README.md"][..],
            ),
            (
                "src/a/b.rs",
                "include!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/tests/data.rs\"));",
                &["./src/a/tests/data.rs", "./tests/data.rs"],
            ),
            (
                "build.rs",
                "println!(\"cargo:rerun-if-changed=examples/a.txt\");",
                &["./examples/a.txt"],
            ),
            ("src/lib.rs", "// see tests/a.rs and README.md", &[]),
            (
                "web/web.go",
                "//go:embed testdata/*.html \"all:static\"\nvar files embed.FS",
                &["./web/static", "./web/testdata"],
            ),
        ] {
            assert_eq!(found(file, text), wanted, "{file}: {text}");
        }
    }

    #[test]
    fn scripts_of_a_release_name_nothing_that_a_task_reads() {
        let text = r#"{"scripts": {"prepack": "node \"../../www/a.js\" ../b.js", "build": "node ../c.js"},
            "version" : "1.0.0", "publish": "../d", "prettier": "../e.json"}"#;
        assert_eq!(found("package.json", text), ["../c.js", "../e.json"]);
        assert_eq!(
            found("x/package.json", r#"{"prepack": "../../a"}"#),
            [""; 0]
        );
    }

    #[test]
    fn code_that_runs_in_the_package_names_files_from_there_too() {
        let text = "File('../testdata/a.json')";
        let found_in = |file| found(file, text);
        assert_eq!(found_in("test/a_test.dart"), ["../testdata/a.json"]);
        assert_eq!(found_in("src/main/java/A.java"), ["../testdata/a.json"]);
        assert_eq!(found_in("a_test.go"), ["../testdata/a.json"]);
        assert_eq!(found_in("in/a_test.go"), [""; 0]);
    }

    #[test]
    fn a_path_in_parts_is_put_together() {
        let text = r#"const top = resolve(import.meta.dirname, "../..");
            join(__dirname, "..", "..", "shared", "x.json"); join(top, "shared/y.json");
            `${top}/shared/z.json`; const other = topless + "a";"#;
        let all = ["../shared/x.json", "../shared/y.json", "../shared/z.json"];
        assert_eq!(found("src/a.js", text), all);
        let text = r#"HERE = Path(__file__).resolve().parent
TOP = Path(__file__).resolve().parent.parent
data = TOP / "data" / "a.json"
open(os.path.join(os.path.dirname(__file__), "..", "b.json"))
c = Path(__file__).parents[1] / "c.json"
d = HERE / "d.json""#;
        let all = ["../b.json", "../c.json", "../data/a.json"];
        assert_eq!(found("a.py", text), all);
        assert_eq!(
            found("a.js", "f(...a, '..'); x = ['..']; '..' + b"),
            [""; 0]
        );
    }

    #[test]
    fn settings_in_a_folder_name_only_what_they_extend() {
        let text = r#"{"extends": "../../conf/a.json", "files": "../../lone"}"#;
        assert_eq!(found("conf/a.json", text), ["../conf/a.json"]);
        assert_eq!(found("conf/a.yaml", "extends: ../../a.yaml"), ["../a.yaml"]);
        assert_eq!(found("conf/a.json", r#"{"extends": "./b"}"#), [""; 0]);
    }

    #[test]
    fn settings_of_rubocop_name_others_without_a_dot() {
        let text = "inherit_from:\n  - config/a.yml\n  - '../b.yml'\n\nAllCops:\n  - c.yml\n";
        assert_eq!(inherited_by_rubocop(text), ["config/a.yml", "../b.yml"]);
        assert_eq!(
            inherited_by_rubocop("inherit_from: [a.yml, \"b.yml\"]"),
            ["a.yml", "b.yml"]
        );
    }

    #[test]
    fn settings_name_a_package_only_where_they_load_one() {
        let text = r#"import web from "web"; const a = ["docs", "@shop/rules/base"];
            require('tools'); x = { extends: "shared", plugins: ["react"] }"#;
        let found = packages_named_by("eslint.config.js", text.as_bytes());
        let found: Vec<&str> = found.into_iter().collect();
        assert_eq!(found, ["@shop/rules/base", "shared", "tools", "web"]);
    }

    #[test]
    fn a_command_names_what_it_reads_and_not_what_it_writes() {
        let command =
            "tsc -p ../../check.json --outDir ../../dist/a && cat ../b ../.. | tee > ../c";
        let found: Vec<String> = of_a_command(command).into_iter().collect();
        assert_eq!(found, ["../../check.json", "../b"]);
    }
}
