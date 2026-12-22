use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{Space, with_surrounding_space};
use crate::variables::Variable;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Itblock, Kind::Numblock, Kind::Block],
    autocorrect: true,
    incompatible: &["Style/TrailingCommaInArguments"],
    make: |_| Box::new(MapIntoArray),
    ..CopDef::new("Style/MapIntoArray")
};

struct MapIntoArray;

crate::patterns! {
    EACH_WITH_PUSH = r"[
      ^({begin kwbegin block} ...)
      (any_block (send !{nil? self} :each) _
        (send (lvar _) {:<< :push :append}
          !{splat forwarded-restarg forwarded-args (hash (forwarded-kwrestarg)) block-pass}))
    ]";
    EMPTY_ARRAY = r"(lvasgn _ {
        (array)
        (send (const {nil? cbase} :Array) :[])
        (send (const {nil? cbase} :Array) :new (array)?)
        (send nil? :Array (array))
    })";
    EMPTY_ARRAY_TAP = r"(block (send (array) :tap) (args (arg _)) ...)";
}

fn destination<'a, 'c>(cx: &'c Cx<'a>, push: Node<'a>) -> Option<&'c Variable<'a>> {
    let receiver = push.receiver()?;
    let name = receiver.sym(0)?;
    let variables = cx.variables();
    variables
        .left
        .iter()
        .filter_map(|&scope| variables.scopes[scope].variables.get(name))
        .map(|&index| &variables.all[index])
        .find(|variable| {
            variable
                .references
                .iter()
                .any(|reference| reference.same(receiver))
        })
}

fn empty_array_tap<'a>(destination: &Variable<'a>) -> Option<Node<'a>> {
    destination
        .declaration
        .parent()?
        .parent()
        .filter(|block| EMPTY_ARRAY_TAP.matches(*block))
}

fn closest_assignment<'a>(block: Node<'a>, destination: &Variable<'a>) -> Option<Node<'a>> {
    destination
        .assignments
        .iter()
        .rev()
        .map(|assignment| assignment.node)
        .find(|node| node.end_pos() < block.begin_pos())
}

fn is_used_only_for_mapping<'a>(
    block: Node<'a>,
    destination: &Variable<'a>,
    assignment: Node<'a>,
) -> bool {
    let range = assignment.range().join(block.range());
    let is_inside = |node: &Node<'a>| range.contains(node.range());
    let is_sibling = assignment
        .parent()
        .zip(block.parent())
        .is_some_and(|(parent, other)| parent.same(other));
    let references = destination.references.iter().filter(|node| is_inside(node));
    let assignments = destination
        .assignments
        .iter()
        .filter(|assignment| is_inside(&assignment.node));
    is_sibling && references.count() == 1 && assignments.count() == 1
}

fn is_return_value_used(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        if parent.is_any(&[Kind::Begin, Kind::Kwbegin]) {
            node.right_sibling().is_none() && is_return_value_used(parent)
        } else {
            !parent.is_void_context()
        }
    })
}

fn remove_assignment<'a>(fix: &mut Corrector<'a>, assignment: Node<'a>) {
    let range = with_surrounding_space(assignment, Space::RIGHT);
    fix.remove(with_surrounding_space(range, Space::RIGHT.no_newlines()));
}

fn remove_tap<'a>(fix: &mut Corrector<'a>, block: Node<'a>, tap: Node<'a>) {
    fix.remove(tap.range().with_end(block.begin_pos()));
    if let Some(end) = tap.loc_end() {
        fix.remove(with_surrounding_space(end, Space::LEFT));
    }
}

fn unwrap_pushed_value<'a>(fix: &mut Corrector<'a>, push: Node<'a>) {
    let Some(value) = push.first_argument() else {
        return;
    };
    if value.is(Kind::Hash) && !value.is_braces() {
        fix.wrap(value, "{ ", " }");
    }
    fix.remove(push.range().with_end(value.begin_pos()));
    fix.remove(push.range().with_begin(value.end_pos()));
}

fn assign_result<'a>(fix: &mut Corrector<'a>, block: Node<'a>, name: &str) {
    if let Some(next) = block.right_sibling().node()
        && next.is(Kind::Lvar)
        && next.sym(0) == Some(name)
    {
        fix.remove(with_surrounding_space(next, Space::LEFT));
    }
    fix.insert_before(block, format!("{name} = "));
}

fn mapping_assignment<'a>(block: Node<'a>, destination: &Variable<'a>) -> Option<Node<'a>> {
    if empty_array_tap(destination).is_some_and(|tap| tap.body() == Some(block)) {
        return Some(destination.declaration);
    }
    closest_assignment(block, destination).filter(|assignment| {
        EMPTY_ARRAY.matches(*assignment)
            && is_used_only_for_mapping(block, destination, *assignment)
    })
}

impl<'a> Cop<'a> for MapIntoArray {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(push) = node.body().filter(|_| EACH_WITH_PUSH.matches(node)) else {
            return;
        };
        let Some(destination) = destination(cx, push) else {
            return;
        };
        let Some(assignment) = mapping_assignment(node, destination) else {
            return;
        };
        let method = cx
            .all
            .for_cop("Style/CollectionMethods")
            .map("PreferredMethods")
            .and_then(|methods| methods.get("map"))
            .filter(|method| method.truthy())
            .map_or_else(|| "map".to_owned(), ToString::to_string);
        let message = format!("Use `{method}` instead of `each` to map elements into an array.");
        cx.add(node, message, |fix| {
            if is_return_value_used(node) {
                return;
            }
            if let Some(selector) = node.send_node().and_then(Node::loc_selector) {
                fix.replace(selector, &method);
            }
            match empty_array_tap(destination) {
                Some(tap) => remove_tap(fix, node, tap),
                None => remove_assignment(fix, assignment),
            }
            unwrap_pushed_value(fix, push);
            assign_result(fix, node, destination.name);
        });
    }
}
