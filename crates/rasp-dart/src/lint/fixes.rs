mod comments;
mod declarations;
mod directives;
mod expressions;
mod keywords;
mod nulls;
mod order;
mod parentheses;
mod statements;
mod strings;

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use super::declarations::Field;
use super::fix::Edit;
use super::ignore::covered_code;
use super::scope;
use super::{Finding, Linter};
use crate::ast::{Ast, Entity, Node, NodeId, NodeList};
use crate::scanner::position;
use crate::token::{TokenId, TokenKind};

type Edits = Option<Vec<Edit>>;
type Fields = Rc<HashMap<String, Field>>;

pub(super) struct Owners<'a> {
    tokens: BTreeMap<u32, (TokenId, NodeId)>,
    names: HashMap<&'a str, Vec<(u32, NodeId)>>,
    ignored: Vec<Range<u32>>,
    fields: RefCell<HashMap<(u32, u32), Fields>>,
    extended: OnceCell<HashSet<&'a str>>,
}

impl<'a> Owners<'a> {
    pub(super) fn new(ast: &'a Ast) -> Self {
        let mut tokens = BTreeMap::new();
        scope::walk(ast, ast.root, &mut |node| {
            ast.node(node).entities(ast, &mut |entity| {
                if let Entity::Token(token) = entity
                    && ast.token(token).offset < ast.token(token).end
                {
                    _ = tokens.insert(ast.token(token).offset, (token, node));
                }
            });
        });
        let mut names: HashMap<_, Vec<_>> = HashMap::new();
        for (&offset, &(token, node)) in &tokens {
            let named = names.entry(ast.lexeme(token)).or_default();
            named.push((offset, node));
        }
        Self {
            tokens,
            names,
            ignored: covered_code(ast),
            fields: RefCell::default(),
            extended: OnceCell::new(),
        }
    }

    fn fields(&self, linter: &Linter<'_>, members: NodeList) -> Fields {
        let mut known = self.fields.borrow_mut();
        let fields = known
            .entry((members.start, members.len))
            .or_insert_with(|| {
                let mut fields = HashMap::new();
                for field in linter.fields(members) {
                    let name = linter.ast.lexeme(field.name).to_owned();
                    _ = fields.entry(name).or_insert(field);
                }
                Rc::new(fields)
            });
        Rc::clone(fields)
    }

    fn is_extended(&self, ast: &Ast, class: &str) -> bool {
        let extends = |node: NodeId| {
            let parent = ast.parent(node);
            let above = parent.and_then(|parent| ast.parent(parent));
            parent.into_iter().chain(above).any(|node| {
                matches!(
                    ast.node(node),
                    Node::ExtendsClause(_) | Node::ClassTypeAlias(_)
                )
            })
        };
        let extended = self.extended.get_or_init(|| {
            let names = self.names.iter();
            names
                .filter(|(_, places)| places.iter().any(|&(_, node)| extends(node)))
                .map(|(&name, _)| name)
                .collect()
        });
        extended.contains(class)
    }

    pub(super) fn ignored_in(&self, within: Range<u32>) -> impl Iterator<Item = &Range<u32>> {
        let first = self
            .ignored
            .partition_point(|ignored| ignored.end < within.start);
        self.ignored[first..]
            .iter()
            .take_while(move |ignored| ignored.start <= within.end)
    }

    pub(super) fn named(
        &self,
        name: &str,
        within: Range<u32>,
    ) -> impl Iterator<Item = NodeId> + use<'_> {
        let named = self.names.get(name).map_or(&[][..], Vec::as_slice);
        let first = named.partition_point(|&(offset, _)| offset < within.start);
        named[first..]
            .iter()
            .take_while(move |&&(offset, _)| offset < within.end)
            .map(|&(_, node)| node)
    }

    pub(super) fn owner(&self, finding: &Finding) -> Option<(TokenId, NodeId)> {
        self.tokens.get(&finding.start).copied()
    }

    fn containing(&self, offset: u32) -> Option<(TokenId, NodeId)> {
        let (_, &found) = self.tokens.range(..=offset).next_back()?;
        Some(found)
    }

    fn exact(&self, ast: &Ast, finding: &Finding, is: impl Fn(&Node) -> bool) -> Option<NodeId> {
        let (_, owner) = self.owner(finding)?;
        std::iter::successors(Some(owner), |&node| ast.parent(node))
            .skip_while(|&node| ast.end_offset(node) < finding.end)
            .take_while(|&node| {
                ast.offset(node) == finding.start && ast.end_offset(node) == finding.end
            })
            .find(|&node| is(ast.node(node)))
    }
}

fn is_blank(c: u8) -> bool {
    matches!(c, b' ' | b'\t')
}

impl Linter<'_> {
    pub(super) fn edits(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        match finding.rule {
            "always_put_required_named_parameters_first" => self.required_first(owners, finding),
            "always_use_package_imports" | "avoid_relative_lib_imports" => {
                self.relative_import(owners, finding)
            }
            "avoid_empty_else" => self.empty_else(owners, finding),
            "avoid_escaping_inner_quotes" | "prefer_single_quotes" => {
                self.other_quotes(owners, finding)
            }
            "avoid_final_parameters" => self.without_keyword(owners, finding, TokenKind::KwFinal),
            "avoid_init_to_null" => self.null_initializer_edits(owners, finding),
            "avoid_multiple_declarations_per_line" => self.separate_declarations(owners, finding),
            "avoid_return_types_on_setters" | "type_init_formals" => {
                self.without_type(owners, finding)
            }
            "avoid_single_cascade_in_expression_statements" => self.single_cascade(owners, finding),
            "combinators_ordering" => self.sorted_names(owners, finding),
            "curly_braces_in_flow_control_structures" => self.block(owners, finding),
            "dangling_library_doc_comments" => self.library_documentation(),
            "directives_ordering" => self.sorted_directives(),
            "empty_constructor_bodies" | "empty_container_bodies" => {
                self.empty_body(owners, finding)
            }
            "empty_statements" => self.empty_statement(owners, finding),
            "leading_newlines_in_multiline_strings" => self.first_line(owners, finding),
            "prefer_adjacent_string_concatenation" => self.adjacent_strings_fix(owners, finding),
            "prefer_conditional_assignment" => self.conditional_assignment(owners, finding),
            "prefer_const_declarations" => self.constant(owners, finding),
            "prefer_final_in_for_each" => self.final_loop(owners, finding),
            "prefer_final_locals" => self.final_local(owners, finding),
            "prefer_generic_function_type_aliases" => self.function_alias(owners, finding),
            "prefer_if_null_operators" => self.if_null(owners, finding),
            "prefer_initializing_formals" => self.initializing_formal(owners, finding),
            "prefer_inlined_adds" | "prefer_spread_collections" => {
                self.inlined_elements(owners, finding)
            }
            "prefer_is_not_operator" => self.is_not(owners, finding),
            "require_trailing_commas" => self.trailing_comma_fix(owners, finding),
            "slash_for_doc_comments" => self.slashes(finding),
            "sort_constructors_first" => self.constructors_first(owners, finding),
            "sort_unnamed_constructors_first" => self.unnamed_first(owners, finding),
            "unnecessary_brace_in_string_interps" => self.without_braces(owners, finding),
            "unnecessary_breaks" | "unnecessary_library_directive" => {
                self.without_node(owners, finding)
            }
            "unnecessary_const" | "unnecessary_const_in_enum_constructor" => {
                self.without_keyword(owners, finding, TokenKind::KwConst)
            }
            "unnecessary_constructor_name" => self.without_new_name(owners, finding),
            "unnecessary_late" => self.without_keyword(owners, finding, TokenKind::KwLate),
            "unnecessary_library_name" => self.without_library_name(owners, finding),
            "unnecessary_new" => self.without_keyword(owners, finding, TokenKind::KwNew),
            "unnecessary_null_in_if_null_operators" => self.without_null(owners, finding),
            "unnecessary_parenthesis" => self.without_parentheses(owners, finding),
            "unnecessary_primary_constructor_body" => self.without_primary_body(owners, finding),
            "unnecessary_raw_strings" => self.without_raw(owners, finding),
            "unnecessary_string_escapes" => self.without_escape(owners, finding),
            "unnecessary_this" => self.without_this(owners, finding),
            "unnecessary_type_name_in_constructor" => self.without_type_name(owners, finding),
            "unnecessary_underscores" => self.wildcard(owners, finding),
            "use_function_type_syntax_for_parameters" => self.function_type_fix(owners, finding),
            "use_null_aware_elements" => self.null_aware_element(owners, finding),
            "use_raw_strings" => self.raw(owners, finding),
            "use_rethrow_when_possible" => self.rethrow_edits(owners, finding),
            _ => None,
        }
    }

    fn token_start(&self, token: TokenId) -> u32 {
        self.ast.token(token).offset
    }

    fn stop(&self, token: TokenId) -> u32 {
        self.ast.token(token).end
    }

    fn eol(&self) -> &'static str {
        match self.ast.line_starts.get(1) {
            Some(&start) if self.ast.source[..start as usize].ends_with("\r\n") => "\r\n",
            _ => "\n",
        }
    }

    pub(super) fn line_start(&self, offset: u32) -> u32 {
        self.ast.line_starts[self.ast.line(offset) - 1]
    }

    fn line_prefix(&self, offset: u32) -> &str {
        let line = &self.ast.source[self.line_start(offset) as usize..];
        let length = line.bytes().take_while(|&c| is_blank(c)).count();
        &line[..length]
    }

    pub(super) fn blank_before(&self, offset: u32) -> u32 {
        let before = &self.ast.source.as_bytes()[..offset as usize];
        let blank = before.iter().rev().take_while(|&&c| is_blank(c)).count();
        offset - position(blank)
    }

    fn rest_of_line(&self, offset: u32) -> u32 {
        let rest = &self.ast.source.as_bytes()[offset as usize..];
        let mut length = rest.iter().take_while(|&&c| is_blank(c)).count();
        length += usize::from(rest.get(length) == Some(&b'\r'));
        length += usize::from(rest.get(length) == Some(&b'\n'));
        offset + position(length)
    }

    fn lines(&self, start: u32, end: u32) -> (u32, u32) {
        let start = self.blank_before(start);
        if start == self.line_start(start) {
            (start, self.rest_of_line(end))
        } else {
            (start, end)
        }
    }

    fn can_move_text(&self, owners: &Owners<'_>, start: u32, end: u32) -> bool {
        self.ast.line(start) == self.ast.line(end) || owners.ignored_in(start..end).next().is_none()
    }

    fn without_keyword(&self, owners: &Owners<'_>, finding: &Finding, kind: TokenKind) -> Edits {
        let (keyword, _) = owners.owner(finding)?;
        let next = self.token_start(self.ast.next(keyword));
        (self.ast.kind(keyword) == kind).then(|| vec![Edit::delete(finding.start, next)])
    }

    fn without_type(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ty = owners.exact(self.ast, finding, |_| true)?;
        let next = self.token_start(self.ast.next(self.ast.end(ty)));
        Some(vec![Edit::delete(finding.start, next)])
    }
}
