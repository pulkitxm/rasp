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
    while let Some(open) = OTHER_TAG.captures(rest)
        && let Some((tag, name)) = open.get(0).zip(open.get(1))
    {
        let (before, block) = rest.split_at(tag.start());
        let (opened, inner) = block.split_at(tag.len());
        kept.push_str(before);
        let close = format!("</{}>", name.as_str());
        rest = if opened.ends_with("/>") {
            inner
        } else if let Some((_, after)) = inner.split_once(&close) {
            after
        } else {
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
    rest.starts_with("/*")
        .then(|| rest.find("*/").map_or(rest.len(), |end| end + 2))
}

fn pattern(kept: &str, rest: &str) -> Option<usize> {
    let line = rest.lines().next()?;
    let body = line
        .strip_prefix('/')
        .filter(|body| !body.starts_with(['/', '*']))?;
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

pub(super) fn java_part_of_script(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut read = String::with_capacity(text.len());
    let mut open = 0_usize;
    let mut skipped_from = None;
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        let length = comment(rest)
            .or_else(|| string(rest))
            .or_else(|| pattern(&read, rest));
        let (token, after) = rest.split_at(length.unwrap_or_else(|| next.len_utf8()));
        rest = after;
        if token.starts_with("//") || token.starts_with("/*") {
            continue;
        }
        read.push_str(token);
        match token {
            "{" => {
                let header = kept.trim_end().lines().last().unwrap_or_default();
                let header = header.rsplit(['{', '}', ';']).next().unwrap_or_default();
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
    use super::{java_part_of_pom, java_part_of_script};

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
    fn blocks_of_other_languages_leave_the_pom() {
        let pom = "<artifactId>spotless-maven-plugin</artifactId><java><a/></java><groovy combine.children=\"append\"><importOrder/></groovy><sql/><formats><format/></formats><kotlin>";
        assert_eq!(
            java_part_of_pom(pom),
            "<artifactId>spotless-maven-plugin</artifactId><java><a/></java><kotlin>"
        );
        assert_eq!(java_part_of_pom("<sql>a</sql>"), "<sql>a</sql>");
    }
}
