use crate::config::Value;
use crate::cop::{Cop, Cx};
use crate::source::Range;
use crate::tokens::Token;

crate::regexes! {
    SIGIL = r"^[[:blank:]]*(?:#[[:blank:]]*)?#[[:blank:]]+typed:(?:[[:blank:]]+([\S]+))?";
    DOUBLE_COMMENT = r"\A[[:blank:]]*#[[:blank:]]*#";
    ONLY_SIGIL = r"\A[[:blank:]]*#[[:blank:]]*#[[:blank:]]+typed:[[:blank:]]*\S*\s*\z";
    ENCODING = r"coding\s*[:=]\s*([\w.-]+)";
    UTF_8 = r"\Autf-8\z", "i";
}

const LEVELS: [&str; 5] = ["ignore", "false", "true", "strict", "strong"];

fn level(name: &str) -> Option<usize> {
    LEVELS.iter().position(|level| *level == name)
}

pub(super) fn is_sigil(comment: &str) -> bool {
    SIGIL.is_match(comment)
}

pub(super) fn leading_comments<'a>(cx: &Cx<'a>) -> impl Iterator<Item = Range<'a>> {
    let tokens: &'a [Token] = cx.file.lexed_tokens();
    let comments = tokens.iter().take_while(|token| token.is_comment());
    comments.map(|token| token.range(cx.src))
}

pub(super) struct SigilRule {
    is_required: bool,
    suggested: Option<String>,
    minimum: Option<usize>,
    exact: Option<usize>,
}

impl SigilRule {
    pub(super) fn new(cx: &Cx<'_>, is_required: bool) -> Self {
        let value = |key: &str| cx.config.get(key).filter(|value| **value != Value::Nil);
        let text = |key: &str| value(key).map(ToString::to_string);
        let configured = |key: &str| text(key).and_then(|name| level(&name));
        Self {
            is_required,
            suggested: text("SuggestedStrictness"),
            minimum: configured("MinimumStrictness"),
            exact: configured("ExactStrictness"),
        }
    }

    pub(super) fn with_minimum(cx: &Cx<'_>, minimum: &str) -> Self {
        Self {
            minimum: level(minimum),
            ..Self::new(cx, true)
        }
    }

    fn suggested_level(&self) -> &'static str {
        if let Some(exact) = self.exact {
            return LEVELS[exact];
        }
        if self.suggested.is_none() && self.minimum == Some(0) {
            return LEVELS[0];
        }
        let suggested = self.suggested.as_deref().and_then(level).unwrap_or(1);
        LEVELS[suggested.max(self.minimum.unwrap_or(0))]
    }

    fn require_sigil<'a>(&self, cx: &Cx<'a>, first: Range<'a>) {
        let strictness = self.suggested_level();
        let message = format!(
            "No Sorbet sigil found in file. Try a `typed: {strictness}` to start (you can also \
             use `rubocop -a` to automatically add this)."
        );
        cx.add(first, message, |fix| {
            if is_encoding_moved(cx) {
                return;
            }
            if first.source().starts_with("#!") {
                fix.insert_after(first, format!("\n# typed: {strictness}"));
            } else {
                fix.insert_before(first, format!("# typed: {strictness}\n"));
            }
        });
    }

    fn check_level<'a>(&self, cx: &Cx<'a>, sigil: Range<'a>, current: usize) {
        let message = match (self.exact, self.minimum) {
            (Some(exact), _) if current != exact => format!(
                "Sorbet sigil should be `{}` got `{}`.",
                LEVELS[exact], LEVELS[current]
            ),
            (None, Some(minimum)) if current < minimum => format!(
                "Sorbet sigil should be at least `{}` got `{}`.",
                LEVELS[minimum], LEVELS[current]
            ),
            _ => return,
        };
        cx.add(sigil, message, |_| ());
    }
}

fn is_encoding_moved(cx: &Cx<'_>) -> bool {
    let first = if cx.line(1).starts_with("#!") { 2 } else { 1 };
    let encoding = ENCODING.captures(cx.line(first));
    let name = encoding.and_then(|encoding| encoding.get(1));
    name.is_some_and(|name| !UTF_8.is_match(name.as_str()))
}

fn check_double_comment<'a>(cx: &Cx<'a>, sigil: Range<'a>, strictness: &str) {
    let text = sigil.source();
    if !DOUBLE_COMMENT.is_match(text) {
        return;
    }
    let message = format!("Invalid Sorbet sigil `{text}`.");
    cx.add(sigil, message, |fix| {
        if ONLY_SIGIL.is_match(text) {
            fix.replace(sigil, format!("# typed: {strictness}"));
        }
    });
}

impl<'a> Cop<'a> for SigilRule {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let sigil = leading_comments(cx).find(|comment| is_sigil(comment.source()));
        let Some(sigil) = sigil else {
            let first = cx.file.lexed_tokens().first();
            if let Some(first) = first.filter(|_| self.is_required) {
                self.require_sigil(cx, first.range(cx.src));
            }
            return;
        };
        let strictness = SIGIL
            .captures(sigil.source())
            .and_then(|sigil| sigil.get(1))
            .map_or("", |strictness| strictness.as_str());
        check_double_comment(cx, sigil, strictness);
        if strictness.is_empty() {
            cx.add(sigil, "Sorbet sigil should not be empty.", |_| ());
        } else if let Some(current) = level(strictness) {
            self.check_level(cx, sigil, current);
        } else {
            let message = format!("Invalid Sorbet sigil `{strictness}`.");
            cx.add(sigil, message, |_| ());
        }
    }
}
