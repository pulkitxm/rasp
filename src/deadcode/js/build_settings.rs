use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use regex::{Captures, Regex};

use super::parse::source_type;

const LONGEST: usize = 256 * 1024;
const LONGEST_TOGETHER: usize = 1024 * 1024;

const OF_A_TOOL: &[&str] = &[".", "jsconfig", "package", "tsconfig"];

#[expect(clippy::expect_used, reason = "the patterns are literals")]
static IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    let name = r#"["'](\.[^"'\n]+?)["']"#;
    Regex::new(&format!(
        r#"\brequire\(\s*{name}\s*\)|\bimport\s+([^\s"'(){{}},;*]+)\s+from\s*{name}(?:\s*(?:with|assert)\s*\{{[^}}]*\}})?"#
    ))
    .expect("the pattern is valid")
});

pub(super) fn inlined(script: &Path, source: String) -> String {
    if !["\".", "'."].iter().any(|start| source.contains(start)) {
        return source;
    }
    let dir = script.parent().unwrap_or_else(|| Path::new("."));
    let mut known: HashMap<&str, Option<String>> = HashMap::new();
    let mut line = Line::default();
    let mut read = 0;
    let mut added = 0;
    let full = IMPORT.replace_all(&source, |found: &Captures<'_>| {
        let whole = found.get(0).map_or("", |all| all.as_str());
        let start = found.get(0).map_or(0, |all| all.start());
        line.read(source.get(read..start).unwrap_or_default());
        read = start;
        let name = found.get(1).or_else(|| found.get(3));
        let settings = name
            .and_then(|name| source.get(name.range()))
            .filter(|_| !line.is_comment && added <= LONGEST_TOGETHER)
            .and_then(|name| {
                let settings = known.entry(name).or_insert_with(|| settings(dir, name));
                settings.as_deref()
            });
        let Some(settings) = settings else {
            return whole.to_owned();
        };
        added += settings.len();
        found.get(2).map_or_else(
            || format!("({settings})"),
            |name| format!("const {} = {settings}", name.as_str()),
        )
    });
    if added == 0 || added > LONGEST_TOGETHER {
        return source;
    }
    let allocator = Allocator::default();
    let is_valid = Parser::new(&allocator, &full, source_type(script))
        .parse()
        .diagnostics
        .is_empty();
    if is_valid { full.into_owned() } else { source }
}

#[derive(Default)]
struct Line {
    is_comment: bool,
    has_code: bool,
    is_escaped: bool,
    quote: Option<char>,
    before: char,
}

impl Line {
    fn read(&mut self, text: &str) {
        for next in text.chars() {
            if next == '\n' {
                *self = Self::default();
                continue;
            }
            if let Some(quote) = self.quote {
                let is_end = !self.is_escaped && next == quote;
                self.is_escaped = !self.is_escaped && next == '\\';
                self.quote = (!is_end).then_some(quote);
            } else {
                let opens = !self.has_code && matches!(next, '*' | '/');
                self.is_comment |= opens || (next == '/' && self.before == '/');
                self.quote = matches!(next, '"' | '\'' | '`').then_some(next);
                self.has_code |= !next.is_whitespace();
            }
            self.before = next;
        }
    }
}

fn settings(dir: &Path, name: &str) -> Option<String> {
    let mut path = dir.join(name);
    if !path.is_file() {
        if !super::source_candidates(dir, name).is_empty() {
            return None;
        }
        path = dir.join(format!("{name}.json"));
    }
    let file = path.file_name()?.to_str()?;
    if path.extension().is_none_or(|ext| ext != "json")
        || OF_A_TOOL.iter().any(|tool| file.starts_with(tool))
    {
        return None;
    }
    let text = crate::skipped::text(&path)?;
    if text.len() > LONGEST {
        return None;
    }
    serde_json::to_string(&crate::lenient_json::parse(&text)?).ok()
}

#[cfg(test)]
mod tests {
    use super::inlined;

    #[test]
    fn settings_from_json_stand_where_they_are_imported() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("gulpfile.js");
        for (name, text) in [
            (
                "a.json",
                "\u{feff}{\n  // all\n  \"js\": [\"src/**/*.js\"],\n}\n",
            ),
            ("broken.json", "{\"js\": "),
            (".eslintrc.json", "{}"),
            ("package.json", "{}"),
            ("both.json", "{}"),
            ("both.js", ""),
        ] {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        let deep = format!("{}{}", "[".repeat(3000), "]".repeat(3000));
        std::fs::write(dir.path().join("deep.json"), deep).unwrap();
        let json = r#"{"js":["src/**/*.js"]}"#;
        for (source, full) in [
            (
                "const a = require('./a.json');",
                format!("const a = ({json});"),
            ),
            (
                "const a = require(\"./a\").js;",
                format!("const a = ({json}).js;"),
            ),
            (
                "import a from './a.json';\n",
                format!("const a = {json};\n"),
            ),
            (
                "import a from './a.json' with { type: 'json' };\n",
                format!("const a = {json};\n"),
            ),
        ] {
            assert_eq!(inlined(&script, source.to_owned()), full);
        }
        let after_a_link = "const home = 'http://x.org/\\'', a = require('./a.json');";
        assert_eq!(
            inlined(&script, after_a_link.to_owned()),
            after_a_link.replace("require('./a.json')", &format!("({json})"))
        );
        for source in [
            "const a = 1; // require('./a.json')",
            "const a = 'b'; // require('./a.json')",
            "/*\n * require('./a.json')\n */",
            "/*\n require('./a.json')\n",
            "const a = require('./broken.json');",
            "const a = require('./gone.json');",
            "const a = require('./deep.json');",
            "const a = require('./.eslintrc.json');",
            "const a = require('./package.json');",
            "const a = require('./both');",
        ] {
            assert_eq!(inlined(&script, source.to_owned()), source);
        }
    }

    #[test]
    fn settings_that_are_imported_many_times_are_not_inlined_without_end() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("gulpfile.js");
        let long = format!("{{\"js\":[\"{}\"]}}", "x".repeat(200_000));
        std::fs::write(dir.path().join("a.json"), long).unwrap();
        let source = |count: usize| {
            let lines = (0..count).map(|at| format!("const a{at} = require('./a.json');\n"));
            lines.collect::<String>()
        };
        assert!(inlined(&script, source(5)).len() > 1_000_000);
        for count in [6, 10_000] {
            assert_eq!(inlined(&script, source(count)), source(count));
        }
    }
}
