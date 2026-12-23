use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

use crate::lang::Lang;

const REACH: usize = 16 * 1024;
const GO_START: &str = "// Code generated ";
const GO_END: &str = " DO NOT EDIT.";

const BLOCKS: &[(&str, &str)] = &[
    ("/*", "*/"),
    ("<!--", "-->"),
    ("<%--", "--%>"),
    ("<%#", "%>"),
    ("{{!--", "--}}"),
    ("{{!", "}}"),
    ("{#", "#}"),
    ("{-", "-}"),
    ("(*", "*)"),
    ("@*", "*@"),
    ("<#", "#>"),
    ("--[[", "]]"),
    ("--[=[", "]=]"),
    ("\n=begin", "\n=end"),
];
const PYTHON_BLOCKS: &[(&str, &str)] = &[("\"\"\"", "\"\"\""), ("'''", "'''")];
const LINES: &[&str] = &[
    "//", "#", "--", ";", "%", "::", "REM ", "rem ", "Rem ", "@REM ", "@rem ", ".. ",
];
const BEFORE_A_HEADER: &[&str] = &[
    "#!",
    "#[",
    "<?",
    "?>",
    "<!DOCTYPE",
    "<!doctype",
    "\"use ",
    "'use ",
    "@charset",
    "---",
    "%YAML",
    "%TAG",
    "package ",
    "declare(",
    "@echo off",
];
const TEMPLATES: &[&str] = &[
    "mustache",
    "handlebars",
    "hbs",
    "inja",
    "stencil",
    "tmpl",
    "tpl",
    "gotmpl",
    "template",
    "liquid",
    "jinja",
    "jinja2",
    "j2",
    "njk",
    "erb",
    "ejs",
    "tera",
    "tt",
    "ftl",
    "vm",
    "stg",
];
const DIRECTIVES: &[&str] = &[
    "if",
    "ifdef",
    "ifndef",
    "elif",
    "else",
    "endif",
    "define",
    "undef",
    "pragma",
    "include",
    "include_next",
    "import",
    "nullable",
    "error",
    "warning",
    "line",
    "region",
];

pub(super) fn says_so(rel: &str, text: &str) -> bool {
    let lang = Lang::detect(rel);
    let ext = rel.rsplit('.').next().unwrap_or("");
    if TEMPLATES.contains(&ext) {
        return false;
    }
    if lang == Lang::Go && follows_the_go_convention(text) {
        return true;
    }
    let mut end = text.len().min(REACH);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let text = text.get(..end).unwrap_or(text);
    if matches!(lang, Lang::Java | Lang::Kotlin) && has_the_annotation(text) {
        return true;
    }
    let mut has_words = false;
    each_comment(rel, text, lang, &mut |comment| {
        has_words |= may_name_a_generator(comment.text);
    });
    if !has_words {
        return false;
    }
    let header = leading_comments(rel, text, lang);
    may_be_a_header(&header) && is_a_header(&header)
}

fn follows_the_go_convention(text: &str) -> bool {
    let mut in_block = false;
    for line in text.lines() {
        if line
            .strip_prefix(GO_START)
            .is_some_and(|rest| rest.ends_with(GO_END))
        {
            return true;
        }
        let mut rest = line.trim_start_matches(['\u{feff}', ' ', '\t']);
        loop {
            if in_block {
                let Some((_, after)) = rest.split_once("*/") else {
                    break;
                };
                in_block = false;
                rest = after;
            }
            rest = rest.trim_start();
            if let Some(inside) = rest.strip_prefix("/*") {
                in_block = true;
                rest = inside;
            } else if rest.is_empty() || rest.starts_with("//") {
                break;
            } else {
                return false;
            }
        }
    }
    false
}

fn has_the_annotation(text: &str) -> bool {
    static ANNOTATION: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(
            r#"(?m)^@(?:file:)?(?:(?:javax|jakarta)\.annotation\.(?:processing\.)?)?Generated\(\s*(?:value\s*=\s*)?[\[{]?\s*""#,
        )
        .ok()
    });
    let mut calls = memchr::memmem::find_iter(text.as_bytes(), "Generated(");
    calls.next().is_some()
        && ANNOTATION
            .as_ref()
            .is_some_and(|annotation| annotation.is_match(text))
}

fn may_name_a_generator(text: &str) -> bool {
    static WORDS: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new("(?i)generated|edit|modif|chang|touch|alter|created|maintained|made|produced")
            .ok()
    });
    WORDS.as_ref().is_some_and(|words| words.is_match(text))
}

fn may_be_a_header(header: &str) -> bool {
    static WORDS: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r"generated|(?:not|n't|n\x{2019}t|never)[ \n]+(?:to )?(?:be )?(?:manually[ \n]+)?(?:edit|modif|chang|touch|alter)|created by|maintained automatically by|, made (?:by|from)|produced by gperf")
            .ok()
    });
    WORDS.as_ref().is_some_and(|words| words.is_match(header))
}

struct Comment<'a> {
    text: &'a str,
    is_block: bool,
    follows_a_break: bool,
}

fn leading_comments(rel: &str, text: &str, lang: Lang) -> String {
    let mut header = String::new();
    let mut is_open = false;
    let has_examples = lang == Lang::Python || is_starlark(rel);
    each_comment(rel, text, lang, &mut |comment| {
        is_open &= !comment.follows_a_break;
        if !comment.is_block {
            add(&mut header, &mut is_open, comment.text);
            return;
        }
        is_open = false;
        let is_quote = |line: &&str| {
            line.trim_start_matches([' ', '\t', '*'])
                .strip_prefix("// ")
                .is_some()
        };
        let mut own: Vec<&str> = comment
            .text
            .lines()
            .filter(|line| !is_quote(line))
            .collect();
        if has_examples {
            own = without_examples(&own);
        }
        add(&mut header, &mut is_open, &own.join("\n"));
        is_open = false;
    });
    header
}

fn is_starlark(rel: &str) -> bool {
    [".bzl", ".star", ".bazel"]
        .iter()
        .any(|end| rel.ends_with(end))
}

fn each_comment(rel: &str, text: &str, lang: Lang, each: &mut dyn FnMut(Comment<'_>)) {
    let is_page = matches!(lang, Lang::Markdown) || super::is_readme(rel);
    let is_starlark = is_starlark(rel);
    let mut is_new_line = true;
    let mut follows_a_break = false;
    let mut rest = text.trim_start_matches('\u{feff}');
    loop {
        let start = rest.trim_start();
        let gap = rest.get(..rest.len() - start.len()).unwrap_or("");
        let begins_a_line = is_new_line || gap.contains('\n');
        is_new_line = false;
        follows_a_break |= gap.contains('\n');
        rest = start;
        if rest.is_empty() {
            break;
        }
        if let Some((inside, after)) = block(rest, lang, begins_a_line, is_starlark) {
            each(Comment {
                text: inside,
                is_block: true,
                follows_a_break,
            });
            follows_a_break = false;
            rest = after;
            continue;
        }
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        if let Some(tag) = ["<?php", "<?hh"]
            .iter()
            .find_map(|tag| line.strip_prefix(tag))
        {
            rest = rest.get(line.len() - tag.len()..).unwrap_or("");
            continue;
        }
        if !is_before_a_header(line, lang) {
            let Some(inside) = line_comment(rel, line, lang)
                .filter(|inside| !is_page && !inside.trim_start().starts_with("#region"))
            else {
                break;
            };
            each(Comment {
                text: inside,
                is_block: false,
                follows_a_break,
            });
            follows_a_break = false;
        }
        rest = after;
        is_new_line = true;
    }
}

fn without_examples<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let depth = |line: &str| line.len() - line.trim_start().len();
    let mut introduced = None;
    let mut own = Vec::new();
    let mut last = "";
    for line in lines {
        if line.trim().is_empty() {
            own.push(*line);
            continue;
        }
        if last.trim_end().ends_with(':') && introduced.is_none() && depth(line) > depth(last) {
            introduced = Some(depth(last));
        }
        introduced = introduced.filter(|above| depth(line) > *above);
        if introduced.is_none() {
            own.push(*line);
        }
        last = line;
    }
    own
}

fn block(rest: &str, lang: Lang, begins_a_line: bool, is_starlark: bool) -> Option<(&str, &str)> {
    let python = if lang == Lang::Python || is_starlark {
        PYTHON_BLOCKS
    } else {
        &[]
    };
    BLOCKS.iter().chain(python).find_map(|(open, close)| {
        let inside = match open.strip_prefix('\n') {
            Some(open) if begins_a_line => rest.strip_prefix(open),
            Some(_) => None,
            None => rest.strip_prefix(open),
        }?;
        Some(inside.split_once(close).unwrap_or((inside, "")))
    })
}

fn is_before_a_header(line: &str, lang: Lang) -> bool {
    let has_directives = matches!(lang, Lang::C | Lang::Cpp | Lang::CSharp | Lang::Swift);
    let is_directive = || {
        let name = line.strip_prefix('#')?.trim_start();
        let word = name
            .split(|c: char| !c.is_ascii_alphabetic() && c != '_')
            .next()?;
        Some(DIRECTIVES.contains(&word))
    };
    BEFORE_A_HEADER.iter().any(|start| line.starts_with(start))
        && !(lang == Lang::Go && line.starts_with("package "))
        || has_directives && is_directive() == Some(true)
}

fn line_comment<'a>(rel: &str, line: &'a str, lang: Lang) -> Option<&'a str> {
    let ext = rel.rsplit('.').next().unwrap_or("");
    let own = match ext.to_ascii_lowercase().as_str() {
        "vb" | "vbs" | "bas" | "frm" => "'",
        "vim" => "\"",
        "f" | "f90" | "f95" | "f03" | "f08" | "properties" => "!",
        _ => "//",
    };
    if lang == Lang::Css {
        return None;
    }
    LINES
        .iter()
        .chain([&own])
        .find_map(|mark| line.strip_prefix(mark))
}

fn expects_more(line: &str) -> bool {
    line.split_whitespace().nth(1).is_some()
        && line.ends_with(|c: char| c.is_alphabetic() || matches!(c, ',' | ':'))
}

fn add(header: &mut String, is_open: &mut bool, comment: &str) {
    for line in comment.lines() {
        let line = line.trim_matches(|c: char| {
            c.is_whitespace()
                || !c.is_ascii() && !c.is_alphanumeric()
                || matches!(
                    c,
                    '*' | '!' | '#' | '/' | ';' | '%' | '-' | '=' | '~' | '_' | '|' | '+'
                )
        });
        let line = line.strip_prefix("' ").unwrap_or(line);
        let last = header
            .trim_end_matches('\n')
            .rsplit('\n')
            .next()
            .unwrap_or("");
        let introduces = last.ends_with(':')
            && last.split_whitespace().nth(3).is_some()
            && QUOTED.as_ref().is_some_and(|quoted| quoted.is_match(last));
        let goes_on = line.starts_with(char::is_lowercase)
            || introduces
            || line.starts_with('@') && (last.ends_with(':') || last.ends_with(" is"));
        if *is_open && goes_on && header.ends_with('\n') {
            _ = header.pop();
        }
        *is_open = expects_more(line);
        for word in line.split_whitespace() {
            if !header.is_empty() && !header.ends_with('\n') {
                header.push(' ');
            }
            header.push_str(&with_plain_letters(&word.to_lowercase()));
        }
        header.push('\n');
    }
}

fn with_plain_letters(word: &str) -> Cow<'_, str> {
    static OTHER: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"[\w&&[^\x00-\x7F]]").ok());
    if word.is_ascii() {
        return Cow::Borrowed(word);
    }
    OTHER
        .as_ref()
        .map_or(Cow::Borrowed(word), |other| other.replace_all(word, "_"))
}

fn pattern(text: &str) -> Option<Regex> {
    let text = text
        .replace(r"\b", r"(?-u:\b)")
        .replace(r"\w", "[[:word:]]")
        .replace(r"\W", "[^[:word:]]")
        .replace(r"\d", "[0-9]")
        .replace(r"\s", r"[ \n]")
        .replace(r"\S", r"[^ \n]");
    Regex::new(&text).ok()
}

static QUOTED: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r"\b(?:banner|headers?|text|lines?|comments?|examples?|notice|phrase|sentence|marker|(?:start|begin)s? with(?: these words)?|says?|reads|looks? like|such as|expected output of)\b|\b(?:every|each|files)\b.*\b(?:contains?|words):$",
    )
});

const PROHIBITION: &str = r"(?:do not|don't|don\x{2019}t|never)\s+(?:manually\s+)?(?:edit|modify|change|touch|alter)|not\s+(?:to\s+)?(?:be\s+)?(?:manually\s+)?(?:edited|modified|changed)|(?:editing|modifying|changing) (?:it|this file)[^\n]*not advised|any (?:edits|changes) [^\n]*will be (?:discarded|lost|overwritten)|any local changes?,? (?:(?:made |to |in )|(?:they )?will)|changes (?:made )?(?:(?:in|to) (?:this|the) (?:file|code)|here|will)|will be (?:lost|overwritten|regenerated)";

static SENTENCES: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let auto = r"(?:(?:auto(?:matically)?|machine|computer|programmatically)[\s-]*)";
    let by = r"(?:by|from|with|using|via|based on|through)\b";
    let whole = "(?:source |header |go |java |python |typescript |javascript )?(?:file|dockerfile|makefile|workflow|script)";
    let part = "(?:source )?(?:file|code|source|class|module|package|header|schema|configuration)";
    let was = "(?:is|was|has been|gets|is being)";
    let alone = format!(
        r"(?:\s*(?:[.!;()\x{{2013}}\x{{2014}}]|:\s*(?:please\s+)?(?:$|see(?:$|\s+(?:the )?(?:\S*[/.]\w|readme))|run\s+(?:[`'\x22]|\S*/|(?:make|npm|npx|yarn|pnpm|bun|cargo|go|python3?|bazel|just|task|mix|rake|bundle|php|node|deno|dotnet|mvn|gradle)\b)|edit\s+(?:the )?\S*[/.]\w|{PROHIBITION})|$)|\s+-|,\s*(?:please\s+)?(?:{PROHIBITION}))"
    );
    let end = r"\s*(?:[.!\x{2013}\x{2014}-]|$)";
    let edit = "(?:edit|modify|change|touch|alter)";
    let not = r"(?:please\s+)?(?:do not|don't|don\x{2019}t|never)(?:\s+manually)?";
    let note =
        r"(?:(?:note|warning|attention|caution|important|notice|danger)\b[\s:!,-]*(?:that\s+)?)*";
    let forbid = format!(
        r"{not} {edit}(?:\s*(?:[.!;:,)*\x{{2013}}\x{{2014}}-]|$)|\s+(?:it|this|manually|directly|by hand|unless|the file)\b)"
    );
    let start = r"(?:^|[.;!|)] ?|\s[\x{2013}\x{2014}-]+\s)\s*";
    pattern(&format!(
        r"(?mx)
        (?-x:{start})(?-x:{note})(?:
            (?-x:(?:this is )?code generated\b[^\n]*\b{forbid})
            |(?-x:this {whole} {was} (?:an? )?{auto}?generated(?: automatically)?\s+(?:and\b|file\b|code\b|{not}\b))
            |(?-x:this {part} {was} {auto}?generated {by})
            |(?-x:(?:this file is )?{auto}generated(?: (?:source|header|{whole}|{part}))?\s+{not}\b)
            |(?-x:(?:this {whole} {was} (?:an? )?{auto}?generated(?: automatically)?|this {part} {was} {auto}generated|(?:this file is )?{auto}generated(?: (?:source|header|{whole}|{part}))?|this is an? {auto}?generated (?:source |header )?file)(?:{alone}|\s+{by}))
            |(?-x:(?:this is (?:an? )?)?(?:cmake |{auto})?generated (?:source |header )?(?:file|code|source|class|script)\s*[.!,;:()\x{{2013}}\x{{2014}}-]*\s*{not}(?: {edit}|$))
            |(?-x:(?:this (?:\w+ )?{part} {was} |this is |data )?{auto}?generated {by} (?:the )?[`'\x22]?[\w./$-]*\w\.(?:py|php|m?js|ts|pl|rb|sh|ps1|awk|lua|exe|jar|cmake)\b)
            |(?-x:this is an? {auto}?generated (?:source |header )?file,)
            |(?-x:{not} {edit}(?: directly| manually)?\s*[.!,;:]*\s*(?:this file {was} )?{auto}?generated (?:automatically )?{by})
            |(?-x:(?:this {whole} {was} )?(?:{auto}|this {whole} {was} )generated:[^\n]*\n?[^\n]*\b{forbid})
            |(?-x:this {whole} {was} (?:an? )?{auto}generated(?: automatically)?:)
            |(?-x:generated:\s*{forbid})
            |(?-x:{not} {edit}\s+(?:the contents? of )?this (?:\w+ )?file(?: (?:directly|manually|by hand|by yourself|yourself))*\s*(?:[.!;:(\x{{2013}}\x{{2014}}-]|$))
            |(?-x:this file (?:should|must|is) not (?:to )?be (?:manually )?(?:edited|modified|changed))
        )
        |(?-x:{start})(?:
            (?-x:(?:@[\w-]+\s+)*(?:[\w-]+\.\w+ )?(?:this (?:file|module|code) {was} )?(?:automatically )?@generated(?:\s+(?:(?:automatically )?by|from|signedsource)\b|{alone}))
            |(?-x:(?:this )?file {auto}?generated(?: automatically)?(?:{alone}|\s+{by}))
            |(?-x:{not} {edit} (?:(?:it )?(?:manually|by hand)|it directly){end})
        )
        |^(?:
            (?-x:<auto-?generated\s*/?>(?:$|.*</auto-?generated>))
            |(?-x:generated automatically (?:from \S+ )?by \w)
            |(?-x:created by cgo -godefs)
            |(?-x:(?:\W*(?:form|widget) (?:implementation )?generated from reading ui file|meta object code from reading c\+\+ file|created by: (?:the resource compiler for (?:qt|py)|the qt meta object compiler|(?:py)?qt\d? (?:ui code generator|user interface compiler)))\b)
            |(?-x:a bison parser, made (?:by|from) )
            |(?-x:(?:ansi-c|c\+\+|kr-c|c) code produced by gperf\b)
            |(?-x:(?:a lexical scanner generated by flex|parser generated by jison|(?:makefile|config\.h)\.in generated by auto|config\.h\.in\. generated from configure|(?:\w+ )?mocks generated by mockito))
        )
        |(?-x:(?:{not} {edit}[\s.!,;:-]+(?:it )?(?:as |because |since )?this (?:file|code) {was} {auto}?generated\b))
        |(?-x:\b{auto}generated {by} [^\s,]+\.\w+, (?:please )?{not} {edit})
        ",
    ))
});

static BY_A_TOOL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(&format!(
        r"(?m)^(?:\S+\. |(?:this )?code )?(?:is |was )?generated (?:code )?(?:automatically )?(?:by|using|with|from)\b[:\s]*(?:the\s+)?[`'\x22]?(?:(?:swift generator plugin for the )?protocol buffer|grpc\b|microsoft \(r\) autorest|autorest\b|apple swift version|cython\b|nanopb|upb\b|swiftgen|sourcery|r\.swift|dagger|gnu autoconf|automake|swig\b|bison\b|flex \d|re2c|ragel|jflex|javacc|coffeescript|livescript|haxe|rescript|bucklescript|purs\b|peg\.js|peggy|nearley|delombok|open[ -]?api|@?openapi|ariadne-codegen|swagger|https?://(?:openapi-generator\.tech|github\.com/(?:swagger-api|openapitools))|nswag|orval\b|sqlc\b|thrift|flatbuffers|flatc\b|rust-bindgen|cbindgen|gpb_compile|wayland-scanner|protoc\b|wsdl2|wsimport|xjc|graphql[ -]code|prisma\b|hasura|datamodel-codegen|diesel cli|sea-orm-codegen|wrangler\b|terragrunt|unplugin-|generateds|smithy-|ts-to-zod|snowball|\S+ by snowball|vite-plugin-|graphviz|\S+\.g4? by antlr|\S+ by antlr|antlr|\S+\.in by configure|dts-bundle-generator)|^\W*seaorm\W+entity[.,] @?generated by |^smithy-\w+ generated code|^generated__ by terraform|^generated by the jasper component|^types generated for queries found in [`'\x22]|^this file is maintained automatically by|^generated by jtb \d|^generated\s+[^\n]* by generateds|^generated(?:!|\s+(?:by|from|with|using|on|at|automatically)\b|\s+(?:\w+\s+)?(?:file|code)\s*(?:[.!,;:(-]|$|(?:for|by|from|with|using)\b))[^\n]*(?:\n[^\n]*){{0,6}}(?:{PROHIBITION})"
    ))
});

static BY_A_PERSON: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r"generated by hand|generated by [^\n]{0,30}\binit\b|generated by default\b|generated [^\n]{0,60}\b(?:when|if) (?:(?:the|an?|it) )?(?:\w+ ){0,2}(?:is|are|missing|given|absent|empty)\b|(?:edit|modify|customi[sz]e|change|adjust|adapt)(?: (?:it|this|this file|the values))? (?:as (?:needed|required|necessary|desired|you)|to (?:your|taste|fit|suit))\b|\bthen (?:\w+ )?(?:customi[sz]ed|modified|adapted)\b|\bmanually maintained\b|\bthis hand[ -]written\b|\bhand[ -]edited\b|(?:edit|modify|change)(?: \w+)? freely\b|and then (?:\w+ )?edited\b|owned by you\b|\bcode generated by \S+ (?:lives?|is|goes|belongs)\b|maintained (?:manually|by hand)\b|feel free to (?:edit|modify|change|adapt|adjust|customi[sz]e|extend|tweak|delete|remove|update)\b|you (?:can|may) (?:\w+ )?(?:edit|modify|change) (?:it|this|the file)(?:\s*[.,;!)]|\s+(?:to|as|if|by|and|manually|freely|however|later)\b|$)|safe to (?:edit|modify|change)|please (?:edit|modify|adapt|change) (?:it |this file )?(?:to|as)\b|(?:then|now|later|since|subsequently|afterwards)\s+(?:\w+\s+){0,2}(?:edited|modified|maintained|changed)\s+(?:by hand|manually)|`(?:rspec --init|rails generate|rails g)\b",
    )
});

static FORBIDDEN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r"(?m)(?:do not|don't|don\x{2019}t|never) (?:edit|modify|change)(?:\s+(?:it|this file|the file))?(?:\s+(?:manually|directly|by hand))*(?:\s*(?:[.!,;:)*-]|$)|\s+unless\b)",
    )
});

static WHILE_RUNNING: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(
        r"(?m)generated(?:\s+\S*[^\s.!;:]){0,8}?\s+(?:(?:at (?:run-?\s?time|startup|start-up)|on (?:demand|the fly|request)|is (?:parsed|read)|and cached|is (?:loaded|imported|used|served))\b|is checked(?:\s*[.,;]|\s+(?:here|by|for|at|before|after|when|against|on)\b|$))",
    )
});

fn is_a_header(header: &str) -> bool {
    let has = |regex: &LazyLock<Option<Regex>>| {
        regex.as_ref().is_some_and(|regex| regex.is_match(header))
    };
    (has(&SENTENCES) || has(&BY_A_TOOL))
        && (has(&FORBIDDEN) || !has(&BY_A_PERSON) && !has(&WHILE_RUNNING))
}

#[cfg(test)]
mod tests;
