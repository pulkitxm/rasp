use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, mentions, only_argument};
use crate::cops::rspec::language::{Language, RUNNERS};
use crate::cops::rspec::scope::{NESTING, outer_example_group, subject_name, top_level_groups};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(SubjectStub),
    ..CopDef::new("RSpec/SubjectStub")
};

struct SubjectStub;

const MATCHERS: &[&str] = &[
    "receive",
    "receive_messages",
    "receive_message_chain",
    "have_received",
];

type Names<'a> = FxHashSet<&'a str>;

#[derive(Default)]
struct Definitions<'a> {
    subjects: FxHashMap<u32, Vec<&'a str>>,
    overrides: FxHashMap<u32, Vec<&'a str>>,
}

fn overridden_name(node: Node<'_>) -> Option<&str> {
    let call = node
        .send_node()
        .filter(|call| node.is(Kind::Block) && is_own(*call, &["let"]))?;
    only_argument(call)
        .filter(|name| name.is(Kind::Sym))?
        .sym(0)
}

impl<'a> Definitions<'a> {
    fn within(language: &Language, root: Node<'a>) -> Self {
        let mut found = Self::default();
        for node in root.descendants().filter(|node| node.is(Kind::Block)) {
            let (names, name) = if let Some(name) = subject_name(language, node) {
                (&mut found.subjects, name)
            } else if let Some(name) = overridden_name(node) {
                (&mut found.overrides, name)
            } else {
                continue;
            };
            if let Some(group) = outer_example_group(language, node) {
                names.entry(group.id()).or_default().push(name);
            }
        }
        found
    }
}

fn is_stub(node: Node<'_>, names: &Names<'_>) -> bool {
    let is_subject = |object: Node<'_>| {
        let name = object.method_name();
        is_own(object, &[name])
            && !object.has_arguments()
            && (name == "subject" || names.contains(name))
    };
    node.is(Kind::Send)
        && node.is_method_in(RUNNERS)
        && node.receiver().is_some_and(|expect| {
            (is_own(expect, &["expect", "allow"]) && only_argument(expect).is_some_and(is_subject))
                || (is_own(expect, &["is_expected"]) && !expect.has_arguments())
        })
        && only_argument(node).is_some_and(|matcher| mentions(matcher, MATCHERS))
}

fn check(cx: &Cx<'_>) {
    let language = Language::of(cx);
    for root in top_level_groups(cx) {
        let definitions = Definitions::within(language, root);
        let mut pending = vec![(root, Rc::new(Names::default()))];
        while let Some((node, mut names)) = pending.pop() {
            if let Some(subjects) = definitions.subjects.get(&node.id()) {
                Rc::make_mut(&mut names).extend(subjects.iter().copied());
            }
            if let Some(overrides) = definitions.overrides.get(&node.id()) {
                Rc::make_mut(&mut names).retain(|name| !overrides.contains(name));
            }
            if is_stub(node, &names) {
                cx.offense(node, "Do not stub methods of the object under test.");
                continue;
            }
            pending.extend(
                node.child_nodes()
                    .rev()
                    .filter(|child| child.is_any(NESTING))
                    .map(|child| (child, Rc::clone(&names))),
            );
        }
    }
}

impl<'a> Cop<'a> for SubjectStub {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
