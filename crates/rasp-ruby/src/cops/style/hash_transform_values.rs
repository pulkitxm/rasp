use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::hash_transform_method::{HashTransform, Transformation};
use crate::kind::Kind;
use crate::pattern::Capture;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::Block],
    methods: &["[]", "to_h"],
    min_ruby: 24,
    autocorrect: true,
    make: |_| Box::new(HashTransformValues),
    ..CopDef::new("Style/HashTransformValues")
};

crate::patterns! {
    EACH_WITH_OBJECT = r"(block
    (call #hash_receiver? :each_with_object (hash))
    (args
      (mlhs
        (arg _key)
        (arg $_))
      (arg _memo))
    (call (lvar _memo) :[]= $(lvar _key) $!`_memo))";
    HASH_BRACKETS_MAP = r"(send
    (const {nil? cbase} :Hash)
    :[]
    (block
      (call #hash_receiver? {:map :collect})
      (args
        (arg _key)
        (arg $_))
      (array $(lvar _key) $_)))";
    MAP_TO_H = r"(call
    (block
      (call #hash_receiver? {:map :collect})
      (args
        (arg _key)
        (arg $_))
      (array $(lvar _key) $_))
    :to_h)";
    TO_H = r"(block
    (call #hash_receiver? :to_h)
    (args
      (arg _key)
      (arg $_))
    (array $(lvar _key) $_))";
}

fn captures<'a>(found: &[Capture<'a>]) -> Option<Transformation<'a>> {
    Some(Transformation {
        argument: found.first()?.sym(),
        body: found.get(2)?.node()?,
        unchanged: found.get(1)?.node()?,
    })
}

static TRANSFORM: std::sync::LazyLock<HashTransform> = std::sync::LazyLock::new(|| HashTransform {
    method: "transform_values",
    each_with_object: &EACH_WITH_OBJECT,
    hash_brackets_map: &HASH_BRACKETS_MAP,
    map_to_h: &MAP_TO_H,
    to_h: &TO_H,
    captures,
});

struct HashTransformValues;

impl<'a> Cop<'a> for HashTransformValues {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        TRANSFORM.check(cx, node);
    }
}
