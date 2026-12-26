use super::assertion::{assignment_or_self, is_assigned, is_correcting, is_statement_correctable};
use super::lost_comments::has_comment_inside;
use super::rbs_type::rbs_types;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["new"],
    autocorrect: true,
    make: |_| Box::new(ForbidTCollectionInstantiation),
    ..CopDef::new("Sorbet/ForbidTCollectionInstantiation")
};

crate::patterns! {
    COLLECTION = r"(const (const {nil? cbase} :T) {:Array :Hash :Set :Range :Enumerator})";
    ENUMERATOR = r"(const (const (const {nil? cbase} :T) :Enumerator) {:Lazy :Chain})";
}

const MESSAGE: &str = "Instantiate Ruby collections directly instead of Sorbet collection types.";

struct ForbidTCollectionInstantiation;

struct Instantiation<'a> {
    call: Node<'a>,
    receiver: Node<'a>,
    collection: Node<'a>,
}

fn instantiation(call: Node<'_>) -> Option<Instantiation<'_>> {
    let receiver = call.receiver()?;
    let is_applied = receiver.is(Kind::Send) && receiver.is_method("[]");
    let collection = if is_applied {
        receiver.receiver()?
    } else {
        receiver
    };
    let is_collection = COLLECTION.matches(collection) || ENUMERATOR.matches(collection);
    is_collection.then_some(Instantiation {
        call,
        receiver,
        collection,
    })
}

impl<'a> Instantiation<'a> {
    fn ruby_class(&self) -> String {
        let source = self.collection.source();
        let is_absolute = source.starts_with("::");
        let path: String = source.split_whitespace().collect();
        let name = path.trim_start_matches("::").trim_start_matches("T::");
        format!("{}{name}", if is_absolute { "::" } else { "" })
    }

    fn whole(&self) -> Node<'a> {
        let mut whole = self.call.block_node().unwrap_or(self.call);
        while let Some(parent) = whole.parent()
            && parent.is(Kind::Begin)
            && parent.child_count() == 1
        {
            whole = parent;
        }
        whole
    }

    fn annotation(&self) -> Option<String> {
        let kinds = rbs_types(&self.receiver.arguments(), ", ")?;
        Some(format!("{}[{kinds}]", self.ruby_class()))
    }

    fn literal(&self, cx: &Cx<'a>) -> Option<&'static str> {
        let call = self.call;
        if call.has_arguments() || call.is_block_literal() || has_comment_inside(cx, call) {
            return None;
        }
        match self.collection.short_name() {
            "Array" => Some("[]"),
            "Hash" if starts_statement_or_argument(call) => Some("({})"),
            "Hash" => Some("{}"),
            _ => None,
        }
    }

    fn correct(&self, cx: &Cx<'a>, fix: &mut Corrector<'a>) {
        let whole = self.whole();
        let is_annotated = self.receiver.is(Kind::Send) && is_assigned(whole);
        if has_comment_inside(cx, self.receiver) {
            return;
        }
        if is_annotated {
            let statement = assignment_or_self(whole);
            let annotation = self.annotation();
            let is_correctable = is_statement_correctable(cx, whole, statement);
            let Some(annotation) = annotation.filter(|_| is_correctable) else {
                return;
            };
            fix.insert_after(whole, format!(" #: {annotation}"));
        }
        if let Some(literal) = self.literal(cx) {
            fix.replace(self.call, literal);
        } else {
            fix.replace(self.receiver, self.ruby_class());
        }
    }
}

fn starts_statement_or_argument(call: Node<'_>) -> bool {
    let first = std::iter::successors(Some(call), |node| {
        node.parent()
            .filter(|parent| parent.begin_pos() == call.begin_pos())
    });
    let outermost = first.last().and_then(Node::parent);
    let takes_arguments =
        |parent: Node<'_>| parent.is_call() || parent.is_any(&[Kind::Super, Kind::Yield]);
    outermost.is_some_and(|parent| takes_arguments(parent) && parent.loc_begin().is_none())
}

impl<'a> Cop<'a> for ForbidTCollectionInstantiation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(found) = instantiation(node) {
            cx.add(found.receiver, MESSAGE, |fix| {
                if is_correcting(cx) {
                    found.correct(cx, fix);
                }
            });
        }
    }
}
