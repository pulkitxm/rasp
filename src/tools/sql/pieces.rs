use std::path::Path;

use anyhow::Result;
use hashbrown::HashMap;
use rayon::prelude::*;
use sqruff_lib::core::config::Value;

use super::config::Settings;
use super::fixed::{Fixed, Setup, Use};
use super::guard::Difference;
use super::lexer::{Kind, Lexer, Syntax};
use super::rules::Seen;

const LARGEST_WHOLE: usize = 1 << 20;

enum Stop {
    Unparsed,
    Failed(anyhow::Error),
}

pub(super) fn format(path: &Path, settings: &Settings, text: &str) -> Result<Fixed> {
    let setup = Setup::of(settings.clone(), text, Use::Format)?;
    if !setup.formats_by_piece(text) {
        return setup.fix(path, text);
    }
    let pieces = cut(text, setup.syntax());
    let last = pieces.len().saturating_sub(1);
    let formatted = pieces
        .par_iter()
        .enumerate()
        .map(|(index, piece)| {
            let found = setup.fix_like_others(path, piece, index == last);
            match found.map_err(Stop::Failed)? {
                (Fixed::Unparsed(_), _) if text.len() <= LARGEST_WHOLE => Err(Stop::Unparsed),
                found => Ok(found),
            }
        })
        .collect::<Result<Vec<_>, Stop>>();
    let mut results = match formatted {
        Ok(results) => results,
        Err(Stop::Unparsed) => return setup.fix(path, text),
        Err(Stop::Failed(error)) => return Err(error),
    };
    let mut keywords = Policy::of(settings, KEYWORDS);
    let mut literals = Policy::of(settings, LITERALS);
    let mut again = Vec::new();
    for (index, (_, seen)) in results.iter().enumerate() {
        let mut policies = Vec::new();
        for (rule, follow) in [
            (KEYWORDS, keywords.follow(&seen.keywords)),
            (LITERALS, literals.follow(&seen.literals)),
        ] {
            match follow {
                Follow::Kept => {}
                Follow::Again(policy) => policies.push((rule, policy)),
                Follow::Unknown => return setup.fix(path, text),
            }
        }
        if !policies.is_empty() {
            again.push((index, policies));
        }
    }
    let redone = again
        .into_par_iter()
        .map(|(index, policies)| {
            let mut settings = settings.clone();
            for (rule, policy) in policies {
                set_policy(&mut settings, rule, policy);
            }
            let piece = pieces.get(index).copied().unwrap_or("");
            let setup = Setup::of(settings, piece, Use::Format)?;
            Ok((index, setup.fix_like_others(path, piece, index == last)?))
        })
        .collect::<Result<Vec<_>>>()?;
    for (index, result) in redone {
        if let Some(place) = results.get_mut(index) {
            *place = result;
        }
    }
    let mut fixed = String::with_capacity(text.len());
    let mut line = 0;
    for (piece, (result, _)) in pieces.iter().zip(results) {
        match result {
            Fixed::Text(text) => fixed.push_str(&text),
            Fixed::Unparsed(unparsed) => return Ok(Fixed::Unparsed(unparsed.later(line))),
            Fixed::Refused(difference) => {
                return Ok(Fixed::Refused(Difference::later(difference, line)));
            }
        }
        line += memchr::memchr_iter(b'\n', piece.as_bytes()).count();
    }
    Ok(Fixed::Text(fixed))
}

fn cut(text: &str, syntax: Syntax) -> Vec<&str> {
    let mut pieces = Vec::new();
    let (mut start, mut depth, mut end) = (0, 0_usize, None);
    for token in Lexer::new(text, syntax) {
        if let Some(end) = end.take()
            && text.get(end..token.start).is_some_and(|gap| {
                let ends = gap.trim_start_matches([' ', '\t']);
                matches!(ends, "\n" | "\n\n" | "\r\n" | "\r\n\r\n")
            })
        {
            pieces.extend(text.get(start..token.start));
            start = token.start;
        }
        match (token.kind, token.text) {
            (Kind::Symbol, "(" | "[" | "{") => depth += 1,
            (Kind::Symbol, ")" | "]" | "}") => depth = depth.saturating_sub(1),
            (Kind::Symbol, ";") if depth == 0 => end = Some(token.start + 1),
            _ => {}
        }
    }
    pieces.extend(text.get(start..));
    pieces
}

const KEYWORDS: &str = "capitalisation.keywords";
const LITERALS: &str = "capitalisation.literals";
const POLICY: &str = "capitalisation_policy";

fn set_policy(settings: &mut Settings, rule: &str, policy: &str) {
    let rules = settings
        .entry("rules".to_owned())
        .or_insert_with(|| Value::Map(HashMap::new()));
    if let Some(rules) = rules.as_map_mut()
        && let Some(rule) = rules
            .entry(rule.to_owned())
            .or_insert_with(|| Value::Map(HashMap::new()))
            .as_map_mut()
    {
        drop(rule.insert(POLICY.to_owned(), Value::String(policy.into())));
    }
}

enum Follow {
    Kept,
    Again(&'static str),
    Unknown,
}

struct Policy {
    possible: Option<Seen>,
}

impl Policy {
    fn of(settings: &Settings, rule: &str) -> Self {
        let chosen = settings
            .get("rules")
            .and_then(Value::as_map)
            .and_then(|rules| rules.get(rule))
            .and_then(Value::as_map)
            .and_then(|rule| rule.get(POLICY))
            .and_then(Value::as_string);
        Self {
            possible: chosen
                .is_none_or(|policy| policy == "consistent")
                .then_some(Seen::ANY),
        }
    }

    fn follow(&mut self, words: &[Seen]) -> Follow {
        let Some(possible) = self.possible.filter(|_| !words.is_empty()) else {
            return Follow::Kept;
        };
        if let Some(policy) = possible.policy() {
            return if words.iter().all(|word| word.and(possible) == possible) {
                Follow::Kept
            } else {
                Follow::Again(policy)
            };
        }
        if possible != Seen::ANY {
            return Follow::Unknown;
        }
        let mut left = possible;
        for word in words {
            let next = left.and(*word);
            if next == Seen::NONE {
                if left.policy().is_none() {
                    left = Seen::UPPER;
                }
                break;
            }
            left = next;
        }
        self.possible = Some(left);
        Follow::Kept
    }
}
