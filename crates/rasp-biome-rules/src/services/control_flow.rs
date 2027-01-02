use biome_analyze::{
    AddVisitor, FromServices, Phase, Phases, QueryMatch, Queryable, RuleKey, RuleMetadata,
    ServiceBag, ServicesDiagnostic, Visitor, VisitorContext,
};
use biome_js_control_flow::control_flow_model;
use biome_js_syntax::{AnyJsRoot, JsLanguage, JsSyntaxNode, TextRange};
use biome_rowan::{AstNode, SyntaxKindSet, WalkEvent};

pub(crate) use biome_js_control_flow::AnyJsControlFlowRoot;
pub use biome_js_control_flow::JsControlFlowGraph;

pub struct ControlFlowGraph {
    pub graph: JsControlFlowGraph,
}

pub struct ControlFlowServices;

impl FromServices for ControlFlowServices {
    fn from_services(
        _: &RuleKey,
        _: &RuleMetadata,
        _: &ServiceBag,
    ) -> Result<Self, ServicesDiagnostic> {
        Ok(Self)
    }
}

impl Phase for ControlFlowServices {
    fn phase() -> Phases {
        Phases::Semantic
    }
}

impl QueryMatch for ControlFlowGraph {
    fn text_range(&self) -> TextRange {
        self.graph.node.text_trimmed_range()
    }
}

impl Queryable for ControlFlowGraph {
    type Input = Self;
    type Output = JsControlFlowGraph;

    type Language = JsLanguage;
    type Services = ControlFlowServices;

    fn build_visitor(analyzer: &mut impl AddVisitor<JsLanguage>, _: &AnyJsRoot) {
        analyzer.add_visitor(Phases::Semantic, || ControlFlowGraphVisitor);
    }

    fn unwrap_match(_: &ServiceBag, query: &Self) -> Self::Output {
        query.graph.clone()
    }
}

struct ControlFlowGraphVisitor;

impl Visitor for ControlFlowGraphVisitor {
    type Language = JsLanguage;

    fn visit(&mut self, event: &WalkEvent<JsSyntaxNode>, mut ctx: VisitorContext<JsLanguage>) {
        let WalkEvent::Enter(node) = event else {
            return;
        };
        if node.parent().is_some() {
            return;
        }
        for graph in control_flow_model(ctx.root).graphs() {
            ctx.match_query(ControlFlowGraph { graph });
        }
    }

    fn visited_kinds(
        &self,
        _: Option<SyntaxKindSet<JsLanguage>>,
    ) -> Option<SyntaxKindSet<JsLanguage>> {
        Some(AnyJsRoot::KIND_SET)
    }
}
