use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::add_parentheses;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    min_ruby: 27,
    autocorrect: true,
    incompatible: &["Style/EndlessMethod", "Style/MethodDefParentheses"],
    make: |cx| {
        Box::new(ArgumentsForwarding {
            rest_names: argument_names(cx, "RedundantRestArgumentNames", "*"),
            kwrest_names: argument_names(cx, "RedundantKeywordRestArgumentNames", "**"),
            block_names: argument_names(cx, "RedundantBlockArgumentNames", "&"),
            allows_only_rest: cx
                .config
                .get("AllowOnlyRestArgument")
                .is_none_or(Value::truthy),
            is_block_explicit: cx
                .all
                .for_enabled_cop("Naming/BlockForwarding")
                .str("EnforcedStyle")
                == Some("explicit"),
            parenthesized: Vec::new(),
        })
    },
    ..CopDef::new("Style/ArgumentsForwarding")
};

const REST_MESSAGE: &str = "Use anonymous positional arguments forwarding (`*`).";
const KWREST_MESSAGE: &str = "Use anonymous keyword arguments forwarding (`**`).";
const BLOCK_MESSAGE: &str = "Use anonymous block arguments forwarding (`&`).";

struct ArgumentsForwarding<'a> {
    rest_names: Vec<String>,
    kwrest_names: Vec<String>,
    block_names: Vec<String>,
    allows_only_rest: bool,
    is_block_explicit: bool,
    parenthesized: Vec<Node<'a>>,
}

#[derive(Clone, Copy)]
struct Forwardable<'a> {
    rest: Option<Node<'a>>,
    kwrest: Option<Node<'a>>,
    block: Option<Node<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    AllAnonymous,
    All,
    RestOrKwrest,
}

#[derive(Clone, Copy)]
struct Forwarding<'a> {
    send: Node<'a>,
    class: Class,
    arguments: Forwardable<'a>,
}

struct Definition<'a> {
    node: Node<'a>,
    arguments: Vec<Node<'a>>,
    forwardable: Forwardable<'a>,
    referenced: Vec<&'a str>,
}

fn argument_names(cx: &Cx<'_>, key: &str, prefix: &str) -> Vec<String> {
    let names = cx.config.strings(key);
    let mut names: Vec<_> = names.iter().map(|name| format!("{prefix}{name}")).collect();
    names.push(prefix.to_owned());
    names
}

fn argument_name(argument: Option<Node<'_>>) -> Option<&str> {
    argument?.sym(0)
}

fn referenced_variables(body: Node<'_>) -> Vec<&str> {
    body.descendants()
        .filter(|node| match node.kind() {
            Kind::Lvasgn => true,
            Kind::Lvar => !node
                .parent()
                .is_some_and(|p| p.is_any(&[Kind::Splat, Kind::Kwsplat, Kind::BlockPass])),
            _ => false,
        })
        .filter_map(|node| node.sym(0))
        .collect()
}

fn is_in_block(node: Node<'_>) -> bool {
    node.ancestors().any(Node::is_any_block)
}

fn forwards_variable(node: Node<'_>, kind: Kind, name: &str) -> bool {
    node.is(kind)
        && node
            .node(0)
            .is_some_and(|value| value.is(Kind::Lvar) && value.sym(0) == Some(name))
}

fn forwards_anonymous_arguments(send: Node<'_>) -> bool {
    send.arguments().iter().any(|argument| {
        argument.is(Kind::ForwardedRestarg)
            || (argument.is(Kind::Hash)
                && argument
                    .child_nodes()
                    .any(|n| n.is(Kind::ForwardedKwrestarg)))
    })
}

fn takes_all_anonymous(arguments: &[Node<'_>]) -> bool {
    matches!(
        arguments,
        [.., rest, kwrest, block]
            if rest.is(Kind::Restarg)
                && rest.child_count() == 0
                && kwrest.is(Kind::Kwrestarg)
                && kwrest.child_count() == 0
                && block.is(Kind::Blockarg)
                && block.child(0).is_none()
    )
}

fn passes_all_anonymous(send: Node<'_>) -> bool {
    send.is_call()
        && matches!(
            send.arguments().as_slice(),
            [.., rest, options, block]
                if rest.is(Kind::ForwardedRestarg)
                    && options.is(Kind::Hash)
                    && options.child_count() == 1
                    && options.node(0).is_some_and(|n| n.is(Kind::ForwardedKwrestarg))
                    && block.is(Kind::BlockPass)
                    && block.child(0).is_none()
        )
}

impl<'a> Definition<'a> {
    fn is_referenced(&self, argument: Option<Node<'a>>) -> bool {
        argument_name(argument).is_some_and(|name| self.referenced.contains(&name))
    }

    fn forwarded_name(&self, argument: Option<Node<'a>>) -> Option<&'a str> {
        argument_name(argument).filter(|name| !self.referenced.contains(name))
    }

    fn forwarded(&self, arguments: &[Node<'a>]) -> Forwardable<'a> {
        let Forwardable {
            rest,
            kwrest,
            block,
        } = self.forwardable;
        let find = |accept: &dyn Fn(Node<'a>) -> bool| {
            arguments.iter().copied().find(|argument| accept(*argument))
        };
        let block_name = argument_name(block);
        Forwardable {
            rest: self
                .forwarded_name(rest)
                .and_then(|name| find(&|n| forwards_variable(n, Kind::Splat, name))),
            kwrest: self.forwarded_name(kwrest).and_then(|name| {
                arguments
                    .iter()
                    .filter(|argument| argument.is(Kind::Hash))
                    .flat_map(|hash| hash.child_nodes())
                    .find(|n| forwards_variable(*n, Kind::Kwsplat, name))
            }),
            block: find(&|n| {
                n.is(Kind::BlockPass)
                    && (n.child(0).is_none()
                        || block_name
                            .is_some_and(|name| forwards_variable(n, Kind::BlockPass, name)))
            })
            .filter(|_| !self.is_referenced(block)),
        }
    }

    fn classify(
        &self,
        cx: &Cx<'a>,
        send: Node<'a>,
        allows_only_rest: bool,
    ) -> Option<Forwarding<'a>> {
        let passed = send.arguments();
        let arguments = self.forwarded(&passed);
        if arguments.rest.is_none() && arguments.kwrest.is_none() && arguments.block.is_none() {
            return None;
        }
        let is_anonymous = !is_in_block(send)
            && takes_all_anonymous(&self.arguments)
            && passes_all_anonymous(send);
        let class = if is_anonymous {
            Class::AllAnonymous
        } else if self.can_forward_all(cx, send, &passed, arguments, allows_only_rest) {
            Class::All
        } else {
            Class::RestOrKwrest
        };
        Some(Forwarding {
            send,
            class,
            arguments,
        })
    }

    fn can_forward_all(
        &self,
        cx: &Cx<'a>,
        send: Node<'a>,
        passed: &[Node<'a>],
        forwarded: Forwardable<'a>,
        allows_only_rest: bool,
    ) -> bool {
        let Forwardable {
            rest,
            kwrest,
            block,
        } = self.forwardable;
        let has = |kinds: &[Kind]| self.arguments.iter().any(|argument| argument.is_any(kinds));
        let is_block_forwarded = if block.is_some() {
            forwarded.block.is_some()
        } else {
            !allows_only_rest
        };
        let has_more_options = forwarded.kwrest.is_some_and(|splat| {
            splat
                .parent()
                .is_some_and(|options| options.child_count() != 1)
        });
        if [rest, kwrest, block]
            .into_iter()
            .any(|a| self.is_referenced(a))
            || (cx.ruby <= 30 && has(&[Kind::Optarg]))
            || (cx.ruby >= 32 && (forwarded.rest.is_none() || forwarded.kwrest.is_none()))
            || send.is_block_literal()
            || !is_block_forwarded
            || has(&[Kind::Kwarg, Kind::Kwoptarg])
            || has_more_options
        {
            return false;
        }
        let count = [rest, kwrest, block].iter().flatten().count();
        let is_missing = (argument_name(rest).is_some() && forwarded.rest.is_none())
            || (argument_name(kwrest).is_some() && forwarded.kwrest.is_none());
        (!is_missing && self.arguments.len() == count && passed.len() == count)
            || (cx.ruby >= 30 && !has_argument_after_splat(passed, forwarded.rest))
    }
}

fn has_argument_after_splat(passed: &[Node<'_>], splat: Option<Node<'_>>) -> bool {
    splat
        .and_then(|splat| passed.iter().position(|argument| *argument == splat))
        .and_then(|index| passed.get(index + 1))
        .is_some_and(|next| !next.is_any(&[Kind::Hash, Kind::BlockPass]))
}

fn can_be_anonymous(cx: &Cx<'_>, node: Option<Node<'_>>) -> bool {
    node.is_some_and(|node| cx.ruby >= 34 || !is_in_block(node))
}

impl<'a> ArgumentsForwarding<'a> {
    fn forwardable(&self, arguments: &[Node<'a>]) -> Forwardable<'a> {
        let find = |kind: Kind, names: &[String]| {
            arguments
                .iter()
                .copied()
                .find(|argument| argument.is(kind))
                .filter(|argument| names.iter().any(|name| name == argument.source()))
        };
        Forwardable {
            rest: find(Kind::Restarg, &self.rest_names),
            kwrest: find(Kind::Kwrestarg, &self.kwrest_names),
            block: find(Kind::Blockarg, &self.block_names),
        }
    }

    fn add_missing_parentheses(&mut self, fix: &mut Corrector<'a>, node: Node<'a>) {
        let is_operator_or_setter = node.is_call()
            && (node.is_setter_method() || (node.is_operator_method() && node.loc_dot().is_none()));
        if node.is_parenthesized()
            || is_operator_or_setter
            || self.parenthesized.iter().any(|done| done.same(node))
        {
            return;
        }
        self.parenthesized.push(node);
        add_parentheses(node, fix);
    }

    fn forward_all(
        &mut self,
        cx: &Cx<'a>,
        holder: Node<'a>,
        first: Option<Node<'a>>,
        last: Option<Node<'a>>,
    ) {
        let Some((first, last)) = first.zip(last) else {
            cx.abort();
            return;
        };
        let range = first.range().with_end(last.end_pos());
        cx.add(
            range,
            "Use shorthand syntax `...` for arguments forwarding.",
            |fix| {
                self.add_missing_parentheses(fix, holder);
                fix.replace(range, "...");
            },
        );
    }

    fn make_anonymous(
        &mut self,
        cx: &Cx<'a>,
        argument: Node<'a>,
        (message, text): (&str, &str),
        holder: Option<Node<'a>>,
    ) {
        cx.add(argument, message, |fix| {
            if let Some(holder) = holder {
                self.add_missing_parentheses(fix, holder);
            }
            fix.replace(argument, text);
        });
    }

    fn make_block_anonymous(
        &mut self,
        cx: &Cx<'a>,
        block: Option<Node<'a>>,
        holder: Option<Node<'a>>,
    ) {
        let block = block.filter(|block| block.source() != "&");
        if let Some(block) = block.filter(|_| cx.ruby > 30 && !self.is_block_explicit) {
            self.make_anonymous(cx, block, (BLOCK_MESSAGE, "&"), holder);
        }
    }

    fn add_forward_all(
        &mut self,
        cx: &Cx<'a>,
        definition: &Definition<'a>,
        forwardings: &[Forwarding<'a>],
    ) {
        let list = definition.node.args_node();
        for forwarding in forwardings {
            let Forwarding {
                send, arguments, ..
            } = *forwarding;
            let named = arguments.rest.or(arguments.kwrest);
            if named.is_none() && forwarding.class != Class::AllAnonymous {
                if can_be_anonymous(cx, arguments.block) {
                    self.make_block_anonymous(cx, definition.forwardable.block, list);
                    self.make_block_anonymous(cx, arguments.block, Some(send));
                }
                return;
            }
            let anonymous = || {
                let mut passed = send.arguments().into_iter().rev();
                passed.find(|argument| argument.is(Kind::ForwardedRestarg))
            };
            self.forward_all(cx, send, named.or_else(anonymous), send.last_argument());
        }
        let forwardable = definition.forwardable;
        if let Some(list) = list {
            self.forward_all(
                cx,
                list,
                forwardable.rest.or(forwardable.kwrest),
                definition.arguments.last().copied(),
            );
        }
    }

    fn add_anonymous(
        &mut self,
        cx: &Cx<'a>,
        definition: &Definition<'a>,
        forwardings: &[Forwarding<'a>],
    ) {
        if !cx.config.truthy("UseAnonymousForwarding")
            || (cx.ruby < 34 && forwardings.iter().any(|f| is_in_block(f.send)))
        {
            return;
        }
        let list = definition.node.args_node();
        let declared = definition.forwardable;
        for Forwarding {
            send, arguments, ..
        } in forwardings
        {
            let send = Some(*send);
            for (node, holder) in [(declared.rest, list), (arguments.rest, send)] {
                if let Some(node) = node.filter(|_| can_be_anonymous(cx, arguments.rest)) {
                    self.make_anonymous(cx, node, (REST_MESSAGE, "*"), holder);
                }
            }
            let unless_rest =
                |holder: Option<Node<'a>>| holder.filter(|_| arguments.rest.is_none());
            for (node, holder) in [(declared.kwrest, list), (arguments.kwrest, send)] {
                if let Some(node) = node.filter(|_| can_be_anonymous(cx, arguments.kwrest)) {
                    self.make_anonymous(cx, node, (KWREST_MESSAGE, "**"), unless_rest(holder));
                }
            }
            if can_be_anonymous(cx, arguments.block) {
                self.make_block_anonymous(cx, declared.block, unless_rest(list));
                self.make_block_anonymous(cx, arguments.block, unless_rest(send));
            }
        }
    }
}

impl<'a> Cop<'a> for ArgumentsForwarding<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(body) = node.body() else {
            return;
        };
        let arguments = node.arguments();
        let forwardable = self.forwardable(&arguments);
        if forwardable.rest.is_none() && forwardable.kwrest.is_none() && forwardable.block.is_none()
        {
            return;
        }
        let definition = Definition {
            node,
            arguments,
            forwardable,
            referenced: referenced_variables(body),
        };
        let sends: Vec<_> = node
            .descendants()
            .filter(|n| n.is_call() || n.is_any(&[Kind::Super, Kind::Yield]))
            .collect();
        let forwardings: Vec<_> = sends
            .iter()
            .filter_map(|send| definition.classify(cx, *send, self.allows_only_rest))
            .collect();
        if forwardings.is_empty() {
            return;
        }
        let is_all = forwardings.iter().all(|f| f.class != Class::RestOrKwrest);
        let is_anonymous_elsewhere = || {
            sends.iter().any(|send| {
                !forwardings.iter().any(|f| f.send.same(*send))
                    && forwards_anonymous_arguments(*send)
            })
        };
        if is_all && !is_anonymous_elsewhere() {
            self.add_forward_all(cx, &definition, &forwardings);
        } else if cx.ruby >= 32 {
            self.add_anonymous(cx, &definition, &forwardings);
        }
    }
}
