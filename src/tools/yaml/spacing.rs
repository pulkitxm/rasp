use super::check::Found;
use super::config::{Brackets, Forbid, Rules};
use super::tokens::{Kind, Token};
use crate::style::plural;

pub(super) struct Spacing<'a> {
    pub(super) source: &'a str,
    pub(super) tokens: &'a [Token],
    pub(super) rules: &'a Rules,
}

enum Gap {
    SameLine { spaces: usize, next: Token },
    NextLine,
}

impl Spacing<'_> {
    pub(super) fn check(&self, found: &mut Found<'_>) {
        for (at, token) in self.tokens.iter().enumerate() {
            match token.kind {
                Kind::Colon => self.colon(at, *token, found),
                Kind::Question => self.question(at, *token, found),
                Kind::Comma => self.comma(at, *token, found),
                Kind::Dash => self.dash(at, *token, found),
                Kind::OpenBrace => {
                    let rule = ("yaml/braces", &self.rules.braces.options);
                    self.open(at, *token, rule, found);
                }
                Kind::OpenBracket => {
                    let rule = ("yaml/brackets", &self.rules.brackets.options);
                    self.open(at, *token, rule, found);
                }
                Kind::CloseBrace => {
                    let rule = ("yaml/braces", &self.rules.braces.options);
                    self.close(at, *token, rule, found);
                }
                Kind::CloseBracket => {
                    let rule = ("yaml/brackets", &self.rules.brackets.options);
                    self.close(at, *token, rule, found);
                }
                _ => {}
            }
        }
    }

    fn between(&self, from: Token, to: Token) -> Gap {
        let gap = self.source.get(from.end..to.start).unwrap_or_default();
        if gap.contains(['\n', '\r']) {
            Gap::NextLine
        } else {
            Gap::SameLine {
                spaces: gap.len(),
                next: to,
            }
        }
    }

    fn after(&self, at: usize, token: Token) -> Option<(usize, Token)> {
        let next = *self.tokens.get(at + 1)?;
        match self.between(token, next) {
            Gap::SameLine { spaces, next } if next.kind != Kind::Comment => Some((spaces, next)),
            _ => None,
        }
    }

    fn before(&self, at: usize, token: Token) -> Option<(usize, Token)> {
        let last = *self.tokens.get(at.checked_sub(1)?)?;
        match self.between(last, token) {
            Gap::SameLine { spaces, .. } => Some((spaces, last)),
            Gap::NextLine => None,
        }
    }

    fn colon(&self, at: usize, token: Token, found: &mut Found<'_>) {
        let options = &self.rules.colons.options;
        if let Some((spaces, last)) = self.before(at, token) {
            let needed = usize::from(last.kind == Kind::Alias);
            let is_start = matches!(
                last.kind,
                Kind::Dash | Kind::Question | Kind::OpenBrace | Kind::Comma
            );
            let allowed = options.max_spaces_before.max(needed);
            if !is_start && spaces > allowed {
                found.place("yaml/colons", token.start - 1, || {
                    above(spaces, "before `:`", allowed)
                });
            }
        }
        if let Some((spaces, next)) = self.after(at, token)
            && spaces > options.max_spaces_after
        {
            found.place("yaml/colons", next.start - 1, || {
                above(spaces, "after `:`", options.max_spaces_after)
            });
        }
    }

    fn question(&self, at: usize, token: Token, found: &mut Found<'_>) {
        let allowed = self.rules.colons.options.max_spaces_after;
        if let Some((spaces, next)) = self.after(at, token)
            && spaces > allowed
        {
            found.place("yaml/colons", next.start - 1, || {
                above(spaces, "after `?`", allowed)
            });
        }
    }

    fn comma(&self, at: usize, token: Token, found: &mut Found<'_>) {
        let options = &self.rules.commas.options;
        match self.before(at, token) {
            Some((spaces, _)) if spaces > options.max_spaces_before => {
                found.place("yaml/commas", token.start - 1, || {
                    above(spaces, "before `,`", options.max_spaces_before)
                });
            }
            None => {
                let before = self.source.get(..token.start).unwrap_or_default();
                let place = token.start - usize::from(before.ends_with(' '));
                found.place("yaml/commas", place, || {
                    "a line starts with `,`".to_owned()
                });
            }
            _ => {}
        }
        if let Some((spaces, next)) = self.after(at, token) {
            if spaces > options.max_spaces_after {
                found.place("yaml/commas", next.start - 1, || {
                    above(spaces, "after `,`", options.max_spaces_after)
                });
            } else if spaces < options.min_spaces_after {
                found.place("yaml/commas", next.start, || {
                    below(spaces, "after `,`", options.min_spaces_after)
                });
            }
        }
    }

    fn dash(&self, at: usize, token: Token, found: &mut Found<'_>) {
        let allowed = self.rules.hyphens.options.max_spaces_after;
        if let Some((spaces, next)) = self.after(at, token)
            && spaces > allowed
        {
            found.place("yaml/hyphens", next.start - 1, || {
                above(spaces, "after `-`", allowed)
            });
        }
    }

    fn open(
        &self,
        at: usize,
        token: Token,
        (rule, options): (&'static str, &Brackets),
        found: &mut Found<'_>,
    ) {
        let Some(next) = self.tokens.get(at + 1).copied() else {
            return;
        };
        let is_empty = matches!(next.kind, Kind::CloseBrace | Kind::CloseBracket);
        let is_forbidden = match options.forbid {
            Forbid::All(all) => all,
            Forbid::NonEmpty(_) => !is_empty,
        };
        if is_forbidden {
            let what = if token.kind == Kind::OpenBrace {
                "a flow mapping"
            } else {
                "a flow sequence"
            };
            found.place(rule, token.end, || format!("{what} is not allowed"));
            return;
        }
        let Some((spaces, next)) = self.after(at, token) else {
            return;
        };
        let (min, max) = if is_empty {
            (
                options
                    .min_spaces_inside_empty
                    .unwrap_or(options.min_spaces_inside),
                options
                    .max_spaces_inside_empty
                    .unwrap_or(options.max_spaces_inside),
            )
        } else {
            (options.min_spaces_inside, options.max_spaces_inside)
        };
        let inside = inside_of(token.kind, is_empty);
        if spaces > max {
            found.place(rule, next.start - 1, || above(spaces, inside, max));
        } else if spaces < min {
            found.place(rule, next.start, || below(spaces, inside, min));
        }
    }

    fn close(
        &self,
        at: usize,
        token: Token,
        (rule, options): (&'static str, &Brackets),
        found: &mut Found<'_>,
    ) {
        let Some((spaces, last)) = self.before(at, token) else {
            return;
        };
        if matches!(last.kind, Kind::OpenBrace | Kind::OpenBracket) {
            return;
        }
        let inside = inside_of(token.kind, false);
        if spaces > options.max_spaces_inside {
            found.place(rule, token.start - 1, || {
                above(spaces, inside, options.max_spaces_inside)
            });
        } else if spaces < options.min_spaces_inside {
            found.place(rule, token.start, || {
                below(spaces, inside, options.min_spaces_inside)
            });
        }
    }
}

const fn inside_of(kind: Kind, is_empty: bool) -> &'static str {
    match (kind, is_empty) {
        (Kind::OpenBrace | Kind::CloseBrace, true) => "inside the empty `{}`",
        (Kind::OpenBrace | Kind::CloseBrace, false) => "inside `{ }`",
        (_, true) => "inside the empty `[]`",
        (_, false) => "inside `[ ]`",
    }
}

fn above(spaces: usize, place: &str, allowed: usize) -> String {
    format!("{} {place}, allowed are {allowed}", plural(spaces, "space"))
}

pub(super) fn below(spaces: usize, place: &str, needed: usize) -> String {
    format!("{} {place}, needed are {needed}", plural(spaces, "space"))
}
