use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::hash_transform_method::{HashTransform, Transformation};
use crate::kind::Kind;
use crate::pattern::Capture;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::Block],
    methods: &["[]", "to_h"],
    min_ruby: 25,
    autocorrect: true,
    make: |_| Box::new(HashTransformKeys),
    ..CopDef::new("Style/HashTransformKeys")
};

crate::patterns! {
    EACH_WITH_OBJECT = r"(block
    (call #hash_receiver? :each_with_object (hash))
    (args
      (mlhs
        (arg $_)
        (arg _val))
      (arg _memo))
    (call (lvar _memo) :[]= $!`_memo $(lvar _val)))";
    HASH_BRACKETS_MAP = r"(send
    (const {nil? cbase} :Hash)
    :[]
    (block
      (call #hash_receiver? {:map :collect})
      (args
        (arg $_)
        (arg _val))
      (array $_ $(lvar _val))))";
    MAP_TO_H = r"(call
    (block
      (call #hash_receiver? {:map :collect})
      (args
        (arg $_)
        (arg _val))
      (array $_ $(lvar _val)))
    :to_h)";
    TO_H = r"(block
    (call #hash_receiver? :to_h)
    (args
      (arg $_)
      (arg _val))
    (array $_ $(lvar _val)))";
}

fn captures<'a>(found: &[Capture<'a>]) -> Option<Transformation<'a>> {
    Some(Transformation {
        argument: found.first()?.sym(),
        body: found.get(1)?.node()?,
        unchanged: found.get(2)?.node()?,
    })
}

static TRANSFORM: std::sync::LazyLock<HashTransform> = std::sync::LazyLock::new(|| HashTransform {
    method: "transform_keys",
    each_with_object: &EACH_WITH_OBJECT,
    hash_brackets_map: &HASH_BRACKETS_MAP,
    map_to_h: &MAP_TO_H,
    to_h: &TO_H,
    captures,
});

struct HashTransformKeys;

impl<'a> Cop<'a> for HashTransformKeys {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        TRANSFORM.check(cx, node);
    }
}
