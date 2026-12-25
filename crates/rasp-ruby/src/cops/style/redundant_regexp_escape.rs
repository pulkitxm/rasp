use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::regexp_tree::{Class, RegexpTree};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Regexp],
    autocorrect: true,
    incompatible: &["Style/RegexpLiteral"],
    make: |_| Box::new(RedundantRegexpEscape),
    ..CopDef::new("Style/RedundantRegexpEscape")
};

crate::regexes! {
    ALPHANUMERIC = "[[:alnum:]]";
}

struct RedundantRegexpEscape;

fn is_hyphen_at_boundary(content: &[char], index: usize) -> bool {
    let before = |count: usize| index.checked_sub(count).and_then(|at| content.get(at));
    content.get(index + 2) == Some(&']') || (before(1) == Some(&'[') && before(2) != Some(&'\\'))
}

fn is_allowed(content: &[char], index: usize, escaped: char, is_in_set: bool) -> bool {
    let follows_hash = || index > 0 && content.get(index - 1) == Some(&'#');
    " \n[]^\\#".contains(escaped)
        || (matches!(escaped, '@' | '$') && follows_hash())
        || if is_in_set {
            escaped == '-' && !is_hyphen_at_boundary(content, index)
        } else {
            ".*+?{}()|$".contains(escaped)
        }
        || ALPHANUMERIC.is_match(escaped.encode_utf8(&mut [0; 4]))
}

fn makes_operator(content: &[char], index: usize, escaped: char, is_in_set: bool) -> bool {
    let before = index.checked_sub(1).and_then(|at| content.get(at));
    let after = content.get(index + 2..).unwrap_or_default();
    match (escaped, is_in_set) {
        ('&', true) => before == Some(&'&') || matches!(after, ['&', ..] | ['\\', '&', ..]),
        (':', true) => before == Some(&'['),
        (',', false) => before.is_some_and(|c| *c == '{' || c.is_ascii_digit()),
        _ => false,
    }
}

impl<'a> Cop<'a> for RedundantRegexpEscape {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(begin), Some(end), Some(tree)) =
            (node.loc_begin(), node.loc_end(), RegexpTree::of(node))
        else {
            return;
        };
        let content: Vec<char> = begin
            .end()
            .with_end(end.begin_pos())
            .source()
            .chars()
            .collect();
        for expression in tree.expressions() {
            if expression.class() != Class::Escape {
                continue;
            }
            let Some(escaped) = expression.text().chars().nth(1) else {
                continue;
            };
            let index = expression.start();
            if begin.source().ends_with(escaped)
                || end.source().starts_with(escaped)
                || is_allowed(&content, index, escaped, expression.set_depth > 0)
            {
                continue;
            }
            let start = begin.end_pos() + index;
            if start >= cx.src.len() {
                cx.abort();
                return;
            }
            let range = cx.range(start, start + 2);
            cx.add(range, "Redundant escape inside regexp literal", |fix| {
                let changes_meaning = || {
                    cx.src.slice(0, start).ends_with('#')
                        || makes_operator(&content, index, escaped, expression.set_depth > 0)
                };
                if !expression.is_misplaced() && !(cx.keeps_code() && changes_meaning()) {
                    fix.remove_leading(range, 1);
                }
            });
        }
    }
}
