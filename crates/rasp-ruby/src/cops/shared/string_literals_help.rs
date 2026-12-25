use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{inspect_str, is_double_quotes_required, str_literal};

#[must_use]
pub fn is_wrong_quotes(cx: &Cx<'_>, source: &str) -> bool {
    if source.starts_with(['%', '?']) {
        return false;
    }
    if cx.is_style("single_quotes") {
        return !is_double_quotes_required(source);
    }
    let mut previous = '\0';
    !source.chars().any(|c| {
        let is_special = c == '"'
            || (previous == '\\' && !matches!(c, '\'' | '\\'))
            || (previous == '#' && matches!(c, '@' | '{' | '$'));
        previous = c;
        is_special
    })
}

#[must_use]
pub fn is_inside_interpolation(node: Node<'_>) -> bool {
    node.ancestors()
        .skip_while(|ancestor| !ancestor.is(Kind::Begin))
        .any(|ancestor| ancestor.is_any(&[Kind::Dstr, Kind::Dsym, Kind::Regexp]))
}

pub fn correct_quotes<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let literal = if cx.is_style("single_quotes") {
        str_literal(node)
    } else {
        inspect_str(node)
    };
    fix.replace(node, literal);
}
