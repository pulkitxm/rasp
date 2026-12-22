use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::regexp_tree::{Class, Expression, Quantifier, RegexpTree};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(RedundantRegexpQuantifiers),
    ..CopDef::new("Lint/RedundantRegexpQuantifiers")
};

struct RedundantRegexpQuantifiers;

fn is_redundant_group(expression: Expression<'_>) -> bool {
    expression.class().is_passive_group()
        && expression
            .children()
            .filter(|child| !child.is_free_space())
            .count()
            == 1
}

fn mergeable_quantifier(expression: Expression<'_>) -> Option<&'static str> {
    let quantifier = expression.quantifier().filter(|q| q.is_greedy())?;
    match quantifier.bounds() {
        (0, None) => Some("*"),
        (0, Some(1)) => Some("?"),
        (1, None) => Some("+"),
        _ => None,
    }
}

fn quantifier_range<'a>(content: Range<'a>, quantifier: Quantifier<'_>) -> Range<'a> {
    let begin = content.begin_pos() + quantifier.start;
    content
        .src
        .range(begin, begin + quantifier.text.chars().count())
}

fn check_pair<'a>(
    cx: &Cx<'a>,
    content: Range<'a>,
    group: Expression<'_>,
    child: Expression<'_>,
) -> Option<()> {
    let (outer, inner) = (mergeable_quantifier(group)?, mergeable_quantifier(child)?);
    let (outer_source, inner_source) = (group.quantifier()?, child.quantifier()?);
    let replacement = if outer == inner { outer } else { "*" };
    let outer_range = quantifier_range(content, outer_source);
    let inner_range = quantifier_range(content, inner_source);
    let message = format!(
        "Replace redundant quantifiers `{}` and `{}` with a single `{replacement}`.",
        inner_source.text, outer_source.text
    );
    let range = inner_range.with_end(outer_range.end_pos());
    cx.add(range, message, |fix| {
        fix.remove(outer_range);
        fix.replace(inner_range, replacement);
    });
    Some(())
}

impl<'a> Cop<'a> for RedundantRegexpQuantifiers {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_interpolation() {
            return;
        }
        let (Some(begin), Some(tree)) = (node.loc_begin(), RegexpTree::of(node)) else {
            return;
        };
        let mut seen: Vec<Expression<'_>> = Vec::new();
        for group in tree.expressions() {
            if seen.iter().any(|other| other.is_same(group))
                || !is_redundant_group(group)
                || mergeable_quantifier(group).is_none()
            {
                continue;
            }
            for child in group.descendants() {
                seen.push(child);
                let class = child.class();
                if !(is_redundant_group(child) || class == Class::Set || class.is_terminal()) {
                    break;
                }
                check_pair(cx, begin.end(), group, child);
            }
        }
    }
}
