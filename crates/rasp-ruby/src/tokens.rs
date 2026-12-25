use crate::source::{Source, to_u32};
use crate::strings::{Mode, is_end_of_input};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: &'static str,
    pub begin: u32,
    pub end: u32,
}

pub(crate) fn normalize(
    src: &Source,
    raw: &[Token],
    comments: &[(u32, u32)],
    version: u16,
) -> Vec<Token> {
    let mut modes: Vec<Mode> = Vec::new();
    let mut out: Vec<Token> = Vec::with_capacity(raw.len() + comments.len());
    let mut at = 0;
    let mut last = 0;
    let mut open: Vec<Option<u32>> = Vec::new();
    let mut bodies = Bodies::default();
    let mut interpolations = Vec::new();
    while at < raw.len() {
        let token = raw[at];
        if token.kind == "tNL" {
            let newline = newline(src, token, last);
            if matches!(version, 31 | 32)
                && at > 1
                && raw[at - 2].kind == "tCOMMA"
                && raw[at - 1].kind == "tBDOT3"
                && raw[at - 1].end == newline.begin
            {
                out.push(Token {
                    begin: newline.end,
                    ..newline
                });
                at += 1;
                continue;
            }
            if src.char(newline.begin as usize) == Some('\n') {
                out.push(newline);
            }
            at += 1;
            continue;
        }
        if token.kind == "tSTRING_DBEG" {
            interpolations.push((std::mem::take(&mut open), last, bodies.ranges.len()));
        } else if token.kind == "tSTRING_DEND"
            && let Some((outer, outer_last, seen)) = interpolations.pop()
        {
            (open, last) = (outer, outer_last);
            if version < 33 && matches!(open.last(), Some(Some(_))) {
                bodies.ranges.truncate(seen);
            }
        }
        let opens = matches!(token.kind, "tSTRING_BEG" | "tXSTRING_BEG");
        if opens && src.char(token.begin as usize) == Some('<') && token.end > token.begin + 2 {
            if open.is_empty() {
                last = token.end;
            }
            open.push(raw.get(at + 1).map(|body| body.begin));
        } else if !open.is_empty() {
            if opens {
                open.push(None);
            } else if matches!(token.kind, "tSTRING_END" | "tLABEL_END")
                && let Some(Some(begin)) = open.pop()
            {
                bodies.push(begin, token.end + 1);
            }
        } else {
            last = token.end;
        }
        match token.kind {
            kind if kind.ends_with("_BEG") || kind == "tSYMBEG" => {
                let opening = src.slice(token.begin as usize, token.end as usize);
                modes.push(Mode::from_opening(opening, version));
            }
            "tSTRING_END" | "tREGEXP_END" | "tLABEL_END" => {
                modes.pop();
            }
            _ => {}
        }
        match token.kind {
            "EOF" | "END_OF_INPUT" => {}
            "tSTRING_BEG" => {
                if let Some(end) = monolithic(src, raw, at, version) {
                    out.push(Token {
                        kind: "tSTRING",
                        begin: token.begin,
                        end: raw[end].end,
                    });
                    modes.pop();
                    open.pop();
                    last = if open.is_empty() { raw[end].end } else { last };
                    at = end + 1;
                    continue;
                }
                out.push(token);
            }
            "tSYMBEG" if token.end - token.begin == 1 => {
                modes.pop();
                if let Some(name) = raw.get(at + 1) {
                    out.push(Token {
                        kind: "tSYMBOL",
                        begin: token.begin,
                        end: name.end,
                    });
                    at += 2;
                    continue;
                }
            }
            "tREGEXP_END" => {
                out.push(Token {
                    kind: "tSTRING_END",
                    end: token.begin + 1,
                    ..token
                });
                out.push(Token {
                    kind: "tREGEXP_OPT",
                    begin: token.begin + 1,
                    ..token
                });
            }
            "tSPACE" if out.last().is_some_and(|last| last.kind.ends_with("_BEG")) => {}
            "tSPACE" => {
                let text = src.slice(token.begin as usize, token.end as usize);
                let blank = text.find('\n').map_or(text.len(), |at| at.max(1));
                out.push(Token {
                    end: token.begin + to_u32(blank),
                    ..token
                });
            }
            "tSTRING_CONTENT" => {
                let mode = modes.last().copied();
                let mut content = clipped(raw, at);
                while let Some(next) = raw.get(at + 1)
                    && next.kind == token.kind
                    && next.begin == content.end
                {
                    at += 1;
                    content.end = clipped(raw, at).end;
                }
                for (begin, end) in bodies.outside(content.begin, content.end) {
                    let part = Token {
                        begin,
                        end,
                        ..content
                    };
                    lines(src, part, mode, &mut out);
                }
            }
            "tIDENTIFIER" | "tCONSTANT"
                if version < 33
                    && at > 0
                    && matches!(raw[at - 1].kind, "tDOT" | "tANDDOT" | "tCOLON2")
                    && raw
                        .get(at + 1)
                        .is_some_and(|next| next.kind == "tNEQ" && next.begin == token.end) =>
            {
                out.push(Token {
                    kind: "tFID",
                    ..token
                });
            }
            "tUMINUS_NUM" => out.push(Token {
                kind: "tUNARY_NUM",
                ..token
            }),
            "tPIPE"
                if version < 27
                    && raw
                        .get(at + 1)
                        .is_some_and(|next| next.kind == "tPIPE" && next.begin == token.end) =>
            {
                out.push(Token {
                    kind: "tOROP",
                    end: token.end + 1,
                    ..token
                });
                last = token.end + 1;
                at += 2;
                continue;
            }
            "tBACK_REF" if version < 33 && at > 0 && raw[at - 1].kind == "tSTRING_DVAR" => {
                out.push(Token {
                    kind: "tGVAR",
                    ..token
                });
            }
            "tCHAR" => out.push(Token {
                kind: "tCHARACTER",
                ..token
            }),
            "tINTEGER" | "tFLOAT" | "tRATIONAL" | "tIMAGINARY"
                if matches!(src.char(token.begin as usize), Some('-' | '+'))
                    && (version < 33 || token.kind == "tINTEGER") =>
            {
                out.push(Token {
                    kind: "tUNARY_NUM",
                    end: token.begin + 1,
                    ..token
                });
                out.push(Token {
                    begin: token.begin + 1,
                    ..token
                });
            }
            "tFID" if is_defined_name(&out, version) => out.push(Token {
                kind: "tIDENTIFIER",
                ..token
            }),
            _ => out.push(token),
        }
        at += 1;
    }
    out.extend(comments.iter().map(|&(begin, end)| Token {
        kind: "tCOMMENT",
        begin,
        end,
    }));
    out.sort_by_key(|token| token.begin);
    if version >= 33 {
        out.dedup();
    }
    out
}

fn is_defined_name(before: &[Token], version: u16) -> bool {
    match before {
        [.., Token { kind: "kDEF", .. }] => true,
        _ if version >= 33 => false,
        [.., Token { kind: "kUNDEF", .. }]
        | [.., Token { kind: "kALIAS", .. }]
        | [.., Token { kind: "kALIAS", .. }, _] => true,
        [others @ .., _, Token { kind: "tCOMMA", .. }] => is_defined_name(others, version),
        [
            others @ ..,
            Token {
                kind: "tRPAREN", ..
            },
            Token {
                kind: "tDOT" | "tCOLON2",
                ..
            },
        ] => {
            let mut depth = 1_usize;
            let opening = others.iter().rposition(|token| {
                match token.kind {
                    "tRPAREN" => depth += 1,
                    "tLPAREN" | "tLPAREN2" | "tLPAREN_ARG" => depth -= 1,
                    _ => {}
                }
                depth == 0
            });
            opening.is_some_and(|at| matches!(others[..at], [.., Token { kind: "kDEF", .. }]))
        }
        [
            ..,
            Token { kind: "kDEF", .. },
            _,
            Token {
                kind: "tDOT" | "tCOLON2",
                ..
            },
        ] => true,
        _ => false,
    }
}

#[derive(Default)]
struct Bodies {
    ranges: Vec<(u32, u32, u32)>,
}

impl Bodies {
    fn push(&mut self, begin: u32, end: u32) {
        let furthest = self.ranges.last().map_or(end, |&(.., last)| last.max(end));
        self.ranges.push((begin, end, furthest));
    }

    fn outside(&self, begin: u32, end: u32) -> Vec<(u32, u32)> {
        let mut parts = vec![(begin, end)];
        let near = self.ranges.iter().rev();
        for &(first, last, _) in near.take_while(|&&(.., furthest)| furthest > begin) {
            parts = parts
                .into_iter()
                .flat_map(|(begin, end)| [(begin, end.min(first)), (begin.max(last), end)])
                .filter(|(begin, end)| begin < end)
                .collect();
        }
        parts.sort_unstable();
        parts
    }
}

fn clipped(raw: &[Token], at: usize) -> Token {
    let token = raw[at];
    let end = match raw.get(at + 1) {
        Some(next) if next.begin >= token.begin && next.begin < token.end => next.begin,
        _ => token.end,
    };
    Token { end, ..token }
}

fn newline(src: &Source, token: Token, last: u32) -> Token {
    if token.begin == token.end {
        return Token {
            end: token.end + 1,
            ..token
        };
    }
    let end = src.line_end(src.line_of(last as usize));
    let begin = to_u32(end);
    if begin >= token.begin || begin < last {
        return token;
    }
    Token {
        kind: token.kind,
        begin,
        end: begin + 1,
    }
}

fn monolithic(src: &Source, raw: &[Token], at: usize, version: u16) -> Option<usize> {
    let opening = src.char(raw[at].begin as usize)?;
    if raw[at].end - raw[at].begin != 1 || !matches!(opening, '\'' | '"') {
        return None;
    }
    let mut end = at + 1;
    while raw.get(end)?.kind == "tSTRING_CONTENT" {
        end += 1;
    }
    let text = src.slice(raw[at].begin as usize, raw[end].begin as usize);
    if version < 33 && text.bytes().any(is_end_of_input) {
        return None;
    }
    let first = src.line_of(raw[at].begin as usize);
    let last = src.line_of(raw[end].begin as usize);
    let single = first == last
        || (opening == '"' && end == at + 2 && (first..last).all(|line| continued(src.line(line))));
    (raw[end].kind == "tSTRING_END" && single).then_some(end)
}

fn continued(line: &str) -> bool {
    line.chars().rev().take_while(|&c| c == '\\').count() % 2 == 1
}

fn lines(src: &Source, token: Token, mode: Option<Mode>, out: &mut Vec<Token>) {
    let words = mode.is_some_and(|mode| mode.words);
    let joins = words || mode.is_none_or(|mode| mode.interpolate);
    let mut begin = token.begin;
    while begin < token.end {
        let mut line = src.line_of(begin as usize);
        while joins && continued(src.line(line)) && src.line_start(line + 1) < token.end as usize {
            line += 1;
        }
        let next = src.line_start(line + 1);
        let mut end = u32::try_from(next).unwrap_or(token.end).min(token.end);
        if mode.is_some_and(|mode| mode.version < 33)
            && let Some(at) = src
                .slice(begin as usize, end as usize)
                .chars()
                .position(|c| u8::try_from(c).is_ok_and(is_end_of_input))
        {
            end = begin + to_u32(at) + 1;
        }
        let text = src.slice(begin as usize, end as usize);
        if words
            || !joins
            || !text.trim_start().replace("\\\n", "").is_empty()
            || !text.contains('\\')
        {
            out.push(Token {
                kind: token.kind,
                begin,
                end,
            });
        }
        if end <= begin {
            break;
        }
        begin = end;
    }
}

#[cfg(test)]
mod tests {
    use super::Bodies;

    #[test]
    fn only_the_text_between_the_heredoc_bodies_is_left() {
        let mut state = 3_u64;
        let mut random = |below: u32| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            u32::try_from(state >> 33).unwrap() % below
        };
        for _ in 0..2_000 {
            let mut bodies = Bodies::default();
            let mut inside = [false; 40];
            for _ in 0..random(6) {
                let begin = random(30);
                let end = begin + 1 + random(9);
                bodies.push(begin, end);
                inside[begin as usize..end as usize].fill(true);
            }
            let begin = random(30);
            let end = begin + 1 + random(10);
            let left: Vec<u32> = bodies
                .outside(begin, end)
                .into_iter()
                .flat_map(|(begin, end)| begin..end)
                .collect();
            let expected: Vec<u32> = (begin..end).filter(|&at| !inside[at as usize]).collect();
            assert_eq!(left, expected);
        }
    }
}
