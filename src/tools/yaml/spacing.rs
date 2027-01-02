use super::check::Found;
use super::config::{Brackets, Forbid, Rules};
use super::tokens::{Kind, Token};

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
            if !is_start && spaces > options.max_spaces_before.max(needed) {
                found.place("yaml/colons", token.start - 1, || {
                    "too many spaces before the colon".to_owned()
                });
            }
        }
        if let Some((spaces, next)) = self.after(at, token)
            && spaces > options.max_spaces_after
        {
            found.place("yaml/colons", next.start - 1, || {
                "too many spaces after the colon".to_owned()
            });
        }
    }

    fn question(&self, at: usize, token: Token, found: &mut Found<'_>) {
        if let Some((spaces, next)) = self.after(at, token)
            && spaces > self.rules.colons.options.max_spaces_after
        {
            found.place("yaml/colons", next.start - 1, || {
                "too many spaces after the question mark".to_owned()
            });
        }
    }

    fn comma(&self, at: usize, token: Token, found: &mut Found<'_>) {
        let options = &self.rules.commas.options;
        match self.before(at, token) {
            Some((spaces, _)) if spaces > options.max_spaces_before => {
                found.place("yaml/commas", token.start - 1, || {
                    "too many spaces before the comma".to_owned()
                });
            }
            None => {
                let before = self.source.get(..token.start).unwrap_or_default();
                let place = token.start - usize::from(before.ends_with(' '));
                found.place("yaml/commas", place, || {
                    "the comma is at the start of a line".to_owned()
                });
            }
            _ => {}
        }
        if let Some((spaces, next)) = self.after(at, token) {
            if spaces > options.max_spaces_after {
                found.place("yaml/commas", next.start - 1, || {
                    "too many spaces after the comma".to_owned()
                });
            } else if spaces < options.min_spaces_after {
                found.place("yaml/commas", next.start, || {
                    "too few spaces after the comma".to_owned()
                });
            }
        }
    }

    fn dash(&self, at: usize, token: Token, found: &mut Found<'_>) {
        if let Some((spaces, next)) = self.after(at, token)
            && spaces > self.rules.hyphens.options.max_spaces_after
        {
            found.place("yaml/hyphens", next.start - 1, || {
                "too many spaces after the hyphen".to_owned()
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
        if spaces > max {
            let inside = if is_empty { "empty " } else { "" };
            found.place(rule, next.start - 1, || {
                format!("too many spaces inside {inside}{}", name_of(token.kind))
            });
        } else if spaces < min {
            let inside = if is_empty { "empty " } else { "" };
            found.place(rule, next.start, || {
                format!("too few spaces inside {inside}{}", name_of(token.kind))
            });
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
        if spaces > options.max_spaces_inside {
            found.place(rule, token.start - 1, || {
                format!("too many spaces inside {}", name_of(token.kind))
            });
        } else if spaces < options.min_spaces_inside {
            found.place(rule, token.start, || {
                format!("too few spaces inside {}", name_of(token.kind))
            });
        }
    }
}

const fn name_of(kind: Kind) -> &'static str {
    match kind {
        Kind::OpenBrace | Kind::CloseBrace => "braces",
        _ => "brackets",
    }
}
