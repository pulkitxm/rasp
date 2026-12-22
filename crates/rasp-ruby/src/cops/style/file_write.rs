use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["open"],
    autocorrect: true,
    make: |_| Box::new(FileWrite),
    ..CopDef::new("Style/FileWrite")
};

struct FileWrite;

crate::patterns! {
    OPEN = r#"(send
      (const {nil? cbase} :File)
      :open
      $_
      (str ${"w" "wt" "wb" "w+" "w+t" "w+b"})
      (block-pass (sym :write))?)"#;
    WRITE = r"{
        (send _ :write $_)
        (block _ (args (arg _name)) (send (lvar _name) :write $_))
        (numblock _ 1 (send (lvar :_1) :write $_))
        (itblock _ :it (send (lvar :it) :write $_))
    }";
}

struct Writing<'a> {
    filename: Node<'a>,
    is_binary: bool,
    content: Node<'a>,
    node: Node<'a>,
    range: Range<'a>,
}

fn writing<'a>(open: Node<'a>) -> Option<Writing<'a>> {
    let found = OPEN.captures(open)?;
    let node = open.parent()?;
    let content = WRITE.captures(node)?.first()?.node()?;
    (!content.is(Kind::Splat)).then_some(Writing {
        filename: found.first()?.node()?,
        is_binary: found.get(1)?.child().str()?.ends_with('b'),
        content,
        node,
        range: open.loc_selector()?.with_end(node.end_pos()),
    })
}

fn heredocs<'a>(node: Node<'a>) -> impl Iterator<Item = Node<'a>> {
    std::iter::once(node)
        .chain(node.descendants().filter(|child| child.is_any_str()))
        .filter(|child| child.is_heredoc())
}

fn heredoc_range<'a>(heredoc: Node<'a>) -> Range<'a> {
    let (body, end) = (
        heredoc.loc(LocKey::HeredocBody),
        heredoc.loc(LocKey::HeredocEnd),
    );
    body.zip(end).map_or_else(
        || heredoc.range(),
        |(body, end)| body.with_end(end.end_pos()),
    )
}

fn rest_of_line(range: Range<'_>) -> Range<'_> {
    range.end().with_end(range.src.line_end(range.last_line()))
}

fn is_line_end_inside_literal(cx: &Cx<'_>, rest: Range<'_>) -> bool {
    let end = rest.end_pos();
    let innermost = cx
        .root
        .into_iter()
        .flat_map(Node::each_node)
        .filter(|node| {
            node.expr()
                .is_some_and(|range| range.begin_pos() < end && end < range.end_pos())
        })
        .last();
    innermost.is_some_and(|node| match node.kind() {
        Kind::Array => node.is_percent_literal(),
        kind => kind.is_any_str() || kind.is_any_sym() || kind == Kind::Regexp,
    })
}

impl<'a> Writing<'a> {
    fn method(&self) -> &'static str {
        if self.is_binary { "binwrite" } else { "write" }
    }

    fn removed_heredocs(&self) -> Vec<Node<'a>> {
        let mut removed: Vec<_> = heredocs(self.filename)
            .chain(heredocs(self.content))
            .filter(|heredoc| heredoc_range(*heredoc).end_pos() <= self.node.end_pos())
            .collect();
        removed.sort_by_key(|heredoc| heredoc_range(*heredoc).begin_pos());
        removed
    }

    fn contains_foreign_heredoc(&self, cx: &Cx<'a>, removed: &[Node<'a>]) -> bool {
        cx.root.into_iter().flat_map(heredocs).any(|heredoc| {
            !removed.iter().any(|other| other.same(heredoc))
                && self.range.contains(heredoc_range(heredoc))
        })
    }

    fn bodies_to_restore(&self, removed: &[Node<'a>]) -> Vec<Range<'a>> {
        let bodies: Vec<_> = removed
            .iter()
            .map(|heredoc| heredoc_range(*heredoc))
            .collect();
        let arguments = [self.filename.range(), self.content.range()];
        let is_inside = |body: Range<'a>| {
            arguments
                .iter()
                .chain(&bodies)
                .any(|container| *container != body && container.contains(body))
        };
        bodies
            .iter()
            .copied()
            .filter(|body| !is_inside(*body))
            .collect()
    }

    fn overlaps_later_replacement(&self, cx: &Cx<'a>, corrected: Range<'a>) -> bool {
        cx.root
            .into_iter()
            .flat_map(Node::each_node)
            .filter(|node| node.is(Kind::Send) && node.is_method("open"))
            .filter_map(writing)
            .any(|other| {
                let begin = other.range.begin_pos();
                !other.node.same(self.node)
                    && corrected.begin_pos() < begin
                    && begin < corrected.end_pos()
            })
    }

    fn correct(&self, cx: &Cx<'a>, fix: &mut Corrector<'a>) {
        let removed = self.removed_heredocs();
        if self.contains_foreign_heredoc(cx, &removed) {
            return;
        }
        let bodies = self.bodies_to_restore(&removed);
        let mut range = self.range;
        let mut replacement = format!(
            "{}({}, {})",
            self.method(),
            self.filename.source(),
            self.content.source()
        );
        if !bodies.is_empty() {
            let rest = rest_of_line(range);
            if is_line_end_inside_literal(cx, rest) {
                return;
            }
            range = range.join(rest);
            replacement.push_str(rest.source());
            for body in bodies {
                replacement.push('\n');
                replacement.push_str(body.source());
            }
        }
        if !self.overlaps_later_replacement(cx, range) {
            fix.replace(range, replacement);
        }
    }
}

impl<'a> Cop<'a> for FileWrite {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(writing) = writing(node) {
            let message = format!("Use `File.{}`.", writing.method());
            cx.add(writing.node, message, |fix| writing.correct(cx, fix));
        }
    }
}
