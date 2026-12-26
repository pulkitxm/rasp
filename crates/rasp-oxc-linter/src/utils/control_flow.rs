use rustc_hash::FxHashMap;

use crate::{AstNode, context::LintContext};
use oxc_ast::AstKind;
use oxc_cfg::{
    BlockNodeId, ControlFlowGraph, EdgeType, ErrorEdgeKind, EvalConstConditionResult, Instruction,
    InstructionKind, ReturnInstructionKind,
    graph::{
        Direction,
        visit::{Control, DfsEvent, EdgeRef, set_depth_first_search},
    },
};

/// Whether every code path inside the given function definitely reaches a
/// `return` (or `throw`) before falling off the end.
///
/// When `treat_undefined_as_unspecified` is `true`, a bare `return;`
/// (which implicitly returns `undefined`) is treated as a missing return.
///
/// `node` should be a `Function` or `ArrowFunctionExpression` (block-body).
/// Concise-body arrows (`() => expr`) always return, so callers can short-
/// circuit before invoking this.
pub fn definitely_returns_in_all_codepaths(
    node: &AstNode<'_>,
    ctx: &LintContext<'_>,
    treat_undefined_as_unspecified: bool,
) -> bool {
    let cfg = ctx.cfg();
    let graph = cfg.graph();

    let output =
        set_depth_first_search(graph, Some(ctx.nodes().cfg_id(node.id())), |event| match event {
            DfsEvent::TreeEdge(a, b) => {
                if graph.edges_connecting(a, b).any(|e| {
                    matches!(
                        e.weight(),
                        EdgeType::Normal
                            | EdgeType::Jump
                            | EdgeType::Error(ErrorEdgeKind::Explicit)
                    )
                }) {
                    Control::Continue
                } else {
                    Control::Prune
                }
            }
            DfsEvent::Discover(basic_block_id, _) => {
                let return_instruction =
                    cfg.basic_block(basic_block_id).instructions().iter().find(|it| {
                        match it.kind {
                            InstructionKind::Return(_) | InstructionKind::Throw => true,
                            InstructionKind::ImplicitReturn
                            | InstructionKind::Break(_)
                            | InstructionKind::Continue(_)
                            | InstructionKind::Iteration(_)
                            | InstructionKind::Unreachable
                            | InstructionKind::Condition
                            | InstructionKind::Statement => false,
                        }
                    });

                let does_return = return_instruction.is_some_and(|ret| {
                    !matches!(
                        ret.kind,
                        InstructionKind::Return(ReturnInstructionKind::ImplicitUndefined)
                            if treat_undefined_as_unspecified
                    )
                });

                if graph.edges_directed(basic_block_id, Direction::Outgoing).any(|e| {
                    matches!(
                        e.weight(),
                        EdgeType::Jump
                            | EdgeType::Normal
                            | EdgeType::Backedge
                            | EdgeType::Error(ErrorEdgeKind::Explicit)
                    )
                }) {
                    Control::Continue
                } else if does_return {
                    Control::Prune
                } else {
                    Control::Break(())
                }
            }
            _ => Control::Continue,
        });

    output.break_value().is_none()
}

struct IncomingEdges {
    /// An edge keeps the block reachable, wherever the edge comes from.
    always_reachable: bool,
    /// The number of normal and jump edges that come from reachable blocks.
    from_reachable: usize,
}

impl IncomingEdges {
    fn new(cfg: &ControlFlowGraph, node: BlockNodeId, unreachable: &[bool]) -> Self {
        let mut edges = Self { always_reachable: false, from_reachable: 0 };
        for edge in cfg.graph().edges_directed(node, Direction::Incoming) {
            match edge.weight() {
                EdgeType::NewFunction
                | EdgeType::Finalize
                | EdgeType::Error(ErrorEdgeKind::Explicit) => edges.always_reachable = true,
                EdgeType::Normal | EdgeType::Jump => {
                    if !unreachable[edge.source().index()] {
                        edges.from_reachable += 1;
                    }
                    edges.always_reachable |= matches!(edge.weight(), EdgeType::Jump)
                        && cfg.basic_block(edge.source()).instructions().iter().any(
                            |instruction| matches!(instruction.kind, InstructionKind::Break(_)),
                        );
                }
                _ => {}
            }
        }
        edges
    }
}

pub fn effective_unreachable_blocks(ctx: &LintContext<'_>) -> Vec<bool> {
    let nodes = ctx.nodes();
    let cfg = ctx.cfg();
    let graph = cfg.graph();
    let mut unreachable = vec![true; cfg.basic_blocks.len()];
    let mut infinite_loops = Vec::new();

    for node in graph.node_indices() {
        let is_unreachable = cfg.basic_block(node).is_unreachable();
        unreachable[node.index()] = is_unreachable;

        if !is_unreachable
            && let Some(loop_) = cfg.is_infinite_loop_start(node, |instruction| match instruction {
                Instruction { kind: InstructionKind::Condition, node_id: Some(id) } => {
                    match nodes.kind(*id) {
                        AstKind::BooleanLiteral(lit) => EvalConstConditionResult::Eval(lit.value),
                        _ => EvalConstConditionResult::Fail,
                    }
                }
                _ => EvalConstConditionResult::NotFound,
            })
        {
            infinite_loops.push(loop_);
        }
    }

    if infinite_loops.is_empty() {
        return unreachable;
    }

    // Many blocks can lead to one block, for example to the end of a function.
    // Its incoming edges are counted once and not looked at for every loop.
    let mut incoming: Vec<_> =
        graph.node_indices().map(|node| IncomingEdges::new(cfg, node, &unreachable)).collect();

    for loop_ in infinite_loops {
        // The edges from the loop start itself do not keep a block reachable.
        let mut from_loop_start: FxHashMap<BlockNodeId, usize> = FxHashMap::default();
        for edge in graph.edges_directed(loop_.1, Direction::Outgoing) {
            if matches!(edge.weight(), EdgeType::Normal | EdgeType::Jump) {
                *from_loop_start.entry(edge.target()).or_default() += 1;
            }
        }

        let starts: Vec<_> = graph
            .edges_directed(loop_.1, Direction::Outgoing)
            .filter(|edge| matches!(edge.weight(), EdgeType::Normal))
            .map(|edge| edge.target())
            .collect();

        let _: Control<()> = set_depth_first_search(graph, starts, |event| match event {
            DfsEvent::Discover(node, _) => {
                let from_loop_start = if unreachable[loop_.1.index()] {
                    0
                } else {
                    from_loop_start.get(&node).copied().unwrap_or_default()
                };
                let edges = &incoming[node.index()];
                if edges.always_reachable || edges.from_reachable > from_loop_start {
                    Control::Prune
                } else {
                    if !unreachable[node.index()] {
                        unreachable[node.index()] = true;
                        for edge in graph.edges_directed(node, Direction::Outgoing) {
                            if matches!(edge.weight(), EdgeType::Normal | EdgeType::Jump) {
                                incoming[edge.target().index()].from_reachable -= 1;
                            }
                        }
                    }
                    Control::Continue
                }
            }
            _ => Control::Continue,
        });
    }

    unreachable
}
