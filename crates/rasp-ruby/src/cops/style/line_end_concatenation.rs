use crate::cop::{Cop, CopDef, Cx};
use crate::tokens::Token;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    incompatible: &["Style/RedundantInterpolation"],
    make: |_| Box::new(LineEndConcatenation),
    ..CopDef::new("Style/LineEndConcatenation")
};

struct LineEndConcatenation;

fn is_string(cx: &Cx<'_>, token: &Token) -> bool {
    match token.kind {
        "tSTRING" => true,
        "tSTRING_BEG" | "tSTRING_END" => matches!(token.range(cx.src).source(), "'" | "\""),
        _ => false,
    }
}

fn token_after_string<'t>(tokens: &'t [Token]) -> Option<&'t Token> {
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            "tSTRING_BEG" => depth += 1,
            "tSTRING_END" => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 {
            return tokens.get(index + 1);
        }
    }
    None
}

fn check(cx: &Cx<'_>, tokens: &[Token]) {
    let [predecessor, operator, successor, ..] = tokens else {
        return;
    };
    if !is_string(cx, successor)
        || !matches!(operator.kind, "tPLUS" | "tLSHFT")
        || !is_string(cx, predecessor)
        || cx.token_line(operator) == cx.token_line(successor)
        || token_after_string(&tokens[2..])
            .is_some_and(|next| matches!(next.kind, "tSTAR2" | "tPERCENT" | "tDOT" | "tLBRACK2"))
    {
        return;
    }
    let range = operator.range(cx.src);
    let message = format!(
        "Use `\\` instead of `{}` to concatenate multiline strings.",
        range.source()
    );
    cx.add(range, message, |fix| {
        let range = with_surrounding_space(range, Space::RIGHT.no_newlines());
        let longer = range.resize(range.size() + 1);
        let is_continued = longer.source().ends_with('\\');
        fix.replace(if is_continued { longer } else { range }, "\\");
    });
}

impl<'a> Cop<'a> for LineEndConcatenation {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let tokens = cx.lexed_tokens();
        for index in 0..tokens.len() {
            check(cx, &tokens[index..]);
        }
    }
}
