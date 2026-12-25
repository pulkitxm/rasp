use crate::alignment::{correct_with_tabs, leading_whitespace};
use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::{signed, spaces};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Class],
    autocorrect: true,
    incompatible: &["Style/DataInheritance", "Style/StructInheritance"],
    make: |_| Box::new(ClassAndModuleChildren),
    ..CopDef::new("Style/ClassAndModuleChildren")
};

struct ClassAndModuleChildren;

fn style_for<'a>(cx: &Cx<'a>, kind: Kind) -> &'a str {
    let key = if kind == Kind::Class {
        "EnforcedStyleForClasses"
    } else {
        "EnforcedStyleForModules"
    };
    cx.config.str(key).unwrap_or_else(|| cx.style())
}

fn is_const_namespace(namespace: Option<Node<'_>>) -> bool {
    namespace.is_none_or(|node| match node.kind() {
        Kind::Cbase => true,
        Kind::Const => is_const_namespace(node.namespace()),
        _ => false,
    })
}

fn leading_spaces(node: Node<'_>) -> &str {
    leading_whitespace(node.range().source_line())
}

fn namespace_kind(node: Node<'_>, namespace: Node<'_>) -> Kind {
    let is_defined_as_class = node.left_sibling().node().is_some_and(|sibling| {
        sibling
            .each_node()
            .any(|n| n.is(Kind::Class) && n.node(0) == Some(namespace))
    });
    if is_defined_as_class {
        Kind::Class
    } else {
        Kind::Module
    }
}

fn nest<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let Some(name) = node.node(0) else { return };
    let (Some(namespace), Some(keyword), Some(end), Some(colons)) = (
        name.namespace(),
        node.loc_keyword(),
        node.loc_end(),
        name.loc(LocKey::DoubleColon),
    ) else {
        cx.abort();
        return;
    };
    let kind = namespace_kind(node, namespace);
    if style_for(cx, kind) == "compact" {
        return;
    }
    let leading = leading_spaces(node);
    let padding = format!("{}{leading}", cx.indentation(node));
    let end_padding = padding.replacen(&spaces(end.column()), "", 1);
    fix.replace(keyword, kind.name());
    fix.replace(colons, format!("\n{padding}{} ", keyword.source()));
    fix.replace(end, format!("{end_padding}end\n{leading}end"));
}

fn compacted_header<'a>(cx: &Cx<'a>, node: Node<'a>, body: Node<'a>) -> Option<String> {
    let mut lines: Vec<_> = cx
        .comments_of(body)
        .iter()
        .map(|comment| comment.text().to_owned())
        .collect();
    lines.push(format!(
        "{} {}::{}",
        body.kind().name(),
        node.node(0)?.const_name()?,
        body.node(0)?.const_name()?
    ));
    Some(lines.join("\n"))
}

fn inline_end(end: Range<'_>) -> Range<'_> {
    let is_before = |pos: usize, wanted: char| {
        pos.checked_sub(1)
            .and_then(|pos| end.src.raw.chars().nth(pos))
            == Some(wanted)
    };
    let mut begin = end.begin_pos();
    while is_before(begin, ' ') {
        begin -= 1;
    }
    if is_before(begin, ';') {
        begin -= 1;
    }
    end.with_begin(begin)
}

fn unindent<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, body: Node<'a>) {
    let (Some(content), Some(name), Some(end)) =
        (body.last_child().node(), body.loc_name(), body.loc_end())
    else {
        return;
    };
    let width = cx.indentation_width();
    let columns = |text: &str| -> usize {
        let widths = text.chars().map(|c| if c == '\t' { width } else { 1 });
        widths.sum()
    };
    let delta =
        signed(columns(leading_spaces(node)) + width) - signed(columns(leading_spaces(content)));
    let (first, last) = (name.line() + 1, end.line() - 1);
    if delta < 0 && first <= last {
        let range = cx.range(cx.src.line_start(first), cx.src.line_end(last));
        correct_with_tabs(cx, fix, range, delta, true);
    }
}

fn compact<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, body: Node<'a>) {
    let is_inside_compacted = node
        .ancestors()
        .any(|a| a.is_any(&[Kind::Class, Kind::Module]) && cx.is_ignored_node(a));
    if style_for(cx, body.kind()) == "nested" || is_inside_compacted {
        return;
    }
    cx.ignore_node(node);
    let (Some(keyword), Some(name), Some(end), Some(header)) = (
        node.loc_keyword(),
        body.loc_name(),
        body.loc_end(),
        compacted_header(cx, node, body),
    ) else {
        cx.abort();
        return;
    };
    fix.replace(cx.range(keyword.begin_pos(), name.end_pos()), header);
    fix.remove(if end.begins_its_line() {
        cx.range(end.begin_pos() - end.column(), end.end_pos() + 1)
    } else {
        inline_end(end)
    });
    unindent(cx, fix, node, body);
}

impl<'a> Cop<'a> for ClassAndModuleChildren {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let style = style_for(cx, node.kind());
        let has_superclass = node.is(Kind::Class) && node.node(1).is_some();
        let (Some(name), Some(range)) = (node.node(0), node.loc_name()) else {
            return;
        };
        let namespace = name.namespace();
        if (has_superclass && style != "nested")
            || namespace.is_some_and(|n| n.is(Kind::Cbase))
            || !is_const_namespace(namespace)
            || node
                .parent()
                .is_some_and(|parent| parent.is_any(&[Kind::Class, Kind::Module]))
        {
            return;
        }
        if style == "nested" {
            if name.source().contains("::") {
                let message = "Use nested module/class definitions instead of compact style.";
                cx.add(range, message, |fix| nest(cx, fix, node));
            }
        } else if let Some(body) = node
            .body()
            .filter(|body| body.is_any(&[Kind::Class, Kind::Module]))
        {
            let message = "Use compact module/class definition instead of nested style.";
            cx.add(range, message, |fix| compact(cx, fix, node, body));
        }
    }
}
