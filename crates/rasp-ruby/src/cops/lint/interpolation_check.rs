use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::parse::parse;
use crate::source::Source;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr],
    autocorrect: true,
    make: |_| Box::new(InterpolationCheck),
    ..CopDef::new("Lint/InterpolationCheck")
};

struct InterpolationCheck;

const MSG: &str = "Interpolation in single quoted string detected. \
                   Use double quoted strings if you need interpolation.";

crate::regexes! {
    INTERPOLATION = r"(?<!\\)#\{.*\}";
    ESCAPE_OR_QUOTE = r#"\\.|""#;
}

fn interpolated_source(node: Node<'_>) -> String {
    let source = node.source();
    let content = source
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or(source);
    if !content.contains('"') {
        return format!("\"{content}\"");
    }
    let is_continued = node.parent().is_some_and(|parent| parent.is(Kind::Dstr))
        && node.left_sibling().node().is_some();
    if !is_continued {
        return format!("%{{{content}}}");
    }
    let escaped = ESCAPE_OR_QUOTE.replace_all(content, |found| match &found[0] {
        "\"" => "\\\"".to_owned(),
        escape => escape.to_owned(),
    });
    format!("\"{escaped}\"")
}

fn is_valid_string(cx: &Cx<'_>, node: Node<'_>, text: String) -> bool {
    let source = Source::new(cx.path(), text);
    let parsed = parse(&source, cx.ruby);
    parsed.error.is_none()
        && parsed.tree.root().is_some_and(|root| {
            root.is(Kind::Dstr)
                && (!root.each_node().any(|inner| inner.is(Kind::Yield))
                    || node.ancestors().any(Node::is_any_def))
        })
}

impl<'a> Cop<'a> for InterpolationCheck {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_single_quoted()
            || node.loc_end().is_none()
            || node.parent().is_some_and(|parent| parent.is(Kind::Regexp))
            || !INTERPOLATION.is_match(node.source())
            || node.is_heredoc()
            || node.ancestors().any(Node::is_heredoc)
        {
            return;
        }
        let replacement = interpolated_source(node);
        if is_valid_string(cx, node, replacement.clone()) {
            cx.add(node, MSG, |fix| fix.replace(node, replacement));
        }
    }
}
