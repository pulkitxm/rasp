use std::ops::Range;

use anyhow::Result;
use rayon::prelude::*;

use super::lexer::{Kind, Lexer, Syntax};
use super::rules::SeenCases;
use super::shapes::Formatted;

const SMALLEST: usize = 2048;
const AT_ONCE: usize = 256;

struct Rows<'a> {
    text: &'a str,
    rows: Vec<Range<usize>>,
}

impl<'a> Rows<'a> {
    fn of(text: &'a str, syntax: Syntax) -> Option<Self> {
        let mut depth = 0_usize;
        let mut first = true;
        let mut after_values = false;
        let mut start = None;
        let mut rows: Vec<Range<usize>> = Vec::new();
        let mut ended = false;
        for token in Lexer::new(text, syntax) {
            if token.kind == Kind::Comment {
                if first {
                    continue;
                }
                return None;
            }
            if first
                && !["insert", "replace"]
                    .iter()
                    .any(|word| token.text.eq_ignore_ascii_case(word))
            {
                return None;
            }
            first = false;
            let is = |text: &str| token.kind == Kind::Symbol && token.text == text;
            if is("(") {
                if depth == 0 && after_values && !ended {
                    start = Some(token.start);
                }
                depth += 1;
            } else if is(")") {
                depth = depth.checked_sub(1)?;
                if depth == 0
                    && let Some(start) = start.take()
                {
                    rows.push(start..token.start + 1);
                }
            } else if depth == 0 {
                if after_values && !is(",") {
                    ended = true;
                } else if token.kind == Kind::Word && token.text.eq_ignore_ascii_case("values") {
                    after_values = true;
                }
            }
        }
        (rows.len() > 2).then_some(Self { text, rows })
    }

    fn between(&self, row: usize) -> &'a str {
        let end = row.checked_sub(1).and_then(|before| self.rows.get(before));
        let start = self.rows.get(row);
        end.zip(start)
            .and_then(|(end, start)| self.text.get(end.end..start.start))
            .unwrap_or("")
    }

    fn after(&self) -> String {
        let separator = self.between(1);
        if separator
            .trim_start_matches([' ', '\t'])
            .starts_with(['\r', '\n'])
        {
            let row = self.rows.first().and_then(|row| self.text.get(row.clone()));
            [separator, row.unwrap_or(""), ";\n"].concat()
        } else {
            ";\n".to_owned()
        }
    }

    fn sample(&self, limit: usize) -> Option<usize> {
        let mut separators = (1..self.rows.len()).map(|row| self.between(row).contains('\n'));
        let lines = separators.next()?;
        if separators.any(|other| other != lines) {
            return None;
        }
        if lines {
            return Some(0);
        }
        let line = self.rows.first()?.start;
        self.rows
            .iter()
            .position(|row| row.end.saturating_sub(line) > limit * 4 + 8)
            .filter(|last| last + 2 < self.rows.len())
    }
}

fn last_tokens(text: &str, count: usize, syntax: Syntax) -> Option<usize> {
    let starts: Vec<_> = Lexer::new(text, syntax)
        .map(|token| token.start + token.text.len())
        .collect();
    starts
        .len()
        .checked_sub(count + 1)
        .and_then(|place| starts.get(place))
        .copied()
}

pub(super) fn format(
    text: &str,
    syntax: Syntax,
    limit: usize,
    run: impl Fn(&str) -> Result<Formatted> + Sync,
) -> Result<Formatted> {
    if text.len() < SMALLEST {
        return Ok(None);
    }
    let Some(rows) = Rows::of(text, syntax) else {
        return Ok(None);
    };
    let Some(sample) = rows.sample(limit) else {
        return Ok(None);
    };
    let Some(head) = rows.rows.get(sample).and_then(|row| text.get(..row.end)) else {
        return Ok(None);
    };
    let after = rows.after();
    let after_count = Lexer::new(&after, syntax).count();
    let Some((start, mut seen)) = run(&[head, &after].concat())? else {
        return Ok(None);
    };
    let Some(start) = last_tokens(&start, after_count, syntax).and_then(|end| start.get(..end))
    else {
        return Ok(None);
    };
    let last = rows.rows.len() - 1;
    let places: Vec<_> = (sample + 1..rows.rows.len()).collect();
    let parts = places
        .par_chunks(AT_ONCE)
        .map(|places| {
            let mut made = String::new();
            let mut all = SeenCases::default();
            let mut piece = String::from(head);
            for place in places {
                piece.truncate(head.len());
                let from = rows.rows.get(place - 1).map_or(0, |row| row.end);
                let to = rows.rows.get(*place).map_or(0, |row| row.end);
                let ends = *place == last;
                let own = text
                    .get(from..if ends { text.len() } else { to })
                    .unwrap_or("");
                piece.push_str(own);
                if !ends {
                    piece.push_str(&after);
                }
                let Some((output, seen)) = run(&piece)? else {
                    return Ok(None);
                };
                let after = if ends { 0 } else { after_count };
                let count = Lexer::new(own, syntax).count();
                let Some(start) = last_tokens(&output, count + after, syntax) else {
                    return Ok(None);
                };
                let end = if ends {
                    Some(output.len())
                } else {
                    last_tokens(&output, after, syntax)
                };
                let Some(part) = end.and_then(|end| output.get(start..end)) else {
                    return Ok(None);
                };
                made.push_str(part);
                all.add(&seen);
            }
            Ok(Some((made, all)))
        })
        .collect::<Result<Option<Vec<_>>>>()?;
    let Some(parts) = parts else {
        return Ok(None);
    };
    let mut made = String::with_capacity(text.len());
    made.push_str(start);
    for (part, more) in parts {
        made.push_str(&part);
        seen.add(&more);
    }
    Ok(Some((made, seen)))
}
