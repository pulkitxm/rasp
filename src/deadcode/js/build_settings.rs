use std::path::Path;
use std::sync::LazyLock;

use oxc_allocator::Allocator;
use oxc_parser::Parser;
use regex::{Captures, Regex};

use super::parse::source_type;

const LONGEST: usize = 256 * 1024;

const OF_A_TOOL: &[&str] = &[".", "jsconfig", "package", "tsconfig"];

#[expect(clippy::expect_used, reason = "the patterns are literals")]
static IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    let name = r#"["'](\.[^"'\n]+?)["']"#;
    Regex::new(&format!(
        r"\brequire\(\s*{name}\s*\)|\bimport\s+([\w$]+)\s+from\s*{name}(?:\s*(?:with|assert)\s*\{{[^}}]*\}})?"
    ))
    .expect("the pattern is valid")
});

pub(super) fn inlined(script: &Path, source: String) -> String {
    let dir = script.parent().unwrap_or_else(|| Path::new("."));
    let mut count = 0;
    let full = IMPORT.replace_all(&source, |found: &Captures<'_>| {
        let whole = found.get(0).map_or("", |all| all.as_str());
        let start = found.get(0).map_or(0, |all| all.start());
        let name = found.get(1).or_else(|| found.get(3));
        let settings = name
            .filter(|_| !is_in_a_comment(source.get(..start).unwrap_or_default()))
            .and_then(|name| settings(dir, name.as_str()));
        let Some(settings) = settings else {
            return whole.to_owned();
        };
        count += 1;
        found.get(2).map_or_else(
            || format!("({settings})"),
            |name| format!("const {} = {settings}", name.as_str()),
        )
    });
    if count == 0 {
        return source;
    }
    let allocator = Allocator::default();
    let is_valid = Parser::new(&allocator, &full, source_type(script))
        .parse()
        .diagnostics
        .is_empty();
    if is_valid { full.into_owned() } else { source }
}

fn is_in_a_comment(before: &str) -> bool {
    let line = before.rsplit('\n').next().unwrap_or_default();
    line.contains("//") || line.trim_start().starts_with(['*', '/'])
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
    let text = crate::engine::read_text(&path).ok()?;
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
        for source in [
            "const a = 1; // require('./a.json')",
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
}
