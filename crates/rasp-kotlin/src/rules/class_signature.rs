use super::function_signature::{
    Edit, Layout, ParameterList, child_indent, has_annotated_parameter, has_multiline_parameter,
    indent_length, leaves_between, minimum_count, parameters, total_length,
};
use crate::attachment::is_around_comment;
use crate::config::{CodeStyle, Config, IndentConfig, MAX_LINE_LENGTH_OFF};
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ANNOTATION, ANNOTATION_ENTRY, CLASS, CLASS_BODY, COLON, COMMA, CONSTRUCTOR_DELEGATION_CALL,
    CONSTRUCTOR_DELEGATION_REFERENCE, CONSTRUCTOR_KEYWORD, EOL_COMMENT, EXPECT_KEYWORD, KindSet,
    MODIFIER_LIST, PRIMARY_CONSTRUCTOR, RPAR, SECONDARY_CONSTRUCTOR, SUPER_TYPE_CALL_ENTRY,
    SUPER_TYPE_LIST, VALUE_PARAMETER_LIST, WHITE_SPACE,
};
use crate::tree::{Node, Tree};

const MINIMUM_PARAMETERS: &str =
    "ktlint_class_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than";

#[derive(Default)]
pub struct ClassSignatureRule {
    settings: Option<Settings>,
}

struct Settings {
    careful: bool,
    official: bool,
    indent: IndentConfig,
    max_line_length: usize,
    minimum_parameters: usize,
}

fn primary_constructor_parameters(tree: &Tree, class: Node) -> Option<Node> {
    tree.find_child(class, PRIMARY_CONSTRUCTOR)
        .and_then(|constructor| tree.find_child(constructor, VALUE_PARAMETER_LIST))
}

fn signature_nodes(tree: &Tree, class: Node, exclude_super_types: bool) -> Vec<Node> {
    let first = tree.find_child(class, MODIFIER_LIST).map_or_else(
        || tree.next_code_leaf(class),
        |modifiers| {
            tree.children(modifiers)
                .find(|child| {
                    !matches!(
                        tree.kind(*child),
                        ANNOTATION | ANNOTATION_ENTRY | WHITE_SPACE | EOL_COMMENT
                    )
                })
                .or_else(|| tree.next_code_sibling(modifiers))
        },
    );
    let colon = if exclude_super_types {
        tree.find_child(class, COLON)
    } else {
        None
    };
    let last = colon.or_else(|| {
        tree.find_child(class, CLASS_BODY)
            .and_then(|body| tree.first(body))
    });
    leaves_between(tree, class, first, &[last])
}

fn has_delegating_secondary_constructor(tree: &Tree, class: Node) -> bool {
    tree.find_child(class, CLASS_BODY)
        .and_then(|body| tree.find_child(body, SECONDARY_CONSTRUCTOR))
        .and_then(|constructor| tree.find_child(constructor, CONSTRUCTOR_DELEGATION_CALL))
        .is_some_and(|call| tree.is_kind(tree.first(call), CONSTRUCTOR_DELEGATION_REFERENCE))
}

fn empty_list_edit(tree: &Tree, class: Node, list: Node) -> Option<Edit> {
    let keep = tree.has_modifier(class, EXPECT_KEYWORD)
        || tree
            .children(list)
            .any(|child| tree.is_part_of_comment(child))
        || tree.is_kind(tree.prev_code_sibling(list), CONSTRUCTOR_KEYWORD)
        || has_delegating_secondary_constructor(tree, class);
    (!keep).then(|| {
        Edit::remove(
            list,
            tree.start(list),
            "No parenthesis expected",
            tree.len(list),
        )
    })
}

fn lacks_space_before_body(tree: &Tree, body: Node) -> bool {
    tree.prev_leaf(body)
        .is_none_or(|leaf| tree.text(leaf) != " ")
}

fn fix_class_body(tree: &mut Tree, class: Node, emitter: &mut Emitter) {
    let Some(body) = tree.find_child(class, CLASS_BODY) else {
        return;
    };
    if lacks_space_before_body(tree, body)
        && emitter.emit(
            tree.start(body),
            "Expected a single space before class body",
        )
        && let Some(leaf) = tree.prev_leaf(body)
    {
        tree.upsert_white_space_after(leaf, " ");
    }
}

fn super_types(tree: &Tree, list: Node) -> Vec<Node> {
    tree.children(list)
        .filter(|child| tree.is_code(*child) && tree.kind(*child) != COMMA)
        .collect()
}

fn has_multiline_primary_constructor(tree: &Tree, class: Node) -> bool {
    let space = primary_constructor_parameters(tree, class)
        .and_then(|list| tree.find_child(list, RPAR))
        .and_then(|closing| tree.prev_leaf_where(closing, |leaf| !tree.is_part_of_comment(leaf)));
    tree.is_white_space_with_newline(space)
}

fn space_before(tree: &Tree, node: Node) -> Option<Node> {
    tree.prev_leaf(node)
        .filter(|leaf| tree.is_white_space(*leaf))
}

fn move_super_type_call_first(
    tree: &mut Tree,
    list: Node,
    first: Node,
    careful: bool,
    emitter: &mut Emitter,
) -> Flow {
    let Some(call) = tree
        .find_child(list, SUPER_TYPE_CALL_ENTRY)
        .filter(|call| *call != first)
    else {
        return Ok(());
    };
    emitter.hold(careful && is_around_comment(tree, list));
    let fix = emitter.emit(tree.start(call), "Super type call must be first super type");
    emitter.hold(false);
    if !fix {
        return Ok(());
    }
    let comma = tree
        .siblings_before(call)
        .find(|sibling| tree.kind(*sibling) == COMMA)
        .or_crash()?;
    if let Some(space) = tree.prev(call).filter(|prev| tree.is_white_space(*prev)) {
        tree.remove(space);
    }
    let anchor = tree.first(list);
    tree.add_child(list, comma, anchor);
    let anchor = tree.first(list);
    tree.add_child(list, call, anchor);
    Ok(())
}

fn fix_space_in_super_type_call(tree: &mut Tree, list: Node, emitter: &mut Emitter) {
    if let Some(space) = tree
        .find_child(list, SUPER_TYPE_CALL_ENTRY)
        .and_then(|call| tree.find_child(call, WHITE_SPACE))
        && emitter.emit(tree.start(space), "No whitespace expected")
    {
        tree.remove(space);
    }
}

fn join_super_type(tree: &mut Tree, super_type: Node, emitter: &mut Emitter) {
    let wrapped = tree.prev_leaf(super_type).is_some_and(|leaf| {
        tree.is_white_space_with_newline(leaf) && !tree.is_kind(tree.prev(leaf), EOL_COMMENT)
    });
    if wrapped
        && emitter.emit(
            tree.start(super_type),
            "Expected single space before the super type",
        )
    {
        tree.upsert_white_space_before(super_type, " ");
    }
}

impl Settings {
    fn new(config: &Config) -> Option<Self> {
        Some(Self {
            careful: config.careful,
            official: config.code_style == CodeStyle::KtlintOfficial,
            indent: config.indent_config(),
            max_line_length: config.max_line_length(),
            minimum_parameters: minimum_count(config, MINIMUM_PARAMETERS, 1, usize::MAX)?,
        })
    }

    fn parameter_edits(&self, tree: &Tree, class: Node, layout: Layout) -> Flow<Vec<Edit>> {
        let Some(list) = primary_constructor_parameters(tree, class) else {
            return Ok(Vec::new());
        };
        if parameters(tree, list).next().is_none() {
            return Ok(empty_list_edit(tree, class, list).into_iter().collect());
        }
        ParameterList {
            owner: class,
            list,
            indent: &self.indent,
            layout,
        }
        .edits(tree)
    }

    fn single_line_length(
        &self,
        tree: &Tree,
        class: Node,
        exclude_super_types: bool,
    ) -> Flow<usize> {
        let nodes = signature_nodes(tree, class, exclude_super_types);
        let length = indent_length(tree, class) + total_length(tree, &nodes);
        let edits = self.parameter_edits(tree, class, Layout::SingleLine)?;
        Ok(Edit::corrected_length(length, &edits))
    }

    fn signature_exceeds_line(&self, tree: &Tree, class: Node) -> Flow<bool> {
        if !tree.has_no_max_line_length_suppression(class) {
            return Ok(false);
        }
        let body = tree
            .find_child(class, CLASS_BODY)
            .is_some_and(|body| lacks_space_before_body(tree, body));
        let length = self.single_line_length(tree, class, true)? + usize::from(body);
        Ok(length > self.max_line_length)
    }

    fn wraps_parameters(&self, tree: &Tree, class: Node) -> Flow<bool> {
        if let Some(list) = primary_constructor_parameters(tree, class) {
            let wrap = parameters(tree, list).count() >= self.minimum_parameters
                || has_multiline_parameter(tree, list)
                || (self.official && has_annotated_parameter(tree, list))
                || tree.has_child(list, EOL_COMMENT);
            if wrap {
                return Ok(true);
            }
        }
        if self.max_line_length == MAX_LINE_LENGTH_OFF {
            return Ok(signature_nodes(tree, class, true)
                .into_iter()
                .any(|node| tree.is_white_space_with_newline(node)));
        }
        self.signature_exceeds_line(tree, class)
    }

    fn visit(&self, tree: &mut Tree, class: Node, emitter: &mut Emitter) -> Flow {
        let wrap = self.wraps_parameters(tree, class)?;
        let layout = if wrap {
            Layout::MultilineAnyIndent
        } else {
            Layout::SingleLine
        };
        for edit in self.parameter_edits(tree, class, layout)? {
            edit.apply(tree, emitter);
        }
        self.fix_super_types(tree, class, wrap, emitter)?;
        fix_class_body(tree, class, emitter);
        Ok(())
    }

    fn fix_super_types(
        &self,
        tree: &mut Tree,
        class: Node,
        wrap: bool,
        emitter: &mut Emitter,
    ) -> Flow {
        let Some(list) = tree.find_child(class, SUPER_TYPE_LIST) else {
            return Ok(());
        };
        let entries = super_types(tree, list);
        let Some(first) = entries.first().copied() else {
            return Ok(());
        };
        if entries.len() > 1 {
            move_super_type_call_first(tree, list, first, self.careful, emitter)?;
            return self.fix_multiple_super_types(tree, class, list, emitter);
        }
        fix_space_in_super_type_call(tree, list, emitter);
        if wrap {
            join_super_type(tree, first, emitter);
            return Ok(());
        }
        self.fix_single_super_type(tree, class, list, first, emitter)
    }

    fn fix_single_super_type(
        &self,
        tree: &mut Tree,
        class: Node,
        list: Node,
        super_type: Node,
        emitter: &mut Emitter,
    ) -> Flow {
        let child = tree.first(super_type).or_crash()?;
        let space = space_before(tree, child);
        let wrap = tree.text_contains(list, '\n')
            || (self.single_line_length(tree, class, false)? > self.max_line_length
                && tree.has_no_max_line_length_suppression(class));
        if wrap {
            if tree.is_white_space_without_newline_or_null(space) {
                self.wrap_super_type(tree, class, child, emitter);
            }
            return Ok(());
        }
        let after_comment = tree
            .prev_leaf(child)
            .and_then(|leaf| tree.prev(leaf))
            .is_some_and(|sibling| tree.kind(sibling) == EOL_COMMENT);
        if !after_comment
            && space.is_none_or(|space| tree.leaf_text(space) != " ")
            && emitter.emit(
                tree.start(child),
                "Expected single space before the super type",
            )
        {
            tree.upsert_white_space_before(child, " ");
        }
        Ok(())
    }

    fn wrap_super_type(&self, tree: &mut Tree, class: Node, child: Node, emitter: &mut Emitter) {
        if emitter.emit(tree.start(child), "Super type should start on a newline") {
            let indent = child_indent(tree, &self.indent, class);
            tree.upsert_white_space_before(child, &indent);
        }
    }

    fn fix_multiple_super_types(
        &self,
        tree: &mut Tree,
        class: Node,
        list: Node,
        emitter: &mut Emitter,
    ) -> Flow {
        for (index, super_type) in super_types(tree, list).into_iter().enumerate() {
            let child = tree.first(super_type).or_crash()?;
            let space = space_before(tree, child);
            if index > 0 || !has_multiline_primary_constructor(tree, class) {
                if tree.is_white_space_without_newline_or_null(space) {
                    self.wrap_super_type(tree, class, child, emitter);
                }
                continue;
            }
            let after_comment =
                tree.is_kind(space.and_then(|space| tree.prev_leaf(space)), EOL_COMMENT);
            if !after_comment
                && space.is_none_or(|space| tree.leaf_text(space) != " ")
                && emitter.emit(
                    tree.start(child),
                    "Expected single space before the first super type",
                )
            {
                tree.upsert_white_space_before(child, " ");
            }
        }
        Ok(())
    }
}

impl Rule for ClassSignatureRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[CLASS])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.settings = Settings::new(config);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let settings = self.settings.as_ref().or_crash()?;
        if tree.kind(node) == CLASS {
            settings.visit(tree, node, emitter)?;
        }
        Ok(())
    }
}
