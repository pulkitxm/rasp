use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

const OTHER_LANGUAGES: &[&str] = &[
    "antlr4",
    "asciidoc",
    "cpp",
    "css",
    "flexmark",
    "formats",
    "freshmark",
    "gherkin",
    "go",
    "groovy",
    "groovyGradle",
    "javascript",
    "json",
    "kotlin",
    "kotlinGradle",
    "markdown",
    "pom",
    "protobuf",
    "python",
    "rdf",
    "scala",
    "shell",
    "sql",
    "tableTest",
    "toml",
    "typescript",
    "yaml",
];

static OTHER_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    let names = OTHER_LANGUAGES.join("|");
    #[expect(clippy::expect_used, reason = "every name is a literal")]
    Regex::new(&format!(
        r#"(?:^|[.\s(])(?:(?:{names})\s*(?:\(\s*\))?|format\s*\(?\s*["'][^"']*["'](?:\s*,[^{{}};]*|\s*\)?))\s*$"#
    ))
    .expect("the pattern is valid")
});

static OTHER_TAG: LazyLock<Regex> = LazyLock::new(|| {
    let names = OTHER_LANGUAGES.join("|");
    #[expect(clippy::expect_used, reason = "every name is a literal")]
    Regex::new(&format!(r"<({names})(?:\s[^>]*|/)?>")).expect("the pattern is valid")
});

pub(super) fn java_part_of_pom(text: &str) -> String {
    if !text.contains("spotless") {
        return text.to_owned();
    }
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    let mut never_closed = HashSet::new();
    while let Some(open) = OTHER_TAG.captures(rest)
        && let Some((tag, name)) = open.get(0).zip(open.get(1))
    {
        let (before, block) = rest.split_at(tag.start());
        let (opened, inner) = block.split_at(tag.len());
        kept.push_str(before);
        let name = name.as_str();
        let after = (!opened.ends_with("/>") && !never_closed.contains(name))
            .then(|| inner.split_once(&format!("</{name}>")))
            .flatten();
        rest = if opened.ends_with("/>") {
            inner
        } else if let Some((_, after)) = after {
            after
        } else {
            _ = never_closed.insert(name);
            kept.push_str(opened);
            inner
        };
    }
    kept + rest
}

fn comment(rest: &str) -> Option<usize> {
    if rest.starts_with("//") {
        return Some(rest.find('\n').unwrap_or(rest.len()));
    }
    let inside = rest.strip_prefix("/*")?;
    Some(inside.find("*/").map_or(rest.len(), |end| end + 4))
}

fn pattern(kept: &str, rest: &str) -> Option<usize> {
    let body = rest
        .strip_prefix('/')
        .filter(|body| !body.starts_with(['/', '*']))?;
    let body = body.lines().next()?;
    let before = kept.trim_end_matches([' ', '\t']);
    if !before.ends_with(['=', '(', ',', '~', '[', ':', '{', '\n']) {
        return None;
    }
    let mut escaped = false;
    let end = body.char_indices().find(|(_, c)| {
        let ends = !escaped && *c == '/';
        escaped = !escaped && *c == '\\';
        ends
    })?;
    Some(end.0 + 2)
}

fn string(rest: &str) -> Option<usize> {
    for quotes in [r#"""""#, "'''"] {
        if let Some(body) = rest.strip_prefix(quotes) {
            return Some(body.find(quotes).map_or(rest.len(), |end| end + 6));
        }
    }
    quoted(rest)
}

pub(super) fn without_strings(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        let length = string(rest).or_else(|| pattern(&plain, rest));
        let (token, after) = rest.split_at(length.unwrap_or_else(|| next.len_utf8()));
        rest = after;
        if length.is_none() {
            plain.push_str(token);
            continue;
        }
        plain.extend(token.bytes().enumerate().map(|(at, byte)| match byte {
            b'\n' => '\n',
            _ if at == 0 || at + 1 == token.len() => '"',
            _ => ' ',
        }));
    }
    plain
}

enum Part {
    Text(char),
    Code,
}

fn quoted(rest: &str) -> Option<usize> {
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let mut parts = vec![Part::Text(quote)];
    let mut chars = rest.char_indices().skip(1).peekable();
    while let Some((at, next)) = chars.next() {
        match (parts.last()?, next) {
            (Part::Text(_), '\\') => _ = chars.next(),
            (Part::Text('"'), '$') if chars.next_if(|(_, c)| *c == '{').is_some() => {
                parts.push(Part::Code);
            }
            (Part::Text(quote), next) if next == *quote || next == '\n' => _ = parts.pop(),
            (Part::Code, '{') => parts.push(Part::Code),
            (Part::Code, '}') => _ = parts.pop(),
            (Part::Code, '"' | '\'') => parts.push(Part::Text(next)),
            _ => {}
        }
        if parts.is_empty() {
            return Some(at + next.len_utf8());
        }
    }
    Some(rest.len())
}

fn tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut read = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        let length = comment(rest)
            .or_else(|| string(rest))
            .or_else(|| pattern(&read, rest));
        let (token, after) = rest.split_at(length.unwrap_or_else(|| next.len_utf8()));
        rest = after;
        if !token.starts_with("//") && !token.starts_with("/*") {
            read.push_str(token);
            tokens.push(token);
        }
    }
    tokens
}

pub(super) fn without_comments(text: &str) -> String {
    tokens(text).concat()
}

fn header(before: &str) -> &str {
    before
        .trim_end()
        .rsplit(['{', '}', ';', '\n'])
        .next()
        .unwrap_or_default()
}

#[derive(Debug, Default, Clone)]
pub(super) struct Block {
    pub(super) header: String,
    pub(super) around: Vec<String>,
    pub(super) text: String,
}

const LONGEST_CHAIN: usize = 20;
const DEEPEST_BLOCK: usize = 100;

fn whole_header(before: &str) -> String {
    let mut lines = before.trim_end().lines().rev().take(LONGEST_CHAIN);
    let mut whole = header(before).to_owned();
    if whole.trim_start().starts_with('.') {
        lines
            .next()
            .unwrap_or_default()
            .trim()
            .clone_into(&mut whole);
        while whole.starts_with('.')
            && let Some(line) = lines.next()
        {
            whole = format!("{}{whole}", line.trim());
        }
    } else {
        _ = lines.next();
    }
    let above = lines.map(str::trim).find(|line| !line.is_empty());
    let above = above.unwrap_or_default();
    let is_condition = (above.starts_with("if") && above.ends_with(')')) || above.ends_with("else");
    if is_condition {
        whole = format!("{above} {whole}");
    }
    whole
}

pub(super) fn parts(text: &str) -> Vec<(Vec<String>, String)> {
    let mut read = String::with_capacity(text.len());
    let mut done = Vec::new();
    let mut open: Vec<(String, String)> = Vec::new();
    let mut top = String::new();
    let mut deeper = 0_usize;
    for token in tokens(text) {
        match token {
            "{" if open.len() == DEEPEST_BLOCK => deeper += 1,
            "}" if deeper > 0 => deeper -= 1,
            "{" => open.push((whole_header(&read), String::new())),
            "}" => {
                if let Some((header, text)) = open.pop() {
                    let around = open.iter().map(|(header, _)| header.clone());
                    done.push((around.chain([header]).collect(), text));
                }
                open.last_mut()
                    .map_or(&mut top, |(_, text)| text)
                    .push_str("{}\n");
            }
            token => open
                .last_mut()
                .map_or(&mut top, |(_, text)| text)
                .push_str(token),
        }
        read.push_str(token);
    }
    done.push((Vec::new(), top));
    done
}

pub(super) fn blocks_where(text: &str, is_wanted: impl Fn(&str) -> bool) -> (Vec<Block>, String) {
    let mut blocks: Vec<Block> = Vec::new();
    let mut outside = String::with_capacity(text.len());
    let mut read = String::with_capacity(text.len());
    let mut open: Vec<String> = Vec::new();
    let mut inside = None;
    for token in tokens(text) {
        if token == "}" {
            drop(open.pop());
            if inside == Some(open.len()) {
                inside = None;
            }
        }
        if inside.is_none() {
            outside.push_str(token);
        } else if let Some(block) = blocks.last_mut() {
            block.text.push_str(token);
        }
        if token == "{" {
            let header = header(&read).to_owned();
            if inside.is_none() && is_wanted(&header) {
                inside = Some(open.len());
                blocks.push(Block {
                    header: header.clone(),
                    around: open.clone(),
                    text: String::new(),
                });
            }
            open.push(header);
        }
        read.push_str(token);
    }
    (blocks, outside)
}

pub(super) fn java_part_of_script(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut open = 0_usize;
    let mut skipped_from = None;
    for token in tokens(text) {
        match token {
            "{" => {
                let header = header(&kept);
                let is_java = header.contains("JavaExtension");
                if skipped_from.is_none() && !is_java && OTHER_BLOCK.is_match(header) {
                    skipped_from = Some(open);
                }
                open += 1;
            }
            "}" => {
                open = open.saturating_sub(1);
                if skipped_from == Some(open) {
                    skipped_from = None;
                    continue;
                }
            }
            _ => {}
        }
        if skipped_from.is_none() {
            kept.push_str(token);
        }
    }
    if skipped_from.is_some() || open != 0 {
        return text.to_owned();
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::{java_part_of_pom, java_part_of_script, parts};

    #[test]
    fn blocks_of_other_languages_leave_the_script() {
        let script = "spotless {\n  java { target '{**/*.java' /* { */ googleJavaFormat() }\n  groovy { importOrder(); x { y() } }\n  kotlinGradle() { a() } // it's {\n  format 'misc', { b() }\n  format(\"xml\") { c() }\n  format(\"a\", B::class.java) { importOrder() }\n  java { d(\"\"\"}\"\"\") }\n}\nspotless.kotlin { e() }\nafter()\n";
        assert_eq!(
            java_part_of_script(script),
            "spotless {\n  java { target '{**/*.java'  googleJavaFormat() }\n  groovy \n  kotlinGradle()  \n  format 'misc', \n  format(\"xml\") \n  format(\"a\", B::class.java) \n  java { d(\"\"\"}\"\"\") }\n}\nspotless.kotlin \nafter()\n"
        );
        let pattern = "def p = ~/src\\/*.java/\ndef half = one / two /* { */\njava { aosp() }\n";
        assert_eq!(
            java_part_of_script(pattern),
            "def p = ~/src\\/*.java/\ndef half = one / two \njava { aosp() }\n"
        );
        for open in [
            "java {",
            "a = /b",
            "a('",
            "/* b",
            "\"\"\"c",
            "}}}",
            "kotlin {",
            "\u{e9}'\\",
        ] {
            assert!(java_part_of_script(open).len() <= open.len());
        }
    }

    #[test]
    fn java_blocks_and_nested_strings_are_kept_whole() {
        for script in [
            "format 'main', com.diffplug.gradle.spotless.JavaExtension, { aosp() }\n",
            "format(\"main\", JavaExtension::class.java) { aosp() }\n",
            "val a = \"${if (x) \"{\" else \"é\"}\"\njava { b(\"${ \") }\n",
        ] {
            assert_eq!(java_part_of_script(script), script);
        }
        assert_eq!(
            java_part_of_script(
                "val a = \"${if (x) \"{\" else \"\"}\"\nkotlin { importOrder() }\njava { aosp() }\n"
            ),
            "val a = \"${if (x) \"{\" else \"\"}\"\nkotlin \njava { aosp() }\n"
        );

        let deep = format!("a = {}\njava {{ aosp() }}\n", "\"${".repeat(100_000));
        let started = std::time::Instant::now();
        assert_eq!(java_part_of_script(&deep), deep);
        assert!(started.elapsed().as_secs() < 5);
    }

    #[test]
    fn a_build_that_opens_blocks_without_end_is_read_in_time() {
        let started = std::time::Instant::now();
        let deep = format!("a{}b{}", "{".repeat(30_000), "}".repeat(30_000));
        let found = parts(&deep);
        assert_eq!(found.len(), 101);
        assert!(
            found
                .iter()
                .any(|(around, text)| around.len() == 100 && text == "b")
        );
        assert_eq!(parts(&"{}".repeat(30_000)).len(), 30_001);
        let pom = format!("spotless{}", "<sql>".repeat(30_000));
        assert_eq!(java_part_of_pom(&pom), pom);
        assert!(started.elapsed().as_secs() < 20);
    }

    #[test]
    fn blocks_of_other_languages_leave_the_pom() {
        let pom = "<artifactId>spotless-maven-plugin</artifactId><java><a/></java><groovy combine.children=\"append\"><importOrder/></groovy><sql/><formats><format/></formats><kotlin>";
        assert_eq!(
            java_part_of_pom(pom),
            "<artifactId>spotless-maven-plugin</artifactId><java><a/></java><kotlin>"
        );
        assert_eq!(java_part_of_pom("<sql>a</sql>"), "<sql>a</sql>");
    }
}
