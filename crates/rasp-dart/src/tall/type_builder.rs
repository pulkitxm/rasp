use crate::ast::{
    BlockEnumBody, EnumDeclaration, Node, NodeId, NodeList, PrimaryConstructorDeclaration,
};
use crate::token::TokenId;

use super::list_builder::ListBuilder;
use super::piece::{Kind, ListStyle, PieceId, PrimaryType, TypeBody};
use super::sequence_builder::SequenceBuilder;
use super::state::Indent;
use super::writer::Visitor;

struct Clause<'a> {
    keyword: TokenId,
    types: &'a [NodeId],
}

pub(super) struct TypeHeader<'t> {
    pub metadata: NodeList,
    pub keywords: &'t [Option<TokenId>],
    pub name: Option<TokenId>,
    pub type_parameters: Option<NodeId>,
    pub name_part: Option<NodeId>,
    pub clauses: &'t [Option<NodeId>],
}

pub(super) struct Application {
    pub equals: TokenId,
    pub superclass: NodeId,
    pub semicolon: TokenId,
}

impl<'a> Visitor<'a> {
    fn clauses(&mut self, header: &TypeHeader<'_>) -> Vec<Clause<'a>> {
        let mut clauses = Vec::new();
        for &clause in header.clauses.iter().flatten() {
            let ast = self.ast;
            let (keyword, types) = match ast.node(clause) {
                Node::ExtendsClause(node) => {
                    (node.extends_keyword, std::slice::from_ref(&node.superclass))
                }
                Node::MixinOnClause(node) => {
                    (node.on_keyword, ast.list(node.superclass_constraints))
                }
                Node::WithClause(node) => (node.with_keyword, ast.list(node.mixin_types)),
                Node::ImplementsClause(node) => {
                    (node.implements_keyword, ast.list(node.interfaces))
                }
                Node::ExtensionOnClause(node) => {
                    (node.on_keyword, std::slice::from_ref(&node.extended_type))
                }
                Node::NativeClause(node) => (node.native_keyword, node.name.as_slice()),
                other => {
                    self.fail(format!("unexpected clause {}", other.name()));
                    continue;
                }
            };
            clauses.push(Clause { keyword, types });
        }
        clauses
    }

    fn clause_piece(&mut self, clause: &Clause<'a>) -> PieceId {
        let mut operands = vec![self.token_piece(clause.keyword)];
        for &ty in clause.types {
            operands.push(self.node_piece_with_comma(ty, super::writer::Context::None));
        }
        self.infix_piece(&operands, Indent::Expression)
    }

    fn clause_pieces(&mut self, header: &TypeHeader<'_>) -> Vec<PieceId> {
        let clauses = self.clauses(header);
        clauses
            .iter()
            .map(|clause| self.clause_piece(clause))
            .collect()
    }

    fn with_clauses(&mut self, header: &TypeHeader<'_>, piece: PieceId) -> PieceId {
        let clauses = self.clause_pieces(header);
        if clauses.is_empty() {
            return piece;
        }
        let has_leading = header.clauses.iter().flatten().any(|&clause| {
            matches!(
                self.ast.node(clause),
                Node::ExtendsClause(_) | Node::MixinOnClause(_)
            )
        });
        let allow_leading = has_leading && clauses.len() > 1;
        let clauses = self.pieces.slice(&clauses);
        self.pieces.add(Kind::Clause {
            header: piece,
            clauses,
            allow_leading,
        })
    }

    pub fn write_class(&mut self, header: &TypeHeader<'_>, body: NodeId) {
        match *self.ast.node(body) {
            Node::BlockClassBody(body) => self.write_type(header, TypeBody::Block, |v| {
                v.build(|v| {
                    v.write_body(
                        body.left_bracket,
                        v.list(body.members),
                        body.right_bracket,
                        false,
                    );
                })
            }),
            Node::EmptyClassBody(body) => self.write_type(header, TypeBody::Semicolon, |v| {
                v.token_piece(body.semicolon)
            }),
            _ => self.fail("unexpected class body"),
        }
    }

    pub fn write_enum(&mut self, header: &TypeHeader<'_>, node: &EnumDeclaration) {
        match *self.ast.node(node.body) {
            Node::BlockEnumBody(body) if body.members.is_empty() => {
                let is_primary = self.primary_constructor(Some(node.name_part)).is_some();
                self.write_type(header, TypeBody::List, |v| {
                    v.simple_enum_body(&body, is_primary)
                });
            }
            Node::BlockEnumBody(body) => {
                self.write_type(header, TypeBody::Block, |v| v.enhanced_enum_body(&body));
            }
            Node::EmptyEnumBody(body) => self.write_type(header, TypeBody::Semicolon, |v| {
                v.token_piece(body.semicolon)
            }),
            _ => self.fail("unexpected enum body"),
        }
    }

    pub fn write_mixin_application(&mut self, header: &TypeHeader<'_>, application: &Application) {
        self.with_metadata(header.metadata, false, |v| {
            let piece = v.build(|v| {
                v.write_type_header(header, true);
                v.space();
                v.token(application.equals);
                v.space();
                v.visit(application.superclass);
            });
            let piece = v.with_clauses(header, piece);
            let body = v.token_piece(application.semicolon);
            v.add_piece(Kind::Type {
                header: piece,
                body,
                body_type: TypeBody::Semicolon,
            });
        });
    }

    fn primary_constructor(
        &self,
        name_part: Option<NodeId>,
    ) -> Option<PrimaryConstructorDeclaration> {
        match self.ast.node(name_part?) {
            Node::PrimaryConstructorDeclaration(constructor) => Some(*constructor),
            _ => None,
        }
    }

    fn write_type(
        &mut self,
        header: &TypeHeader<'_>,
        body_type: TypeBody,
        build_body: impl FnOnce(&mut Self) -> PieceId,
    ) {
        self.with_metadata(header.metadata, false, |v| {
            if let Some(constructor) = v.primary_constructor(header.name_part) {
                let piece = v.build(|v| v.write_type_header(header, false));
                let parameters = v.node_piece(constructor.formal_parameters);
                let clauses = v.clause_pieces(header);
                let clauses = v.pieces.slice(&clauses);
                let body = build_body(v);
                v.add_piece(Kind::PrimaryType(Box::new(PrimaryType {
                    header: piece,
                    parameters,
                    clauses,
                    body,
                    body_type,
                })));
            } else {
                let piece = v.build(|v| v.write_type_header(header, true));
                let piece = v.with_clauses(header, piece);
                let body = build_body(v);
                v.add_piece(Kind::Type {
                    header: piece,
                    body,
                    body_type,
                });
            }
        });
    }

    fn write_type_header(&mut self, header: &TypeHeader<'_>, include_parameters: bool) {
        let mut needs_space = false;
        for &keyword in header.keywords {
            if needs_space {
                self.space();
            }
            self.token(keyword);
            needs_space |= keyword.is_some();
        }
        let write_name = |v: &mut Self, name: Option<TokenId>, type_parameters: Option<NodeId>| {
            if name.is_some() && needs_space {
                v.space();
            }
            v.token(name);
            v.visit(type_parameters);
        };
        let Some(name_part) = header.name_part else {
            write_name(self, header.name, header.type_parameters);
            return;
        };
        match *self.ast.node(name_part) {
            Node::NameWithTypeParameters(name) => {
                write_name(self, Some(name.type_name), name.type_parameters);
            }
            Node::PrimaryConstructorDeclaration(primary) => {
                if primary.const_keyword.is_some() && needs_space {
                    self.space();
                }
                self.token(primary.const_keyword);
                self.space();
                self.token(primary.type_name);
                self.visit(primary.type_parameters);
                self.visit(primary.constructor_name);
                if include_parameters {
                    self.visit(primary.formal_parameters);
                }
            }
            _ => self.fail("unexpected type name"),
        }
    }

    fn simple_enum_body(&mut self, body: &BlockEnumBody, force_split: bool) -> PieceId {
        let mut builder = ListBuilder::new(ListStyle::SPACED);
        builder.left_bracket(self, body.left_bracket);
        builder.visit_all(self, self.list(body.constants));
        builder.right_bracket_after_semicolon(self, body.right_bracket, body.semicolon);
        let last = body.semicolon.unwrap_or(body.right_bracket);
        let force_split = force_split || self.style.preserves_comma_before(self.ast, last);
        builder.build(self, force_split, true)
    }

    fn enhanced_enum_body(&mut self, body: &BlockEnumBody) -> PieceId {
        let mut builder = SequenceBuilder::default();
        builder.left_bracket(self, body.left_bracket);
        let preserves_comma = self.style.preserves_comma_after_enum_values()
            && body
                .semicolon
                .is_some_and(|semicolon| self.ast.has_comma_before(semicolon));
        let constants = self.list(body.constants);
        for (index, &constant) in constants.iter().enumerate() {
            let is_last = index + 1 == constants.len();
            builder.add_comments_before(self, self.ast.begin(constant));
            let semicolon = if is_last { body.semicolon } else { None };
            let piece = self.enum_constant(constant, !is_last || preserves_comma, semicolon);
            builder.add(piece);
        }
        if preserves_comma && let Some(semicolon) = body.semicolon {
            let piece = self.token_piece(semicolon);
            builder.add(piece);
        }
        builder.add_blank();
        let mut needs_blank = false;
        for &member in self.list(body.members) {
            if needs_blank {
                builder.add_blank();
            }
            builder.visit(self, member);
            needs_blank = self.ast.has_non_empty_body(member);
        }
        builder.right_bracket(self, body.right_bracket);
        builder.build(self, false)
    }
}
