use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::ruby_regex::Regexp;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["eval", "class_eval", "module_eval", "instance_eval"],
    make: |_| Box::new(DocumentDynamicEvalDefinition),
    ..CopDef::new("Style/DocumentDynamicEvalDefinition")
};

struct DocumentDynamicEvalDefinition;

crate::regexes! {
    BLOCK_COMMENT = r"^\s*#(?!{)";
    COMMENT = r"\s*#(?!{).*";
}

fn interpolations(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    node.child_nodes().filter(|child| child.is(Kind::Begin))
}

fn comment_blocks<'t>(lines: impl Iterator<Item = (usize, &'t str)>) -> Vec<String> {
    let mut blocks: Vec<(usize, String)> = Vec::new();
    for (index, line) in lines {
        if !BLOCK_COMMENT.is_match(line) {
            continue;
        }
        let text = BLOCK_COMMENT.replace_all(line, |_| String::new());
        match blocks.last_mut() {
            Some((last, block)) if *last + 1 == index => {
                *last = index;
                block.push('\n');
                block.push_str(&text);
            }
            _ => blocks.push((index, text)),
        }
    }
    blocks.into_iter().map(|(_, block)| block).collect()
}

fn source_pattern(source: &str) -> String {
    if source.is_blank() {
        return r"\s+".to_owned();
    }
    let source = COMMENT.replace_all(source, |_| String::new());
    if source.is_blank() {
        return String::new();
    }
    let segments: Vec<_> = source
        .strip_ws()
        .split("\\#")
        .map(|segment| fancy_regex::escape(segment).into_owned())
        .collect();
    format!(r"\s*{}", segments.join(r"\\?#"))
}

fn has_comment_block<'a>(cx: &Cx<'a>, node: Node<'a>, heredoc: Node<'a>) -> bool {
    let Some(body) = heredoc.loc(LocKey::HeredocBody) else {
        return false;
    };
    let mut comments =
        comment_blocks((body.line()..=body.last_line()).map(|line| (line, cx.line(line))));
    let preceding = cx.comments_in_lines(node.first_line(), node.last_line());
    comments.extend(comment_blocks(
        preceding
            .iter()
            .map(|comment| (comment.line(), comment.text())),
    ));
    if comments.is_empty() {
        return false;
    }
    let pattern: String = heredoc
        .child_nodes()
        .map(|child| {
            if child.is(Kind::Begin) {
                ".+".to_owned()
            } else {
                source_pattern(child.source())
            }
        })
        .collect();
    Regexp::compile(&pattern, "").is_ok_and(|regexp| {
        comments.iter().any(|comment| regexp.is_match(comment))
            || regexp.is_match(&comments.concat())
    })
}

impl<'a> Cop<'a> for DocumentDynamicEvalDefinition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let argument = node
            .first_argument()
            .filter(|arg| arg.is(Kind::Dstr) && interpolations(*arg).next().is_some());
        let (Some(argument), Some(selector)) = (argument, node.loc_selector()) else {
            return;
        };
        let has_inline_comments =
            interpolations(argument).all(|n| COMMENT.is_match(cx.line(n.first_line())));
        if !has_inline_comments && !has_comment_block(cx, node, argument) {
            cx.offense(
                selector,
                "Add a comment block showing its appearance if interpolated.",
            );
        }
    }
}
