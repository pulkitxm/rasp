use std::sync::LazyLock;

use regex::Regex;

use crate::comments;
use crate::lang::Lang;

#[derive(Debug)]
pub(crate) struct KeptSpaces {
    spans: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Chomp {
    Strip,
    Clip,
    Keep,
}

impl KeptSpaces {
    pub(crate) fn new(text: &str, lang: Lang) -> Self {
        let mut spans = match lang {
            Lang::Yaml => block_scalars(text).0,
            Lang::Html => {
                let mut spans = elements(text);
                spans.extend(comments::lex(text, Lang::Vue).strings);
                spans
            }
            Lang::Vue | Lang::Svelte | Lang::Astro => {
                let mut spans = elements(text);
                spans.extend(comments::lex(text, lang).strings);
                spans
            }
            _ => grammar(lang).map_or_else(
                || comments::lex(text, lang).strings,
                |grammar| scan(text, grammar),
            ),
        };
        spans.sort_unstable();
        spans.dedup_by(|next, last| {
            let joined = next.0 <= last.1;
            if joined {
                last.1 = last.1.max(next.1);
            }
            joined
        });
        Self { spans }
    }

    pub(crate) fn hold(&self, at: usize) -> bool {
        let after = self.spans.partition_point(|&(start, _)| start <= at);
        after
            .checked_sub(1)
            .and_then(|index| self.spans.get(index))
            .is_some_and(|&(_, end)| at < end)
    }
}

struct Quote {
    open: &'static str,
    close: &'static str,
    escape: Option<u8>,
}

struct Grammar {
    comments: &'static [(&'static str, &'static str)],
    quotes: &'static [Quote],
    escape: Option<u8>,
    heredoc: Option<&'static str>,
}

const fn quote(open: &'static str, close: &'static str, escape: Option<u8>) -> Quote {
    Quote {
        open,
        close,
        escape,
    }
}

const BACKSLASH: Option<u8> = Some(b'\\');

const HASH: &[(&str, &str)] = &[("#", "\n")];

const SHELL: Grammar = Grammar {
    comments: HASH,
    quotes: &[quote("'", "'", None), quote("\"", "\"", BACKSLASH)],
    escape: BACKSLASH,
    heredoc: Some("<<"),
};

const RUBY: Grammar = Grammar {
    comments: HASH,
    quotes: &[
        quote("'", "'", BACKSLASH),
        quote("\"", "\"", BACKSLASH),
        quote("`", "`", BACKSLASH),
    ],
    escape: BACKSLASH,
    heredoc: Some("<<"),
};

const PHP: Grammar = Grammar {
    comments: &[("?>", "<?"), ("//", "\n"), ("/*", "*/"), ("#", "\n")],
    quotes: &[quote("'", "'", BACKSLASH), quote("\"", "\"", BACKSLASH)],
    escape: BACKSLASH,
    heredoc: Some("<<<"),
};

const POWERSHELL: Grammar = Grammar {
    comments: &[("<#", "#>"), ("#", "\n")],
    quotes: &[
        quote("@\"", "\n\"@", None),
        quote("@'", "\n'@", None),
        quote("\"", "\"", Some(b'`')),
        quote("'", "'", None),
    ],
    escape: Some(b'`'),
    heredoc: None,
};

const TERRAFORM: Grammar = Grammar {
    comments: &[("#", "\n"), ("//", "\n"), ("/*", "*/")],
    quotes: &[quote("\"", "\"", BACKSLASH)],
    escape: None,
    heredoc: Some("<<"),
};

const NIX: Grammar = Grammar {
    comments: &[("#", "\n"), ("/*", "*/")],
    quotes: &[quote("''", "''", None), quote("\"", "\"", BACKSLASH)],
    escape: None,
    heredoc: None,
};

const SQL: Grammar = Grammar {
    comments: &[("--", "\n"), ("/*", "*/")],
    quotes: &[quote("'", "'", None), quote("\"", "\"", None)],
    escape: None,
    heredoc: None,
};

const TOML: Grammar = Grammar {
    comments: HASH,
    quotes: &[
        quote("\"\"\"", "\"\"\"", BACKSLASH),
        quote("'''", "'''", None),
        quote("\"", "\"", BACKSLASH),
        quote("'", "'", None),
    ],
    escape: None,
    heredoc: None,
};

const TEXT: Grammar = Grammar {
    comments: &[],
    quotes: &[
        quote("\"\"\"", "\"\"\"", BACKSLASH),
        quote("'''", "'''", None),
    ],
    escape: None,
    heredoc: None,
};

const fn grammar(lang: Lang) -> Option<&'static Grammar> {
    match lang {
        Lang::Shell | Lang::Dockerfile | Lang::Makefile => Some(&SHELL),
        Lang::Ruby => Some(&RUBY),
        Lang::Php => Some(&PHP),
        Lang::PowerShell => Some(&POWERSHELL),
        Lang::Terraform => Some(&TERRAFORM),
        Lang::Nix => Some(&NIX),
        Lang::Sql => Some(&SQL),
        Lang::Toml => Some(&TOML),
        Lang::Text => Some(&TEXT),
        _ => None,
    }
}

static HEREDOC: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"^<{2,3}[-~]?[ \t]*\\?["'`]?([A-Za-z_][A-Za-z0-9_.-]*)"#).ok());

fn scan(text: &str, grammar: &Grammar) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut heredocs: Vec<&str> = Vec::new();
    let in_template = grammar.comments.iter().any(|&(open, _)| open == "?>");
    let mut i = if in_template {
        text.find("<?").unwrap_or(text.len())
    } else {
        0
    };
    while let Some(&byte) = bytes.get(i) {
        let rest = bytes.get(i..).unwrap_or(&[]);
        if grammar.escape == Some(byte) {
            i += 2;
            continue;
        }
        if byte == b'\n' && !heredocs.is_empty() {
            let end = heredocs_end(text, i + 1, &heredocs);
            spans.push((i + 1, end));
            heredocs.clear();
            i = end.max(i + 1);
            continue;
        }
        if let Some(&(open, close)) = grammar
            .comments
            .iter()
            .find(|(open, _)| rest.starts_with(open.as_bytes()))
            && (open != "#" || i == 0 || bytes.get(i - 1).is_some_and(u8::is_ascii_whitespace))
        {
            let body = i + open.len();
            i = find(bytes, body, close.as_bytes())
                .map_or(bytes.len(), |at| at + close.trim_end_matches('\n').len());
            continue;
        }
        if let Some(quote) = grammar
            .quotes
            .iter()
            .find(|quote| rest.starts_with(quote.open.as_bytes()))
        {
            let end = string_end(bytes, i + quote.open.len(), quote);
            spans.push((i, end));
            i = end;
            continue;
        }
        if let Some(open) = grammar.heredoc
            && rest.starts_with(open.as_bytes())
        {
            let tag = HEREDOC
                .as_ref()
                .and_then(|regex| regex.captures(text.get(i..)?))
                .and_then(|found| found.get(1));
            if let Some(tag) = tag {
                heredocs.push(tag.as_str());
                i += tag.end();
                if matches!(bytes.get(i), Some(b'"' | b'\'' | b'`')) {
                    i += 1;
                }
            } else {
                i += open.len();
            }
            continue;
        }
        i += 1;
    }
    spans
}

fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    memchr::memmem::find(bytes.get(from..)?, needle).map(|at| from + at)
}

fn string_end(bytes: &[u8], from: usize, quote: &Quote) -> usize {
    let close = quote.close.as_bytes();
    let mut i = from;
    while let Some(&byte) = bytes.get(i) {
        if quote.escape == Some(byte) {
            i += 2;
            continue;
        }
        if bytes.get(i..).is_some_and(|rest| rest.starts_with(close)) {
            return i + close.len();
        }
        i += 1;
    }
    bytes.len()
}

fn heredocs_end(text: &str, from: usize, tags: &[&str]) -> usize {
    let mut at = from;
    let mut end = from;
    let mut waiting = tags.iter();
    let mut tag = waiting.next();
    for line in text.get(from..).unwrap_or("").split_inclusive('\n') {
        let Some(name) = tag else { break };
        at += line.len();
        let closes = line
            .trim()
            .strip_prefix(name)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'));
        if closes {
            end = at - line.len();
            tag = waiting.next();
        }
    }
    end
}

static ELEMENT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?is)<pre\b.*?</pre|<textarea\b.*?</textarea|<!\[CDATA\[.*?\]\]>").ok()
});

fn elements(text: &str) -> Vec<(usize, usize)> {
    ELEMENT.as_ref().map_or_else(Vec::new, |regex| {
        regex
            .find_iter(text)
            .map(|found| (found.start(), found.end()))
            .collect()
    })
}

static BLOCK_SCALAR: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?:^|[:?\-\s])\s*(?:[&!]\S*\s+)*[|>]([+\-1-9]{0,2})(?:\s+#.*|\s*)$").ok()
});

struct Block {
    parent: Option<usize>,
    body: Option<usize>,
    chomp: Chomp,
    start: usize,
}

pub(crate) fn last_block_scalar(text: &str) -> Option<Chomp> {
    block_scalars(text).1
}

fn block_scalars(text: &str) -> (Vec<(usize, usize)>, Option<Chomp>) {
    let mut spans = Vec::new();
    let Some(header) = BLOCK_SCALAR.as_ref() else {
        return (spans, None);
    };
    let mut offset = 0;
    let mut open: Option<Block> = None;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        let indent = content.len() - content.trim_start_matches(' ').len();
        let next = offset + line.len();
        if let Some(block) = &mut open {
            if indent == content.len() {
                if block.body.is_some_and(|body| indent <= body) {
                    spans.push((block.start, offset));
                    block.start = next;
                }
                offset = next;
                continue;
            }
            let inside = block.parent.map_or_else(
                || !content.starts_with("---") && !content.starts_with("..."),
                |parent| indent > parent,
            );
            if inside {
                _ = block.body.get_or_insert(indent);
                offset = next;
                continue;
            }
            spans.push((block.start, offset));
            open = None;
        }
        if !content.trim_start().starts_with('#')
            && let Some(found) = header.captures(content)
        {
            let indicator = found.get(1).map_or("", |found| found.as_str());
            open = Some(Block {
                parent: parent_indent(content, indent),
                body: indicator
                    .contains(|c: char| c.is_ascii_digit())
                    .then_some(0),
                chomp: if indicator.contains('+') {
                    Chomp::Keep
                } else if indicator.contains('-') {
                    Chomp::Strip
                } else {
                    Chomp::Clip
                },
                start: next,
            });
        }
        offset = next;
    }
    let chomp = open.map(|block| {
        spans.push((block.start, text.len() + 1));
        block.chomp
    });
    (spans, chomp)
}

fn parent_indent(content: &str, indent: usize) -> Option<usize> {
    if content.starts_with("---") {
        return None;
    }
    let mut at = indent;
    while let Some(rest) = content.get(at..).and_then(|rest| rest.strip_prefix("- ")) {
        let inner = rest.trim_start_matches(' ');
        if inner.starts_with(['|', '>', '&', '!']) {
            break;
        }
        at = content.len() - inner.len();
    }
    Some(at)
}
