use crate::config::{CodeStyle, Config, IndentConfig, MAX_LINE_LENGTH_OFF};
use crate::engine::{Emitter, Rule};
use crate::ext::{Crash, Flow, OrCrash};
use crate::kind::{
    ANNOTATED_EXPRESSION, ANNOTATION, ANNOTATION_ENTRY, BLOCK, BLOCK_COMMENT,
    CONTEXT_PARAMETER_LIST, EOL_COMMENT, EQ, FUN, Kind, KindSet, LBRACE, LPAR, MODIFIER_LIST,
    OPEN_QUOTE, RPAR, VALUE_PARAMETER, VALUE_PARAMETER_LIST, WHITE_SPACE,
};
use crate::tree::{Node, Tree, utf16_len};

const MINIMUM_PARAMETERS: &str =
    "ktlint_function_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than";
const BODY_WRAPPING: &str = "ktlint_function_signature_body_expression_wrapping";

#[derive(Clone, Copy, PartialEq, Eq)]
enum BodyWrapping {
    Default,
    Multiline,
    Always,
}

#[derive(Default)]
pub struct FunctionSignatureRule {
    settings: Option<Settings>,
}

struct Settings {
    official: bool,
    indent: IndentConfig,
    max_line_length: usize,
    minimum_parameters: usize,
    body_wrapping: BodyWrapping,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Layout {
    SingleLine,
    MultilineExact,
    MultilineAnyIndent,
}

enum Action {
    Remove(Node),
    Before(Node, String),
    After(Node, String),
}

pub(super) struct Edit {
    offset: usize,
    message: &'static str,
    action: Action,
    added: usize,
    removed: usize,
}

impl Edit {
    pub(super) const fn remove(
        node: Node,
        offset: usize,
        message: &'static str,
        removed: usize,
    ) -> Self {
        Self {
            offset,
            message,
            action: Action::Remove(node),
            added: 0,
            removed,
        }
    }

    pub(super) fn apply(self, tree: &mut Tree, emitter: &mut Emitter) {
        if !emitter.emit(self.offset, self.message) {
            return;
        }
        match self.action {
            Action::Remove(node) => tree.remove(node),
            Action::Before(node, text) => tree.upsert_white_space_before(node, &text),
            Action::After(node, text) => tree.upsert_white_space_after(node, &text),
        }
    }

    pub(super) fn corrected_length(length: usize, edits: &[Self]) -> usize {
        let added: usize = edits.iter().map(|edit| edit.added).sum();
        let removed: usize = edits.iter().map(|edit| edit.removed).sum();
        (length + added).saturating_sub(removed)
    }
}

pub(super) fn minimum_count(
    config: &Config,
    name: &str,
    official: usize,
    other: usize,
) -> Option<usize> {
    let Some(value) = config.property(name) else {
        let unset = config.has(name);
        return Some(if unset {
            usize::MAX
        } else if config.code_style == CodeStyle::KtlintOfficial {
            official
        } else {
            other
        });
    };
    value
        .parse::<i32>()
        .ok()
        .and_then(|value| usize::try_from(value).ok())
        .filter(|value| *value > 0)
}

pub(super) fn child_indent(tree: &Tree, indent: &IndentConfig, node: Node) -> String {
    tree.indent(node) + &indent.indent
}

pub(super) fn indent_length(tree: &Tree, node: Node) -> usize {
    utf16_len(&tree.indent_without_newline(node))
}

pub(super) fn leaves_between(
    tree: &Tree,
    top: Node,
    start: Option<Node>,
    ends: &[Option<Node>],
) -> Vec<Node> {
    let mut leaves = tree
        .descendants(top)
        .filter(|node| tree.is_leaf(*node))
        .skip_while(|leaf| Some(*leaf) != start);
    let mut nodes: Vec<Node> = leaves.next().into_iter().collect();
    for leaf in leaves {
        nodes.push(leaf);
        if ends.contains(&Some(leaf)) {
            break;
        }
    }
    nodes
}

pub(super) fn total_length(tree: &Tree, nodes: &[Node]) -> usize {
    nodes.iter().map(|node| tree.len(*node)).sum()
}

pub(super) fn parameters(tree: &Tree, list: Node) -> impl Iterator<Item = Node> + Clone + '_ {
    tree.children(list)
        .filter(|child| tree.kind(*child) == VALUE_PARAMETER)
}

pub(super) fn has_annotated_parameter(tree: &Tree, list: Node) -> bool {
    parameters(tree, list).any(|parameter| tree.has_modifier(parameter, ANNOTATION_ENTRY))
}

pub(super) fn has_multiline_parameter(tree: &Tree, list: Node) -> bool {
    parameters(tree, list).any(|parameter| tree.text_contains(parameter, '\n'))
}

fn needs_line_break(
    tree: &Tree,
    space: Option<Node>,
    expected: &str,
    layout: Layout,
) -> Option<bool> {
    match layout {
        Layout::SingleLine => None,
        Layout::MultilineExact => Some(space.is_none_or(|space| tree.leaf_text(space) != expected)),
        Layout::MultilineAnyIndent => Some(tree.is_white_space_without_newline_or_null(space)),
    }
}

pub(super) struct ParameterList<'a> {
    pub(super) owner: Node,
    pub(super) list: Node,
    pub(super) indent: &'a IndentConfig,
    pub(super) layout: Layout,
}

impl ParameterList<'_> {
    pub(super) fn edits(&self, tree: &Tree) -> Flow<Vec<Edit>> {
        let child_indent = child_indent(tree, self.indent, self.owner);
        let mut edits = Vec::new();
        for (index, parameter) in parameters(tree, self.list).enumerate() {
            edits.extend(if index == 0 {
                self.first(tree, parameter, &child_indent)?
            } else {
                self.following(tree, parameter, &child_indent)?
            });
        }
        edits.extend(self.closing(tree)?);
        Ok(edits)
    }

    fn first(&self, tree: &Tree, parameter: Node, expected: &str) -> Flow<Option<Edit>> {
        let child = tree.first(parameter).or_crash()?;
        let space = tree
            .prev_leaf(child)
            .filter(|leaf| tree.is_white_space(*leaf));
        match needs_line_break(tree, space, expected, self.layout) {
            Some(false) => Ok(None),
            Some(true) => Ok(Some(Edit {
                offset: tree.start(parameter),
                message: "Newline expected after opening parenthesis",
                action: Action::After(tree.first(self.list).or_crash()?, expected.to_owned()),
                added: 0,
                removed: 0,
            })),
            None => Ok(space.map(|space| {
                Edit::remove(
                    space,
                    tree.start(child),
                    "No whitespace expected between opening parenthesis and first parameter name",
                    tree.len(space),
                )
            })),
        }
    }

    fn following(&self, tree: &Tree, parameter: Node, expected: &str) -> Flow<Option<Edit>> {
        let child = tree.first(parameter).or_crash()?;
        let space = tree
            .prev_leaf(child)
            .filter(|leaf| tree.is_white_space(*leaf));
        match needs_line_break(tree, space, expected, self.layout) {
            Some(true)
                if self.layout == Layout::MultilineAnyIndent
                    || tree.has_no_max_line_length_suppression(parameter) =>
            {
                Ok(Some(Edit {
                    offset: tree.start(parameter),
                    message: "Parameter should start on a newline",
                    action: Action::Before(child, expected.to_owned()),
                    added: 0,
                    removed: 0,
                }))
            }
            None if space.is_none_or(|space| tree.leaf_text(space) != " ") => Ok(Some(Edit {
                offset: tree.start(child),
                message: "Single whitespace expected before parameter",
                action: Action::Before(child, " ".to_owned()),
                added: 1,
                removed: space.map_or(0, |space| tree.len(space)),
            })),
            _ => Ok(None),
        }
    }

    fn closing(&self, tree: &Tree) -> Flow<Option<Edit>> {
        let closing = tree.find_child(self.list, RPAR);
        let space = closing
            .and_then(|closing| tree.prev(closing))
            .filter(|sibling| tree.is_white_space(*sibling));
        let indent = tree.indent(self.owner);
        match needs_line_break(tree, space, &indent, self.layout) {
            Some(false) => Ok(None),
            Some(true) => {
                let closing = closing.or_crash()?;
                Ok(Some(Edit {
                    offset: tree.start(closing),
                    message: "Newline expected before closing parenthesis",
                    action: Action::Before(closing, indent),
                    added: 0,
                    removed: 0,
                }))
            }
            None => Ok(space
                .filter(|space| tree.is_kind(tree.next_leaf(*space), RPAR))
                .map(|space| {
                    Edit::remove(
                        space,
                        tree.start(space),
                        "No whitespace expected between last parameter and closing parenthesis",
                        tree.len(space),
                    )
                })),
        }
    }
}

struct Body {
    space: Option<Node>,
    nodes: Vec<Node>,
    first_line: usize,
    multiline: bool,
}

impl Body {
    fn new(tree: &Tree, function: Node, start: Node) -> Self {
        let mut nodes = leaves_between(tree, function, Some(start), &[]);
        let space = nodes
            .first()
            .copied()
            .filter(|node| tree.is_white_space(*node));
        let spaces = nodes
            .iter()
            .take_while(|node| tree.is_white_space(**node))
            .count();
        nodes.drain(..spaces);
        let mut first_line = 0;
        let mut multiline = false;
        for node in &nodes {
            let text = tree.leaf_text(*node);
            if let Some((line, _)) = text.split_once('\n') {
                first_line += utf16_len(line);
                multiline = true;
                break;
            }
            first_line += tree.len(*node);
        }
        Self {
            space,
            nodes,
            first_line,
            multiline,
        }
    }

    fn is_multiline_string(&self, tree: &Tree) -> Flow<bool> {
        let first = self
            .nodes
            .iter()
            .copied()
            .find(|node| tree.is_code(*node))
            .or_crash()?;
        Ok(tree.kind(first) == OPEN_QUOTE
            && tree
                .next_leaf(first)
                .is_some_and(|next| tree.leaf_text(next).starts_with('\n')))
    }
}

fn first_code_child_of_modifiers(tree: &Tree, modifiers: Node) -> Option<Node> {
    tree.children(modifiers)
        .find(|child| {
            !matches!(
                tree.kind(*child),
                ANNOTATION | ANNOTATION_ENTRY | WHITE_SPACE
            )
        })
        .map(|child| {
            if tree.kind(child) != CONTEXT_PARAMETER_LIST {
                return child;
            }
            tree.next_leaf(tree.last_child_leaf_or_self(child))
                .filter(|leaf| tree.is_white_space_with_newline(*leaf))
                .and_then(|leaf| tree.next_leaf(leaf))
                .unwrap_or(child)
        })
        .or_else(|| tree.next_code_sibling(modifiers))
}

fn signature_nodes(tree: &Tree, function: Node) -> Vec<Node> {
    let first = tree
        .find_child(function, MODIFIER_LIST)
        .map_or_else(
            || tree.next_code_leaf(function),
            |modifiers| first_code_child_of_modifiers(tree, modifiers),
        )
        .map(|node| tree.first_child_leaf_or_self(node));
    let block = tree
        .find_child(function, BLOCK)
        .and_then(|block| tree.first(block));
    let assignment = tree.find_child(function, EQ);
    leaves_between(tree, function, first, &[block, assignment])
}

const fn is_java_space(character: char) -> bool {
    matches!(character, ' ' | '\t'..='\r')
}

fn is_multiline_without_return_type(tree: &Tree, function: Node) -> bool {
    let text = tree.joined_text(signature_nodes(tree, function).into_iter());
    let line = text.rsplit('\n').next().unwrap_or(&text);
    line.strip_suffix(") =")
        .is_some_and(|indent| indent.chars().all(is_java_space))
}

fn body_block_edit(tree: &Tree, function: Node) -> Option<Edit> {
    let block = tree
        .find_child(function, BLOCK)
        .filter(|block| tree.has_child(*block, LBRACE))?;
    let space = tree
        .prev_leaf(block)
        .filter(|leaf| tree.is_white_space(*leaf));
    if space.is_some_and(|space| tree.leaf_text(space) == " ") {
        return None;
    }
    Some(Edit {
        offset: tree.start(block),
        message: "Expected a single space before body block",
        action: Action::Before(block, " ".to_owned()),
        added: 1,
        removed: space.map_or(0, |space| tree.len(space)),
    })
}

fn last_line_length(tree: &Tree, function: Node, list: Node) -> usize {
    let closing = tree.find_child(list, RPAR);
    let tail: usize = signature_nodes(tree, function)
        .into_iter()
        .skip_while(|node| Some(*node) != closing)
        .map(|node| tree.len(node))
        .sum();
    indent_length(tree, function) + tail
}

fn is_plain_comment(kind: Kind) -> bool {
    kind == EOL_COMMENT || kind == BLOCK_COMMENT
}

impl Settings {
    fn new(config: &Config) -> Option<Self> {
        let minimum_parameters = minimum_count(config, MINIMUM_PARAMETERS, 2, usize::MAX)?;
        let official = config.code_style == CodeStyle::KtlintOfficial;
        let body_wrapping = match config
            .property(BODY_WRAPPING)
            .map(|value| value.trim().to_uppercase())
            .as_deref()
        {
            None if official => BodyWrapping::Multiline,
            Some("MULTILINE") => BodyWrapping::Multiline,
            Some("ALWAYS") => BodyWrapping::Always,
            _ => BodyWrapping::Default,
        };
        Some(Self {
            official,
            indent: config.indent_config(),
            max_line_length: config.max_line_length(),
            minimum_parameters,
            body_wrapping,
        })
    }

    fn parameter_edits(
        &self,
        tree: &Tree,
        function: Node,
        list: Node,
        multiline: bool,
    ) -> Flow<Vec<Edit>> {
        if parameters(tree, list).next().is_some() {
            let layout = if multiline {
                Layout::MultilineExact
            } else {
                Layout::SingleLine
            };
            return ParameterList {
                owner: function,
                list,
                indent: &self.indent,
                layout,
            }
            .edits(tree);
        }
        let mut content = tree
            .children(list)
            .filter(|child| !matches!(tree.kind(*child), LPAR | RPAR));
        let Some(space) = content.next() else {
            return Ok(Vec::new());
        };
        if content.next().is_some() {
            return Err(Crash);
        }
        Ok(vec![Edit::remove(
            space,
            tree.start(space),
            "No whitespace expected in empty parameter list",
            tree.len(space),
        )])
    }

    fn single_line_length(
        &self,
        tree: &Tree,
        function: Node,
        list: Node,
        signature: &[Node],
    ) -> Flow<usize> {
        let mut edits = self.parameter_edits(tree, function, list, false)?;
        if !tree.has_child(function, EQ) {
            edits.extend(body_block_edit(tree, function));
        }
        let length = indent_length(tree, function) + total_length(tree, signature);
        Ok(Edit::corrected_length(length, &edits))
    }

    fn visit(&self, tree: &mut Tree, function: Node, emitter: &mut Emitter) -> Flow {
        let signature = signature_nodes(tree, function);
        if signature
            .iter()
            .any(|node| is_plain_comment(tree.kind(*node)))
        {
            return Ok(());
        }
        let list = tree.find_child(function, VALUE_PARAMETER_LIST).or_crash()?;
        let count = parameters(tree, list).count();
        let force = count >= self.minimum_parameters
            || has_multiline_parameter(tree, list)
            || (self.official && has_annotated_parameter(tree, list));
        if self.max_line_length == MAX_LINE_LENGTH_OFF {
            let multiline = force || signature.iter().any(|node| tree.text_contains(*node, '\n'));
            for edit in self.parameter_edits(tree, function, list, multiline)? {
                edit.apply(tree, emitter);
            }
            return self.fix_body_expression(tree, function, 0, emitter);
        }
        let single_line = self.single_line_length(tree, function, list, &signature)?;
        let multiline = force
            || (count > 0
                && single_line > self.max_line_length
                && tree.has_no_max_line_length_suppression(function));
        for edit in self.parameter_edits(tree, function, list, multiline)? {
            edit.apply(tree, emitter);
        }
        if !tree.has_child(function, EQ) {
            if let Some(edit) = body_block_edit(tree, function) {
                edit.apply(tree, emitter);
            }
            return Ok(());
        }
        let used = if multiline {
            last_line_length(tree, function, list)
        } else {
            single_line
        };
        self.fix_body_expression(tree, function, used, emitter)
    }

    fn fix_body_expression(
        &self,
        tree: &mut Tree,
        function: Node,
        used: usize,
        emitter: &mut Emitter,
    ) -> Flow {
        let Some(start) = tree
            .find_child(function, EQ)
            .and_then(|assignment| tree.next_leaf(assignment))
        else {
            return Ok(());
        };
        let body = Body::new(tree, function, start);
        if let Some(space) = body
            .space
            .filter(|space| tree.is_white_space_with_newline(*space))
        {
            if !tree.is_kind(tree.next_code_sibling(start), ANNOTATED_EXPRESSION)
                && self.should_merge(tree, function, &body, used)?
                && emitter.emit(
                    tree.start(space),
                    "First line of body expression fits on same line as function signature",
                )
            {
                tree.replace_text_with(space, " ");
            }
            return Ok(());
        }
        if self.body_wrapping != BodyWrapping::Always
            && body.first_line + 1 + used <= self.max_line_length
            && is_multiline_without_return_type(tree, function)
        {
            if body.space.is_some_and(|space| tree.leaf_text(space) == " ") {
                return Ok(());
            }
            let first = body.nodes.first().copied().or_crash()?;
            if emitter.emit(
                tree.start(first),
                "Single whitespace expected before expression body",
            ) {
                tree.upsert_white_space_before(first, " ");
            }
            return Ok(());
        }
        if self.should_wrap(tree, function, &body, used) {
            let first = body.nodes.first().copied().or_crash()?;
            if emitter.emit(tree.start(first), "Newline expected before expression body") {
                let owner = tree.find_parent(first, FUN).or_crash()?;
                let indent = child_indent(tree, &self.indent, owner);
                tree.upsert_white_space_before(first, &indent);
            }
        }
        Ok(())
    }

    fn should_merge(&self, tree: &Tree, function: Node, body: &Body, used: usize) -> Flow<bool> {
        if self.body_wrapping == BodyWrapping::Always
            || body.first_line + used >= self.max_line_length
        {
            return Ok(false);
        }
        let fits = match self.body_wrapping {
            BodyWrapping::Default => !body.is_multiline_string(tree)?,
            _ => !body.multiline,
        };
        Ok(fits || is_multiline_without_return_type(tree, function))
    }

    fn should_wrap(&self, tree: &Tree, function: Node, body: &Body, used: usize) -> bool {
        self.body_wrapping == BodyWrapping::Always
            || (self.body_wrapping == BodyWrapping::Multiline && body.multiline)
            || (body.first_line + 1 + used > self.max_line_length
                && tree.has_no_max_line_length_suppression(function))
    }
}

impl Rule for FunctionSignatureRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[FUN])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.settings = Settings::new(config);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let settings = self.settings.as_ref().or_crash()?;
        if tree.kind(node) == FUN {
            settings.visit(tree, node, emitter)?;
        }
        Ok(())
    }
}
