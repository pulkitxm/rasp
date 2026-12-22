use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::range_with_comments::range_with_comments;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::is_space;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["require", "require_relative"],
    autocorrect: true,
    make: |_| Box::<RequireOrder<'_>>::default(),
    ..CopDef::new("Style/RequireOrder")
};

#[derive(Default)]
struct RequireOrder<'a> {
    list: Option<(u32, &'a str)>,
    next: usize,
    seen_to: usize,
    highest: Vec<(&'a [u8], Node<'a>)>,
}

fn is_block_form(node: Node<'_>) -> bool {
    node.is(Kind::If) && !node.is_modifier_form()
}

fn statement(node: Node<'_>) -> Node<'_> {
    node.parent()
        .filter(|parent| parent.is(Kind::If))
        .unwrap_or(node)
}

fn is_only_require(node: &Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.receiver().is_none()
        && node.child_count() == 3
        && node.is_method_in(&["require", "require_relative"])
}

fn required(sibling: Node<'_>) -> Option<Node<'_>> {
    if !sibling.is(Kind::If) {
        return Some(sibling);
    }
    if is_block_form(sibling) {
        return None;
    }
    [2, 1]
        .iter()
        .filter_map(|&index| sibling.node(index))
        .find(is_only_require)
}

fn name(node: Node<'_>) -> Option<&[u8]> {
    node.first_argument()
        .filter(|first| first.is(Kind::Str))
        .and_then(|first| first.child(0).bytes())
}

impl<'a> RequireOrder<'a> {
    fn add(&mut self, cx: &Cx<'a>, method: &str, sibling: Node<'a>) {
        let found = required(sibling).filter(|other| {
            other.is(Kind::Send)
                && other.is_method(method)
                && other.has_arguments()
                && other.receiver().is_none()
        });
        let Some((other, name)) = found.and_then(|other| Some((other, name(other)?))) else {
            self.highest.clear();
            return;
        };
        let begin = other.begin_pos();
        if cx.src.slice(self.seen_to, begin).contains("\n\n") {
            self.highest.clear();
        }
        self.seen_to = begin;
        if self.highest.last().is_none_or(|(last, _)| *last < name) {
            self.highest.push((name, sibling));
        }
    }

    fn previous_older_sibling(&mut self, cx: &Cx<'a>, node: Node<'a>) -> Option<Node<'a>> {
        let statement = statement(node);
        let (parent, index) = statement.parent().zip(statement.sibling_index())?;
        let list = Some((parent.id(), node.method_name()));
        if self.list != list || self.next > index {
            *self = Self {
                list,
                ..Self::default()
            };
        }
        for sibling in (self.next..index).filter_map(|index| parent.node(index)) {
            self.add(cx, node.method_name(), sibling);
        }
        self.next = index;
        let own = name(node)?;
        let oldest = self.highest.partition_point(|(name, _)| *name <= own);
        self.highest
            .get(oldest)
            .filter(|_| {
                let between = cx.src.slice(self.seen_to, node.end_pos());
                !between.contains("\n\n")
            })
            .map(|(_, sibling)| *sibling)
    }
}

fn has_own_lines(node: Node<'_>) -> bool {
    let range = node.range();
    let line_end = range.src.line_end(range.last_line());
    let rest = range.src.slice(range.end_pos(), line_end);
    let rest = rest.trim_start_matches(is_space);
    range.begins_its_line() && (rest.is_empty() || rest.starts_with('#'))
}

fn move_before<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, moved: Node<'a>, sibling: Node<'a>) {
    let target = by_whole_lines(range_with_comments(cx, sibling), true);
    let mut range = by_whole_lines(range_with_comments(cx, moved), true);
    let mut source = range.source().to_owned();
    if !source.ends_with('\n') {
        source.push('\n');
        range = range.adjust(-1, 0);
    }
    fix.remove(range);
    fix.insert_before(target.begin(), source);
}

impl<'a> Cop<'a> for RequireOrder<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.has_arguments() || node.parent().is_none_or(is_block_form) {
            return;
        }
        let Some(sibling) = self.previous_older_sibling(cx, node) else {
            return;
        };
        let message = format!("Sort `{}` in alphabetical order.", node.method_name());
        cx.add(node, message, |fix| {
            let moved = statement(node);
            if has_own_lines(sibling) && has_own_lines(moved) {
                move_before(cx, fix, moved, sibling);
            }
        });
    }
}
