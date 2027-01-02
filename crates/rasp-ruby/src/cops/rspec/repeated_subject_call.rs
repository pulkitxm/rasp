use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::{NESTING, outer_example_group, subject_name, top_level_groups};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(RepeatedSubjectCall),
    ..CopDef::new("RSpec/RepeatedSubjectCall")
};

struct RepeatedSubjectCall;

type Names<'a> = FxHashSet<&'a str>;

fn subjects_by_group<'a>(language: &Language, root: Node<'a>) -> FxHashMap<u32, Vec<&'a str>> {
    let mut subjects: FxHashMap<u32, Vec<&str>> = FxHashMap::default();
    for node in root.descendants() {
        if let Some(name) = subject_name(language, node)
            && let Some(group) = outer_example_group(language, node)
        {
            subjects.entry(group.id()).or_default().push(name);
        }
    }
    subjects
}

fn check_example<'a>(cx: &Cx<'a>, example: Node<'a>, names: &Names<'a>) -> Option<()> {
    let mut used = FxHashSet::default();
    for call in example.body()?.each_node() {
        let name = call.method_name();
        let is_subject = is_own(call, &[name])
            && !call.has_arguments()
            && (name == "subject" || names.contains(name));
        if !is_subject || used.insert(name) {
            continue;
        }
        if call.is_chained() || call.parent().is_some_and(|parent| parent.is(Kind::Send)) {
            continue;
        }
        let expect = call
            .ancestors()
            .find(|outer| outer.is(Kind::Block) && outer.is_method("expect"));
        if let Some(expect) = expect {
            cx.offense(
                expect,
                "Calls to subject are memoized, this block is misleading",
            );
        }
    }
    Some(())
}

fn check(cx: &Cx<'_>) {
    let language = Language::of(cx);
    for root in top_level_groups(cx) {
        let subjects = subjects_by_group(language, root);
        let mut pending = vec![(root, Rc::new(Names::default()))];
        while let Some((node, mut names)) = pending.pop() {
            if let Some(own) = subjects.get(&node.id()) {
                Rc::make_mut(&mut names).extend(own.iter().copied());
            }
            if language.is_example(node) {
                check_example(cx, node, &names);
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

impl<'a> Cop<'a> for RepeatedSubjectCall {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
