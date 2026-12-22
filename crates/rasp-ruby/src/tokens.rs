use crate::source::{Source, to_u32};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: &'static str,
    pub begin: u32,
    pub end: u32,
}

pub(crate) fn normalize(src: &Source, raw: Vec<Token>, comments: &[(u32, u32)]) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(raw.len() + comments.len());
    let mut at = 0;
    let mut last = 0;
    let mut open: Vec<Option<u32>> = Vec::new();
    let mut bodies: Vec<(u32, u32)> = Vec::new();
    while at < raw.len() {
        let token = raw[at];
        if token.kind == "tNL" {
            let newline = newline(src, token, last);
            if (newline.begin as usize) < src.len() {
                out.push(newline);
            }
            at += 1;
            continue;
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
                bodies.push((begin, token.end + 1));
            }
        } else {
            last = token.end;
        }
        match token.kind {
            "EOF" | "END_OF_INPUT" => {}
            "tSTRING_BEG" => {
                if let Some(end) = monolithic(src, &raw, at) {
                    out.push(Token {
                        kind: "tSTRING",
                        begin: token.begin,
                        end: raw[end].end,
                    });
                    open.pop();
                    last = if open.is_empty() { raw[end].end } else { last };
                    at = end + 1;
                    continue;
                }
                out.push(token);
            }
            "tSYMBEG" if token.end - token.begin == 1 => {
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
                let end = match raw.get(at + 1) {
                    Some(next) if next.begin >= token.begin && next.begin < token.end => next.begin,
                    _ => token.end,
                };
                for (begin, end) in outside(&bodies, token.begin, end) {
                    lines(
                        src,
                        Token {
                            begin,
                            end,
                            ..token
                        },
                        &mut out,
                    );
                }
            }
            "tUMINUS_NUM" => out.push(Token {
                kind: "tUNARY_NUM",
                ..token
            }),
            "tCHAR" => out.push(Token {
                kind: "tCHARACTER",
                ..token
            }),
            "tINTEGER" | "tFLOAT" | "tRATIONAL" | "tIMAGINARY"
                if matches!(src.char(token.begin as usize), Some('-' | '+')) =>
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
    out.dedup();
    out
}

fn outside(bodies: &[(u32, u32)], begin: u32, end: u32) -> Vec<(u32, u32)> {
    let mut parts = vec![(begin, end)];
    for &(first, last) in bodies {
        parts = parts
            .into_iter()
            .flat_map(|(begin, end)| [(begin, end.min(first)), (begin.max(last), end)])
            .filter(|(begin, end)| begin < end)
            .collect();
    }
    parts
}

fn newline(src: &Source, token: Token, last: u32) -> Token {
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

fn monolithic(src: &Source, raw: &[Token], at: usize) -> Option<usize> {
    let opening = src.char(raw[at].begin as usize)?;
    if raw[at].end - raw[at].begin != 1 || !matches!(opening, '\'' | '"') {
        return None;
    }
    let mut end = at + 1;
    while raw.get(end)?.kind == "tSTRING_CONTENT" {
        end += 1;
    }
    let first = src.line_of(raw[at].begin as usize);
    (raw[end].kind == "tSTRING_END" && src.line_of(raw[end].begin as usize) == first).then_some(end)
}

fn continued(line: &str) -> bool {
    line.chars().rev().take_while(|&c| c == '\\').count() % 2 == 1
}

fn lines(src: &Source, token: Token, out: &mut Vec<Token>) {
    let mut begin = token.begin;
    while begin < token.end {
        let mut line = src.line_of(begin as usize);
        while continued(src.line(line)) && src.line_start(line + 1) < token.end as usize {
            line += 1;
        }
        let next = src.line_start(line + 1);
        let end = u32::try_from(next).unwrap_or(token.end).min(token.end);
        out.push(Token {
            kind: token.kind,
            begin,
            end,
        });
        if end <= begin {
            break;
        }
        begin = end;
    }
}
