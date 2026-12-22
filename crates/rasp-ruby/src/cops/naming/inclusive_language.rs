use std::borrow::Cow;

use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::file::SourceFile;
use crate::ruby_regex::Regexp;
use crate::source::RubyStr;
use crate::strings::{Mode, pieces};
use crate::tokens::Token;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |cx| Box::new(InclusiveLanguage(Terms::new(cx))),
    ..CopDef::new("Naming/InclusiveLanguage")
};

struct InclusiveLanguage(Result<Option<Terms>, String>);

struct Term {
    pattern: Regexp,
    source: String,
    suggestion: String,
    replacement: Option<String>,
}

struct Terms {
    all: Regexp,
    allowed: Option<Regexp>,
    terms: Vec<Term>,
}

fn pattern_source(value: &Value) -> String {
    value
        .as_regexp()
        .map_or_else(|| value.to_string(), |regexp| regexp.source.clone())
}

fn sole_suggestion(value: &Value) -> Option<String> {
    match value {
        Value::Str(text) => Some(text.clone()),
        Value::Array(items) => match items.as_slice() {
            [only] => sole_suggestion(only),
            _ => None,
        },
        _ => None,
    }
}

fn suggestion_text(suggestions: Option<&Value>) -> String {
    let words = suggestions
        .filter(|value| {
            !value
                .as_str()
                .is_some_and(|text| text.strip_ws().is_empty())
        })
        .map(Value::strings)
        .unwrap_or_default();
    let quoted: Vec<_> = words.iter().map(|word| format!("'{word}'")).collect();
    match quoted.as_slice() {
        [] => " with another term".to_owned(),
        [one] => format!(" with {one}"),
        [first, second] => format!(" with {first} or {second}"),
        [others @ .., last] => format!(" with {}, or {last}", others.join(", ")),
    }
}

fn allowed_sources(value: &Value) -> Vec<String> {
    let items = match value {
        Value::Array(items) => items.as_slice(),
        Value::Nil => &[],
        other => std::slice::from_ref(other),
    };
    items
        .iter()
        .map(|item| {
            if item.as_str().is_some_and(|text| text.strip_ws().is_empty()) {
                String::new()
            } else {
                pattern_source(item)
            }
        })
        .collect()
}

impl Terms {
    fn new(cx: &Cx<'_>) -> Result<Option<Self>, String> {
        let mut allowed = Vec::new();
        let mut sources = Vec::new();
        let mut terms: Vec<Term> = Vec::new();
        for (name, definition) in cx.config.map("FlaggedTerms").into_iter().flatten() {
            if *definition == Value::Nil {
                continue;
            }
            let get = |key: &str| definition.get(key).filter(|value| value.truthy());
            allowed.extend(get("AllowedRegex").map(allowed_sources).unwrap_or_default());
            let source = if let Some(pattern) = get("Regex") {
                pattern_source(pattern)
            } else if get("WholeWord").is_some() {
                format!(r"(?:\b|(?<=[\W_])){name}(?:\b|(?=[\W_]))")
            } else {
                name.clone()
            };
            let term = Term {
                pattern: Regexp::compile(&source, "i")?,
                source: source.clone(),
                suggestion: suggestion_text(get("Suggestions")),
                replacement: get("Suggestions").and_then(sole_suggestion),
            };
            match terms.iter_mut().find(|known| known.source == source) {
                Some(known) => *known = term,
                None => terms.push(term),
            }
            sources.push(source);
        }
        if sources.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            all: Regexp::compile(&sources.join("|"), "i")?,
            allowed: if allowed.is_empty() {
                None
            } else {
                Some(Regexp::compile(&allowed.join("|"), "i")?)
            },
            terms,
        }))
    }

    fn words(&self, text: &str) -> Vec<String> {
        let masked = match &self.allowed {
            Some(allowed) => allowed.replace_all(text, |found| {
                "*".repeat(found.get(0).map_or(0, |whole| whole.as_str().char_len()))
            }),
            None => text.to_owned(),
        };
        self.all
            .find_iter(&masked)
            .map(|word| word.as_str().to_owned())
            .collect()
    }

    fn term_of(&self, word: &str) -> Option<&Term> {
        self.terms.iter().find(|term| term.pattern.is_match(word))
    }

    fn check_path(&self, cx: &Cx<'_>) {
        let words = self.words(cx.path());
        let suggestion = match words.as_slice() {
            [] => return,
            [only] => match self.term_of(only) {
                Some(term) => term.suggestion.as_str(),
                None => return cx.abort(),
            },
            _ => " with other terms",
        };
        let term = words.join("', '");
        cx.offense(
            cx.range(0, 0),
            format!("Consider replacing '{term}' in file path{suggestion}."),
        );
    }

    fn check_token(&self, cx: &Cx<'_>, token: &Token, text: &str) {
        let range = token.range(cx.src);
        for word in self.words(text) {
            let (Some(at), Some(term)) = (range.source().find(&word), self.term_of(&word)) else {
                return cx.abort();
            };
            let begin = range.begin_pos() + range.source()[..at].char_len();
            let found = cx.range(begin, begin + word.char_len());
            let message = format!("Consider replacing '{word}'{}.", term.suggestion);
            cx.add(found, message, |fix| {
                if let Some(replacement) = &term.replacement {
                    fix.replace(found, replacement);
                }
            });
        }
    }
}

fn setting(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "tIDENTIFIER" => "CheckIdentifiers",
        "tCONSTANT" => "CheckConstants",
        "tIVAR" | "tCVAR" | "tGVAR" => "CheckVariables",
        "tSYMBOL" => "CheckSymbols",
        "tSTRING" | "tSTRING_CONTENT" => "CheckStrings",
        "tCOMMENT" => "CheckComments",
        _ => return None,
    })
}

fn string_value(text: &str, mode: Mode) -> Cow<'_, str> {
    if !text.contains('\\') {
        return Cow::Borrowed(text);
    }
    let value: Vec<u8> = pieces(text.as_bytes(), 0, text.len(), mode)
        .into_iter()
        .flat_map(|piece| piece.value)
        .collect();
    Cow::Owned(String::from_utf8_lossy(&value).into_owned())
}

fn token_texts<'a>(file: &SourceFile<'a>, ruby: u16) -> Vec<(Token, Cow<'a, str>)> {
    let mut modes = Vec::new();
    let mut out = Vec::new();
    for token in file.lexed_tokens() {
        let source = token.range(file.src).source();
        match token.kind {
            "tSTRING_END" | "tREGEXP_END" | "tLABEL_END" => {
                modes.pop();
            }
            kind if kind.ends_with("_BEG") || kind == "tSYMBEG" => {
                modes.push(Mode::from_opening(source, ruby));
            }
            _ => {}
        }
        let text = match token.kind {
            "tSYMBOL" => Cow::Borrowed(source.get(1..).unwrap_or_default()),
            "tSTRING" => {
                let inner = source.get(1..source.len().saturating_sub(1));
                let opening = source.get(..1).unwrap_or_default();
                string_value(inner.unwrap_or_default(), Mode::from_opening(opening, ruby))
            }
            "tSTRING_CONTENT" => modes
                .last()
                .map_or(Cow::Borrowed(source), |mode| string_value(source, *mode)),
            _ => Cow::Borrowed(source),
        };
        out.push((*token, text));
    }
    out
}

impl<'a> Cop<'a> for InclusiveLanguage {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let terms = match &self.0 {
            Ok(Some(terms)) => terms,
            Ok(None) => return,
            Err(_) => return cx.abort(),
        };
        if cx.config.truthy("CheckFilepaths") {
            terms.check_path(cx);
        }
        for (token, text) in token_texts(cx, cx.ruby) {
            if setting(token.kind).is_some_and(|key| cx.config.truthy(key)) {
                terms.check_token(cx, &token, &text);
            }
        }
    }
}
