use super::{Comment, is_template, lex, make, markup, position, tags};
use crate::grammars::{self, Known};
use crate::lang::Lang;
use crate::rules::FileCtx;

const FARTHEST_TICK: usize = 1000;
const LONGEST_ENTITY: usize = 6;

const FILES_OF_LANGUAGES: &[(&str, &str)] = &[
    ("bash", "a.sh"),
    ("c++", "a.cpp"),
    ("csharp", "a.cs"),
    ("docker", "Dockerfile"),
    ("dockerfile", "Dockerfile"),
    ("elixir", "a.ex"),
    ("erlang", "a.erl"),
    ("golang", "a.go"),
    ("haskell", "a.hs"),
    ("javascript", "a.js"),
    ("julia", "a.jl"),
    ("kotlin", "a.kt"),
    ("make", "Makefile"),
    ("makefile", "Makefile"),
    ("markdown", "a.md"),
    ("powershell", "a.ps1"),
    ("python", "a.py"),
    ("ruby", "a.rb"),
    ("rust", "a.rs"),
    ("shell", "a.sh"),
    ("terraform", "a.tf"),
    ("typescript", "a.ts"),
];

struct Element<'a> {
    tag: &'a str,
    start: usize,
    end: usize,
}

struct Block {
    start: usize,
    end: usize,
    lang: Lang,
}

pub(crate) fn of_a_file(ctx: &FileCtx<'_>, with_examples: bool) -> Vec<Comment> {
    match ctx.lang {
        Lang::Html | Lang::Vue | Lang::Svelte | Lang::Astro => {
            let blocks = if has_an_extension(ctx.path, &["xml"]) {
                Vec::new()
            } else {
                blocks(ctx.text, ctx.lang)
            };
            let around = if has_an_extension(ctx.path, &["html", "htm"]) {
                beside_text(ctx.text)
            } else {
                markup(ctx.text)
            };
            page(ctx.text, around, blocks, with_examples)
        }
        Lang::Markdown => document(ctx.text, with_examples),
        Lang::Text => of_another_language(ctx, with_examples),
        _ => of_code(ctx).into_iter().cloned().collect(),
    }
}

pub(crate) fn of_code<'a>(ctx: &'a FileCtx<'_>) -> Vec<&'a Comment> {
    ctx.comments_beside_markup().map_or_else(
        || ctx.lexed().every_comment().collect(),
        |comments| comments.iter().collect(),
    )
}

pub(crate) fn beside_markup(ctx: &FileCtx<'_>) -> Option<Vec<Comment>> {
    let holds = |marks: [&str; 2]| marks.iter().any(|mark| ctx.text.contains(mark));
    let is_script = matches!(ctx.lang, Lang::JavaScript | Lang::TypeScript);
    if !is_script || !holds(["</", "/>"]) || !holds(["//", "/*"]) {
        return None;
    }
    let parsed = || {
        let (lexed, _) = ctx.parsed()?;
        let comments = lexed.comments.iter();
        let made = comments.map(|comment| make(ctx.text, comment.start, comment.end));
        Some(made.collect())
    };
    let sure = tags::sure_comments(ctx.path, ctx.text);
    #[cfg(test)]
    if let (Some(sure), Some(parsed)) = (&sure, parsed()) {
        assert_eq!(sure, &parsed, "{}: {}", ctx.path, ctx.text);
    }
    sure.or_else(parsed)
}

fn of_another_language(ctx: &FileCtx<'_>, with_examples: bool) -> Vec<Comment> {
    if let Some(grammar) = grammars::scanned(ctx.path) {
        return crate::quoting::scan(ctx.text, 0, grammar).comments;
    }
    match grammars::known(ctx.path, ctx.text) {
        Some(Known::Like(lang)) => {
            of_a_file(&FileCtx::new(ctx.path, ctx.text, lang), with_examples)
        }
        Some(Known::Markup) => {
            let blocks = if has_an_extension(ctx.path, &["svg", "xhtml"]) {
                blocks(ctx.text, Lang::Text)
            } else {
                Vec::new()
            };
            page(ctx.text, markup(ctx.text), blocks, false)
        }
        Some(Known::Plain(plain)) => crate::plain::every_comment(ctx.text, plain),
        Some(Known::Prose) | None => Vec::new(),
    }
}

fn has_an_extension(path: &str, known: &[&str]) -> bool {
    let (_, ext) = path.rsplit_once('.').unwrap_or_default();
    known.iter().any(|known| ext.eq_ignore_ascii_case(known))
}

fn beside_text(text: &str) -> Vec<Comment> {
    let bytes = text.as_bytes();
    let mut found = markup(text);
    if found.is_empty() {
        return found;
    }
    found.clear();
    let mut drawings = 0_usize;
    let mut from = 0;
    while let Some(at) = position(bytes, from, b"<") {
        let rest = text.get(at..).unwrap_or("");
        let after = |end: &str| rest.find(end).map(|found| at + found + end.len());
        if rest.starts_with("<![CDATA[") {
            from = after("]]>").unwrap_or(text.len());
            continue;
        }
        if let Some(inner) = rest.strip_prefix("<!--") {
            let close = inner.find("-->").map(|close| at + close + 7);
            from = close.unwrap_or(text.len());
            found.push(make(text, at, from));
            continue;
        }
        let name = rest.get(1..).unwrap_or("");
        let end = name.find(|c: char| !(c.is_ascii_alphanumeric() || "/-:_".contains(c)));
        let name = name.get(..end.unwrap_or(name.len())).unwrap_or("");
        let name = name.to_ascii_lowercase();
        match &*name {
            "svg" | "math" => drawings += 1,
            "/svg" | "/math" => drawings = drawings.saturating_sub(1),
            _ => {}
        }
        let is_tag = name.starts_with(|c: char| c.is_ascii_alphabetic());
        if !is_tag {
            from = at + 1;
            continue;
        }
        let Some(body) = end_of_start_tag(bytes, at) else {
            found.extend(markup_from(text, at));
            break;
        };
        from = body;
        let close = || find_tag(bytes, body, b"</", &name);
        if matches!(&*name, "title" | "textarea") && drawings == 0 {
            let Some(close) = close() else {
                found.extend(markup_from(text, body));
                break;
            };
            from = close;
        } else if matches!(&*name, "script" | "style") {
            let close = close().unwrap_or(text.len());
            while let Some(open) = position(bytes, from, b"<!--").filter(|open| *open < close) {
                let end = position(bytes, open + 4, b"-->");
                from = end.map_or(text.len(), |end| end + 3);
                found.push(make(text, open, from));
            }
            from = from.max(close);
        }
    }
    found
}

fn markup_from(text: &str, from: usize) -> Vec<Comment> {
    let rest = text.get(from..).unwrap_or("");
    let found = markup(rest).into_iter();
    found
        .map(|comment| Comment {
            start: comment.start + from,
            end: comment.end + from,
            ..comment
        })
        .collect()
}

fn end_of_start_tag(bytes: &[u8], open: usize) -> Option<usize> {
    let mut quote = None;
    let mut is_value = false;
    for (index, &byte) in bytes.iter().enumerate().skip(open) {
        match (quote, byte) {
            (Some(mark), _) => {
                if mark == byte {
                    quote = None;
                }
            }
            (None, b'>') => return Some(index + 1),
            (None, b'"' | b'\'') if is_value => {
                quote = Some(byte);
                is_value = false;
            }
            (None, b'=') => is_value = true,
            (None, _) => is_value &= byte.is_ascii_whitespace(),
        }
    }
    None
}

fn page(text: &str, around: Vec<Comment>, blocks: Vec<Block>, with_examples: bool) -> Vec<Comment> {
    let mut found = Vec::new();
    let mut around = around.into_iter().peekable();
    let (mut commented, mut scripted) = (0, 0);
    for block in blocks {
        while let Some(comment) = around.next_if(|comment| comment.start < block.start) {
            if comment.start >= scripted {
                commented = comment.end;
                found.push(comment);
            }
        }
        let is_hidden = around.peek().is_some_and(|comment| {
            let before = text.get(block.start..comment.start);
            comment.start < block.end && before.is_some_and(|before| before.trim().is_empty())
        });
        if block.start < commented.max(scripted) || is_hidden {
            continue;
        }
        let inner = text.get(block.start..block.end).unwrap_or("");
        found.extend(lex(inner, block.lang).shifted(block.start).comments);
        scripted = block.end;
    }
    found.extend(around.filter(|comment| comment.start >= scripted));
    if with_examples {
        found.extend(examples_of_a_page(text));
    }
    found.sort_by_key(|comment| comment.start);
    found
}

fn blocks(text: &str, lang: Lang) -> Vec<Block> {
    let closes_itself = lang != Lang::Html;
    let scripts = elements(text, "script", closes_itself)
        .into_iter()
        .filter(|element| is_code(element.tag))
        .map(|element| (element, Lang::JavaScript));
    let styles = elements(text, "style", closes_itself)
        .into_iter()
        .map(|element| (element, Lang::Css));
    let mut found: Vec<Block> = scripts
        .chain(styles)
        .map(|(Element { start, end, .. }, lang)| Block { start, end, lang })
        .collect();
    let shown = text.strip_prefix('\u{feff}').unwrap_or(text);
    let front_matter = shown.strip_prefix("---").filter(|_| lang == Lang::Astro);
    if let Some(end) = front_matter.and_then(|rest| rest.find("\n---")) {
        let start = text.len() - shown.len() + 3;
        found.push(Block {
            start,
            end: start + end,
            lang: Lang::TypeScript,
        });
    }
    found.sort_by_key(|block| block.start);
    found
}

fn is_code(tag: &str) -> bool {
    let lower = tag.to_ascii_lowercase();
    let value = |name: &str| {
        let mut parts = lower.split_ascii_whitespace();
        let after = parts.find_map(|part| part.strip_prefix(name))?;
        after
            .trim_start_matches(['"', '\''])
            .split(['"', '\'', '>'])
            .next()
    };
    let kind = value("type=");
    let language = value("language=").filter(|_| kind.is_none());
    if language.is_some_and(|language| language.starts_with("vb")) {
        return false;
    }
    let kind = kind.unwrap_or("");
    let is_data = ["json", "importmap", "speculationrules"]
        .iter()
        .any(|data| kind.contains(data));
    !is_data && !is_template(&format!("type={kind}"))
}

fn elements<'a>(text: &'a str, name: &str, closes_itself: bool) -> Vec<Element<'a>> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(open) = find_tag(bytes, from, b"<", name) {
        let Some(start) = tag_end(bytes, open) else {
            break;
        };
        let tag = text.get(open..start).unwrap_or("");
        if closes_itself && tag.ends_with("/>") {
            from = start;
            continue;
        }
        let end = find_tag(bytes, start, b"</", name).unwrap_or(text.len());
        found.push(Element { tag, start, end });
        from = end;
    }
    found
}

fn find_tag(bytes: &[u8], from: usize, open: &[u8], name: &str) -> Option<usize> {
    let mut at = from;
    loop {
        at = position(bytes, at, open)?;
        let start = at + open.len();
        let end = start + name.len();
        let is_named = bytes
            .get(start..end)
            .is_some_and(|found| found.eq_ignore_ascii_case(name.as_bytes()));
        let is_whole = bytes
            .get(end)
            .is_none_or(|byte| byte.is_ascii_whitespace() || matches!(byte, b'>' | b'/'));
        if is_named && is_whole {
            return Some(at);
        }
        at = start;
    }
}

fn tag_end(bytes: &[u8], open: usize) -> Option<usize> {
    let mut quote = None;
    for (index, &byte) in bytes.iter().enumerate().skip(open) {
        match (quote, byte) {
            (None, b'>') => return Some(index + 1),
            (None, b'"' | b'\'') => quote = Some(byte),
            (Some(mark), byte) if mark == byte => quote = None,
            _ => {}
        }
    }
    None
}

fn document(text: &str, with_examples: bool) -> Vec<Comment> {
    if !with_examples && position(text.as_bytes(), 0, b"<!--").is_none() {
        return Vec::new();
    }
    let fences = crate::prose::fences(text);
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(open) = text.get(from..).and_then(|rest| rest.find("<!--")) {
        let start = from + open;
        let next = fences.partition_point(|fence| fence.whole.1 <= start);
        if let Some(fence) = fences.get(next).filter(|fence| fence.whole.0 <= start) {
            from = fence.whole.1;
            continue;
        }
        if is_between_ticks(text, start) {
            from = start + 4;
            continue;
        }
        let end = text
            .get(start + 4..)
            .and_then(|rest| rest.find("-->"))
            .map_or(text.len(), |close| start + 4 + close + 3);
        let body = text.get(start..end).unwrap_or("").to_owned();
        found.push(Comment { start, end, body });
        from = end;
    }
    if with_examples {
        for fence in fences {
            let (start, end) = fence.body;
            let source = text.get(start..end).unwrap_or("");
            found.extend(example(fence.language, source, source, start));
        }
        found.sort_by_key(|comment| comment.start);
    }
    found
}

fn is_between_ticks(text: &str, at: usize) -> bool {
    let (before, after) = text.as_bytes().split_at(at);
    let is_on_this_line = |byte: &&u8| **byte != b'\n';
    let before_it = before.iter().rev().take(FARTHEST_TICK);
    let start = at - before_it.take_while(is_on_this_line).count();
    let after_it = after.iter().take(FARTHEST_TICK);
    let end = at + after_it.take_while(is_on_this_line).count();
    let line = text.as_bytes().get(start..end).unwrap_or(&[]);
    let length_of = |from: usize| {
        let run = line.iter().skip(from);
        run.take_while(|byte| **byte == b'`').count()
    };
    let mut from = 0;
    while let Some(open) = position(line, from, b"`").filter(|open| start + open < at) {
        let length = length_of(open);
        from = open + length;
        let mut next = from;
        while let Some(close) = position(line, next, b"`") {
            next = close + length_of(close);
            if next - close == length {
                if start + close > at {
                    return true;
                }
                from = next;
                break;
            }
        }
    }
    false
}

fn examples_of_a_page(text: &str) -> Vec<Comment> {
    let mut shown = elements(text, "pre", false);
    shown.extend(elements(text, "code", false));
    shown.sort_by_key(|element| element.start);
    let mut found = Vec::new();
    let mut read = 0;
    for Element { tag, start, end } in shown {
        let Some(language) = language_of(tag).filter(|_| start >= read) else {
            continue;
        };
        let source = text.get(start..end).unwrap_or("");
        found.extend(example(language, &as_shown(source), source, start));
        read = end;
    }
    found
}

fn language_of(tag: &str) -> Option<&str> {
    let after = ["language-", "lang-"]
        .iter()
        .find_map(|mark| tag.split_once(mark).map(|(_, after)| after))?;
    after.split(['"', '\'', ' ', '>', '\t', '\n']).next()
}

fn as_shown(source: &str) -> String {
    let mut shown = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find(['<', '&']) {
        let (plain, special) = rest.split_at(at);
        shown.push_str(plain);
        let (shape, length) = if special.starts_with('<') {
            ("", special.find('>').map_or(special.len(), |end| end + 1))
        } else {
            entity(special).unwrap_or(("&", 1))
        };
        let (hidden, after) = special.split_at(length);
        shown.push_str(shape);
        let blanks = hidden.bytes().skip(shape.len());
        shown.extend(blanks.map(|byte| if byte == b'\n' { '\n' } else { ' ' }));
        rest = after;
    }
    shown.push_str(rest);
    shown
}

fn entity(text: &str) -> Option<(&'static str, usize)> {
    let end = text
        .bytes()
        .take(LONGEST_ENTITY)
        .position(|byte| byte == b';')?;
    let shape = match text.get(1..end)? {
        "lt" => "<",
        "gt" => ">",
        "amp" => "&",
        "quot" | "#34" | "#x22" => "\"",
        "apos" | "#39" | "#x27" => "'",
        "#96" | "#x60" => "`",
        "#123" | "#x7b" => "{",
        "#125" | "#x7d" => "}",
        "nbsp" => " ",
        _ => return None,
    };
    Some((shape, end + 1))
}

fn example(language: &str, shown: &str, source: &str, at: usize) -> Vec<Comment> {
    let name = language.trim_start_matches(['{', '.']);
    let end = name
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '#' | '_' | '-')))
        .unwrap_or(name.len());
    let name = name.get(..end).unwrap_or("").to_ascii_lowercase();
    if name.is_empty() {
        return Vec::new();
    }
    let known = FILES_OF_LANGUAGES
        .iter()
        .find(|(language, _)| *language == name);
    let path = known.map_or_else(|| format!("a.{name}"), |(_, file)| (*file).to_owned());
    let ctx = FileCtx::new(&path, shown, Lang::detect(&path));
    let mut found = of_a_file(&ctx, false);
    for comment in &mut found {
        source
            .get(comment.start..comment.end)
            .unwrap_or("")
            .trim_end()
            .clone_into(&mut comment.body);
        comment.start += at;
        comment.end += at;
    }
    found
}
