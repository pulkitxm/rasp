use super::{Kind, Node, Ref, Tree};
use crate::ast::{Class, ClassKind, Data, Id, Method, UnaryOp};
use crate::lint::File;
use crate::token::{Keyword, Token, TokenKind};

#[derive(Debug, Clone, Copy, Default)]
struct Run(Option<(Ref, Ref)>);

struct Builder<'f, 's> {
    file: &'f File<'s>,
    nodes: Vec<Node>,
    annotations: Vec<(u32, Id)>,
    at: u32,
    owner: ClassKind,
}

#[expect(
    clippy::integer_division,
    reason = "the division is meant to round down"
)]
pub(super) fn build(file: &File<'_>) -> Tree {
    let mut annotations: Vec<(u32, Id)> = file
        .nodes()
        .filter(|(_, node)| matches!(node.data, Data::Annotation { .. }))
        .map(|(id, node)| (node.start, id))
        .collect();
    annotations.sort_unstable();
    let mut builder = Builder {
        file,
        nodes: Vec::with_capacity(file.lexed.tokens.len() * 3 / 2),
        annotations,
        at: 0,
        owner: ClassKind::Class,
    };
    let children = builder.unit();
    let is_compact = matches!(file.data(file.root), Data::CompilationUnit { types, .. }
        if types.iter().any(|id| matches!(file.data(*id), Data::Class(class) if class.kind == ClassKind::Implicit)));
    let kind = if is_compact {
        Kind::CompactCompilationUnit
    } else {
        Kind::CompilationUnit
    };
    let root = builder.wrap(kind, children);
    let root = root.0.map_or(Ref(0), |(root, _)| root);
    let mut tree = Tree {
        nodes: builder.nodes,
        root,
    };
    place(&mut tree);
    tree
}

#[expect(
    clippy::needless_collect,
    reason = "the walk cannot borrow the tree while it changes"
)]
fn place(tree: &mut Tree) {
    let order: Vec<Ref> = tree.walk().collect();
    let mut after = 0;
    for at in order.into_iter().rev() {
        let node = tree[at];
        if node.end != u32::MAX {
            continue;
        }
        let near = node.first.or(node.next);
        after = near.map_or(after, |near| tree[near].start);
        let node = &mut tree.nodes[at.0 as usize];
        (node.start, node.end) = (after, after);
    }
}

impl Run {
    fn head(self) -> Option<Ref> {
        self.0.map(|(first, _)| first)
    }
}

impl<'f, 's> Builder<'f, 's> {
    fn new_node(&mut self, kind: Kind, start: u32, end: u32) -> Run {
        let at = Ref(u32::try_from(self.nodes.len()).unwrap_or(u32::MAX));
        self.nodes.push(Node {
            kind,
            start,
            end,
            parent: None,
            first: None,
            last: None,
            previous: None,
            next: None,
        });
        Run(Some((at, at)))
    }

    fn join(&mut self, left: Run, right: Run) -> Run {
        match (left.0, right.0) {
            (Some((first, middle)), Some((next, last))) => {
                self.nodes[middle.0 as usize].next = Some(next);
                self.nodes[next.0 as usize].previous = Some(middle);
                Run(Some((first, last)))
            }
            (None, _) => right,
            (_, None) => left,
        }
    }

    fn adopt(&mut self, parent: Run, children: Run) {
        let (Some((parent, _)), Some((first, last))) = (parent.0, children.0) else {
            return;
        };
        let mut child = Some(first);
        while let Some(at) = child {
            self.nodes[at.0 as usize].parent = Some(parent);
            child = self.nodes[at.0 as usize].next;
        }
        match self.nodes[parent.0 as usize].last {
            Some(before) => {
                self.nodes[before.0 as usize].next = Some(first);
                self.nodes[first.0 as usize].previous = Some(before);
            }
            None => self.nodes[parent.0 as usize].first = Some(first),
        }
        self.nodes[parent.0 as usize].last = Some(last);
    }

    fn wrap(&mut self, kind: Kind, children: Run) -> Run {
        let node = self.new_node(kind, u32::MAX, u32::MAX);
        self.adopt(node, children);
        node
    }

    fn start(&self, id: Id) -> u32 {
        self.file.ast[id].start
    }

    fn end(&self, id: Id) -> u32 {
        self.file.ast[id].end
    }

    fn data(&self, id: Id) -> &'f Data<'s> {
        self.file.data(id)
    }

    fn peek(&self) -> Option<Token> {
        let tokens = &self.file.lexed.tokens;
        let index = tokens.partition_point(|token| token.end <= self.at);
        tokens
            .get(index)
            .copied()
            .filter(|token| token.kind != TokenKind::Eof)
    }

    fn is_next(&self, kind: TokenKind) -> bool {
        self.peek().is_some_and(|token| token.kind == kind)
    }

    fn text(&self) -> &'s str {
        self.peek().map_or("", |token| self.file.token_text(token))
    }

    fn leaf(&mut self, kind: Kind) -> Run {
        let Some(token) = self.peek() else {
            return Run::default();
        };
        self.at = token.end;
        self.new_node(kind, token.start, token.end)
    }

    fn token(&mut self) -> Run {
        let Some(token) = self.peek() else {
            return Run::default();
        };
        self.leaf(kind_of(token, self.file.token_text(token)))
    }

    fn accept(&mut self, kind: TokenKind) -> Run {
        if self.is_next(kind) {
            self.token()
        } else {
            Run::default()
        }
    }

    fn angle(&mut self, kind: Kind) -> Run {
        let Some(token) = self.peek() else {
            return Run::default();
        };
        let start = token.start.max(self.at);
        self.at = start + 1;
        self.new_node(kind, start, start + 1)
    }

    fn then(&mut self, run: &mut Run, next: Run) {
        *run = self.join(*run, next);
    }

    fn list(&mut self, ids: &[Id], mut one: impl FnMut(&mut Self, Id) -> Run) -> Run {
        let mut run = Run::default();
        for id in ids {
            let comma = self.accept(TokenKind::Comma);
            self.then(&mut run, comma);
            let next = one(self, *id);
            self.then(&mut run, next);
        }
        run
    }

    fn semicolons(&mut self) -> Run {
        let mut run = Run::default();
        while self.is_next(TokenKind::Semicolon) {
            let next = self.token();
            self.then(&mut run, next);
        }
        run
    }

    fn unit(&mut self) -> Run {
        let Data::CompilationUnit {
            package,
            imports,
            types,
            module,
        } = self.data(self.file.root)
        else {
            return Run::default();
        };
        let mut run = self.semicolons();
        for id in package.iter().chain(imports).chain(module) {
            let next = self.unit_part(*id);
            self.then(&mut run, next);
            let next = self.semicolons();
            self.then(&mut run, next);
        }
        let next = self.members(types, false);
        self.join(run, next)
    }

    fn unit_part(&mut self, id: Id) -> Run {
        match self.data(id) {
            Data::Package { name, .. } => {
                let annotations = self.annotations();
                let annotations = self.wrap(Kind::Annotations, annotations);
                let node = self.leaf(Kind::PackageDef);
                self.adopt(node, annotations);
                self.named(node, *name)
            }
            Data::Import {
                is_static,
                is_module,
                name,
            } => {
                let node = self.leaf(match (is_static, is_module) {
                    (true, _) => Kind::StaticImport,
                    (_, true) => Kind::ModuleImport,
                    _ => Kind::Import,
                });
                if *is_static {
                    let next = self.leaf(Kind::LiteralStatic);
                    self.adopt(node, next);
                }
                if *is_module {
                    let next = self.leaf(Kind::LiteralModule);
                    self.adopt(node, next);
                }
                self.named(node, *name)
            }
            Data::Module {
                open,
                name,
                directives,
                ..
            } => {
                let annotations = self.annotations();
                let mut run = self.wrap(Kind::Annotations, annotations);
                if *open {
                    let next = self.leaf(Kind::LiteralOpen);
                    self.then(&mut run, next);
                }
                let next = self.leaf(Kind::LiteralModule);
                self.then(&mut run, next);
                let next = self.ty(*name);
                self.then(&mut run, next);
                let mut block = self.leaf(Kind::Lcurly);
                for directive in directives {
                    let next = self.directive(*directive);
                    self.then(&mut block, next);
                }
                let next = self.leaf(Kind::Rcurly);
                self.then(&mut block, next);
                let block = self.wrap(Kind::DirectiveBlock, block);
                self.then(&mut run, block);
                self.wrap(Kind::ModuleDef, run)
            }
            _ => Run::default(),
        }
    }

    fn named(&mut self, node: Run, name: Id) -> Run {
        let name = self.ty(name);
        self.adopt(node, name);
        let end = self.accept(TokenKind::Semicolon);
        self.adopt(node, end);
        node
    }

    fn directive(&mut self, id: Id) -> Run {
        let (kind, name, link, targets): (Kind, Id, Kind, &[Id]) = match self.data(id) {
            Data::Requires { name } => (Kind::Requires, *name, Kind::To, &[]),
            Data::Exports { name, targets } => (
                Kind::Exports,
                *name,
                Kind::To,
                targets.as_deref().unwrap_or_default(),
            ),
            Data::Opens { name, targets } => (
                Kind::Opens,
                *name,
                Kind::To,
                targets.as_deref().unwrap_or_default(),
            ),
            Data::Uses { name } => (Kind::Uses, *name, Kind::To, &[]),
            Data::Provides {
                name,
                implementations,
            } => (Kind::Provides, *name, Kind::With, implementations),
            _ => return Run::default(),
        };
        let node = self.leaf(kind);
        while self
            .peek()
            .is_some_and(|token| token.end <= self.start(name))
        {
            let kind = if self.text() == "static" {
                Kind::LiteralStatic
            } else {
                Kind::LiteralTransitive
            };
            let next = self.leaf(kind);
            self.adopt(node, next);
        }
        let next = self.ty(name);
        self.adopt(node, next);
        if !targets.is_empty() {
            let link = self.leaf(link);
            let targets = self.list(targets, Self::ty);
            self.adopt(link, targets);
            self.adopt(node, link);
        }
        let end = self.accept(TokenKind::Semicolon);
        self.adopt(node, end);
        node
    }

    fn annotations(&mut self) -> Run {
        let mut run = Run::default();
        while self.is_next(TokenKind::At) {
            let Some(token) = self.peek() else {
                break;
            };
            let found = self
                .annotations
                .binary_search_by_key(&token.start, |(start, _)| *start);
            let Ok(index) = found else {
                break;
            };
            let next = self.annotation(self.annotations[index].1);
            self.then(&mut run, next);
        }
        run
    }

    fn type_annotations(&mut self) -> Run {
        let run = self.annotations();
        if run.0.is_none() {
            return run;
        }
        self.wrap(Kind::Annotations, run)
    }

    fn annotation(&mut self, id: Id) -> Run {
        let Data::Annotation { ty, args, .. } = self.data(id) else {
            return Run::default();
        };
        let mut run = self.leaf(Kind::At);
        let next = self.ty(*ty);
        self.then(&mut run, next);
        if self.peek().is_some_and(|token| token.end <= self.end(id)) {
            let next = self.leaf(Kind::Lparen);
            self.then(&mut run, next);
            let next = self.list(args, Self::annotation_argument);
            self.then(&mut run, next);
            let next = self.accept(TokenKind::Comma);
            self.then(&mut run, next);
            let next = self.leaf(Kind::Rparen);
            self.then(&mut run, next);
        }
        self.wrap(Kind::Annotation, run)
    }

    fn annotation_argument(&mut self, id: Id) -> Run {
        if let Data::Assignment { target, value } = self.data(id)
            && self.start(*target) < self.start(*value)
        {
            let mut run = self.leaf(Kind::Ident);
            let next = self.leaf(Kind::Assign);
            self.then(&mut run, next);
            let next = self.annotation_value(*value);
            self.then(&mut run, next);
            return self.wrap(Kind::AnnotationMemberValuePair, run);
        }
        self.annotation_value(id)
    }

    fn annotation_value(&mut self, id: Id) -> Run {
        match self.data(id) {
            Data::Annotation { .. } => self.annotation(id),
            Data::NewArray {
                ty: None,
                initializers: Some(values),
                ..
            } => self.array(Kind::AnnotationArrayInit, values, Self::annotation_value),
            _ => self.expression(id),
        }
    }

    fn array(&mut self, kind: Kind, values: &[Id], one: fn(&mut Self, Id) -> Run) -> Run {
        let node = self.leaf(kind);
        let values = self.list(values, one);
        self.adopt(node, values);
        let comma = self.accept(TokenKind::Comma);
        self.adopt(node, comma);
        let close = self.leaf(Kind::Rcurly);
        self.adopt(node, close);
        node
    }

    fn modifiers(&mut self, id: Id) -> Run {
        let mut run = Run::default();
        while let Some(token) = self.peek().filter(|token| token.end <= self.end(id)) {
            let next = if token.kind == TokenKind::At {
                self.annotations()
            } else if self.file.token_text(token) == "non" {
                let start = token.start;
                self.at = start + 10;
                self.new_node(Kind::LiteralNonSealed, start, start + 10)
            } else {
                self.token()
            };
            if next.0.is_none() {
                break;
            }
            self.then(&mut run, next);
        }
        self.wrap(Kind::Modifiers, run)
    }

    fn type_parameters(&mut self, ids: &[Id]) -> Run {
        if ids.is_empty() {
            return Run::default();
        }
        let mut run = self.angle(Kind::GenericStart);
        let next = self.list(ids, Self::type_parameter);
        self.then(&mut run, next);
        let next = self.angle(Kind::GenericEnd);
        self.then(&mut run, next);
        self.wrap(Kind::TypeParameters, run)
    }

    fn type_parameter(&mut self, id: Id) -> Run {
        let Data::TypeParameter { bounds, .. } = self.data(id) else {
            return Run::default();
        };
        let mut run = self.type_annotations();
        let next = self.leaf(Kind::Ident);
        self.then(&mut run, next);
        if !bounds.is_empty() {
            let node = self.leaf(Kind::TypeUpperBounds);
            let bounds = self.joined(bounds, Kind::TypeExtensionAnd, Self::ty);
            self.adopt(node, bounds);
            self.then(&mut run, node);
        }
        self.wrap(Kind::TypeParameter, run)
    }

    fn joined(&mut self, ids: &[Id], link: Kind, one: fn(&mut Self, Id) -> Run) -> Run {
        let mut run = Run::default();
        for (index, id) in ids.iter().enumerate() {
            if index > 0 {
                let next = self.leaf(link);
                self.then(&mut run, next);
            }
            let next = one(self, *id);
            self.then(&mut run, next);
        }
        run
    }

    fn type_arguments(&mut self, ids: &[Id]) -> Run {
        let mut run = self.angle(Kind::GenericStart);
        let next = self.list(ids, |this, id| {
            let next = this.type_argument(id);
            this.wrap(Kind::TypeArgument, next)
        });
        self.then(&mut run, next);
        let next = self.angle(Kind::GenericEnd);
        self.then(&mut run, next);
        self.wrap(Kind::TypeArguments, run)
    }

    fn type_argument(&mut self, id: Id) -> Run {
        match self.data(id) {
            Data::AnnotatedType { ty, .. } if matches!(self.data(*ty), Data::Wildcard { .. }) => {
                let mut run = self.type_annotations();
                let next = self.type_argument(*ty);
                self.then(&mut run, next);
                run
            }
            Data::Wildcard { bound, .. } => {
                let mut run = self.leaf(Kind::WildcardType);
                if let Some(bound) = bound {
                    let kind = if self.text() == "super" {
                        Kind::TypeLowerBounds
                    } else {
                        Kind::TypeUpperBounds
                    };
                    let node = self.leaf(kind);
                    let bound = self.ty(*bound);
                    self.adopt(node, bound);
                    self.then(&mut run, node);
                }
                run
            }
            _ => self.ty(id),
        }
    }

    fn type_node(&mut self, id: Id) -> Run {
        let ty = match self.data(id) {
            Data::UnionType { alternatives } => self.joined(alternatives, Kind::Bor, Self::ty),
            _ => self.ty(id),
        };
        self.wrap(Kind::Type, ty)
    }

    fn ty(&mut self, id: Id) -> Run {
        match self.data(id) {
            Data::AnnotatedType { ty, .. } => self.ty(*ty),
            Data::ArrayType { element } => {
                let run = self.ty(*element);
                self.dimensions(run)
            }
            Data::ParameterizedType { ty, args } => {
                let run = self.ty(*ty);
                let args = self.type_arguments(args);
                self.follow(run, args)
            }
            Data::MemberSelect { expr, .. } => {
                let left = self.ty(*expr);
                let node = self.leaf(Kind::Dot);
                self.adopt(node, left);
                let annotations = self.type_annotations();
                self.adopt(node, annotations);
                let name = self.token();
                self.adopt(node, name);
                node
            }
            _ => {
                let run = self.type_annotations();
                let next = self.token();
                self.join(run, next)
            }
        }
    }

    fn follow(&mut self, run: Run, next: Run) -> Run {
        if let Some((_, last)) = run.0
            && self.nodes[last.0 as usize].kind == Kind::Dot
        {
            self.adopt(Run(Some((last, last))), next);
            return run;
        }
        self.join(run, next)
    }

    fn dimensions(&mut self, mut run: Run) -> Run {
        loop {
            let annotations = self.type_annotations();
            self.then(&mut run, annotations);
            if !self.is_next(TokenKind::LeftBracket) {
                return run;
            }
            let node = self.leaf(Kind::ArrayDeclarator);
            let close = self.leaf(Kind::Rbrack);
            self.adopt(node, close);
            self.then(&mut run, node);
        }
    }

    fn late_dimensions(&mut self, ty: Run) {
        let run = self.dimensions(Run::default());
        self.adopt(ty, run);
    }

    fn members(&mut self, ids: &[Id], is_block: bool) -> Run {
        let mut run = Run::default();
        let mut ids = ids.iter().copied().peekable();
        while let Some(id) = ids.next() {
            if !is_block {
                let next = self.semicolons();
                self.then(&mut run, next);
            }
            let Data::Variable(variable) = self.data(id) else {
                let next = self.member(id);
                self.then(&mut run, next);
                continue;
            };
            let first = self.variable(id, None);
            self.then(&mut run, first);
            while let Some(other) = ids.next_if(|other| {
                matches!(self.data(*other), Data::Variable(next) if next.modifiers == variable.modifiers)
            }) {
                let comma = self.leaf(Kind::Comma);
                self.then(&mut run, comma);
                let next = self.variable(other, Some(id));
                self.then(&mut run, next);
            }
            let end = self.accept(TokenKind::Semicolon);
            if is_block {
                self.then(&mut run, end);
            } else {
                self.adopt(first, end);
            }
        }
        if is_block {
            return run;
        }
        let next = self.semicolons();
        self.join(run, next)
    }

    fn member(&mut self, id: Id) -> Run {
        match self.data(id) {
            Data::Class(class) => self.class(class),
            Data::Method(method) => self.method(method),
            Data::Block {
                is_static,
                statements,
            } => {
                let start = self.at;
                let mut run = Run::default();
                if *is_static {
                    self.at = self.peek().map_or(self.at, |token| token.end);
                }
                let next = self.block(statements);
                self.then(&mut run, next);
                let node = self.wrap(
                    if *is_static {
                        Kind::StaticInit
                    } else {
                        Kind::InstanceInit
                    },
                    run,
                );
                if *is_static && let Some(head) = node.head() {
                    let end = self.at;
                    self.at = start;
                    if let Some(token) = self.peek() {
                        let node = &mut self.nodes[head.0 as usize];
                        (node.start, node.end) = (token.start, token.start);
                    }
                    self.at = end;
                }
                node
            }
            _ => Run::default(),
        }
    }

    fn class(&mut self, class: &'f Class<'s>) -> Run {
        if class.kind == ClassKind::Implicit {
            return self.members(&class.members, false);
        }
        let mut run = self.modifiers(class.modifiers);
        let next = self.accept(TokenKind::At);
        self.then(&mut run, next);
        let (kind, keyword) = match class.kind {
            ClassKind::Interface => (Kind::InterfaceDef, Kind::LiteralInterface),
            ClassKind::Enum => (Kind::EnumDef, Kind::Enum),
            ClassKind::Record => (Kind::RecordDef, Kind::LiteralRecord),
            ClassKind::Annotation => (Kind::AnnotationDef, Kind::LiteralInterface),
            _ => (Kind::ClassDef, Kind::LiteralClass),
        };
        let next = self.leaf(keyword);
        self.then(&mut run, next);
        let next = self.leaf(Kind::Ident);
        self.then(&mut run, next);
        let next = self.type_parameters(&class.type_params);
        self.then(&mut run, next);
        if class.kind == ClassKind::Record {
            let next = self.leaf(Kind::Lparen);
            self.then(&mut run, next);
            let next = self.list(&class.record_components, |this, id| {
                this.parameter(id, Kind::RecordComponentDef)
            });
            let next = self.wrap(Kind::RecordComponents, next);
            self.then(&mut run, next);
            let next = self.leaf(Kind::Rparen);
            self.then(&mut run, next);
        }
        let mut types: Vec<Id> = class
            .extends
            .iter()
            .chain(&class.implements)
            .chain(&class.permits)
            .copied()
            .collect();
        types.sort_unstable_by_key(|id| self.start(*id));
        let mut types = types.as_slice();
        while !types.is_empty() {
            let kind = match self.text() {
                "extends" => Kind::ExtendsClause,
                "implements" => Kind::ImplementsClause,
                _ => Kind::PermitsClause,
            };
            let node = self.leaf(kind);
            while let Some((first, rest)) = types.split_first() {
                let next = self.accept(TokenKind::Comma);
                self.adopt(node, next);
                let next = self.ty(*first);
                self.adopt(node, next);
                types = rest;
                if !self.is_next(TokenKind::Comma) {
                    break;
                }
            }
            self.then(&mut run, node);
        }
        let next = self.object_block(class);
        self.then(&mut run, next);
        self.wrap(kind, run)
    }

    fn object_block(&mut self, class: &Class<'s>) -> Run {
        let outer = std::mem::replace(&mut self.owner, class.kind);
        let mut run = self.leaf(Kind::Lcurly);
        let is_constant = |id: &&Id| matches!(self.data(**id), Data::Variable(variable) if variable.enum_constant);
        let constants = class.members.iter().take_while(is_constant).count();
        let (constants, members) = class.members.split_at(constants);
        let next = self.list(constants, Self::enum_constant);
        self.then(&mut run, next);
        let next = self.accept(TokenKind::Comma);
        self.then(&mut run, next);
        let next = self.members(members, false);
        self.then(&mut run, next);
        let next = self.leaf(Kind::Rcurly);
        self.then(&mut run, next);
        self.owner = outer;
        self.wrap(Kind::Objblock, run)
    }

    fn enum_constant(&mut self, id: Id) -> Run {
        let Data::Variable(variable) = self.data(id) else {
            return Run::default();
        };
        let annotations = self.annotations();
        let mut run = self.wrap(Kind::Annotations, annotations);
        let next = self.leaf(Kind::Ident);
        self.then(&mut run, next);
        if let Some(init) = variable.init
            && let Data::NewClass { args, body, .. } = self.data(init)
        {
            if self.is_next(TokenKind::LeftParen) {
                let next = self.arguments(args);
                self.then(&mut run, next);
            }
            if let Some(body) = body
                && let Data::Class(class) = self.data(*body)
            {
                let next = self.object_block(class);
                self.then(&mut run, next);
            }
        }
        self.wrap(Kind::EnumConstantDef, run)
    }

    fn arguments(&mut self, args: &[Id]) -> Run {
        let mut run = self.leaf(Kind::Lparen);
        let next = self.list(args, Self::expression);
        let next = self.wrap(Kind::Elist, next);
        self.then(&mut run, next);
        let next = self.leaf(Kind::Rparen);
        self.join(run, next)
    }

    fn method(&mut self, method: &'f Method<'s>) -> Run {
        let mut run = self.modifiers(method.modifiers);
        let next = self.type_parameters(&method.type_params);
        self.then(&mut run, next);
        let ty = method.return_type.map(|ty| self.type_node(ty));
        if let Some(ty) = ty {
            self.then(&mut run, ty);
        }
        let next = self.leaf(Kind::Ident);
        self.then(&mut run, next);
        if method.compact {
            let next = self.body(method.body);
            self.then(&mut run, next);
            return self.wrap(Kind::CompactCtorDef, run);
        }
        let next = self.leaf(Kind::Lparen);
        self.then(&mut run, next);
        let params: Vec<Id> = method
            .receiver
            .iter()
            .chain(&method.params)
            .copied()
            .collect();
        let params = self.list(&params, |this, id| this.parameter(id, Kind::ParameterDef));
        let is_field = self.owner == ClassKind::Annotation;
        if !is_field {
            let params = self.wrap(Kind::Parameters, params);
            self.then(&mut run, params);
        }
        let next = self.leaf(Kind::Rparen);
        self.then(&mut run, next);
        if let Some(ty) = ty {
            self.late_dimensions(ty);
        }
        if !method.throws.is_empty() {
            let node = self.leaf(Kind::LiteralThrows);
            let throws = self.list(&method.throws, Self::ty);
            self.adopt(node, throws);
            self.then(&mut run, node);
        }
        if let Some(value) = method.default_value {
            let node = self.leaf(Kind::LiteralDefault);
            let value = self.annotation_value(value);
            self.adopt(node, value);
            self.then(&mut run, node);
        }
        let next = self.body(method.body);
        self.then(&mut run, next);
        self.wrap(
            match (method.constructor, is_field) {
                (true, _) => Kind::CtorDef,
                (_, true) => Kind::AnnotationFieldDef,
                _ => Kind::MethodDef,
            },
            run,
        )
    }

    fn body(&mut self, body: Option<Id>) -> Run {
        match body.map(|body| self.data(body)) {
            Some(Data::Block { statements, .. }) => self.block(statements),
            _ => self.accept(TokenKind::Semicolon),
        }
    }

    fn parameter(&mut self, id: Id, kind: Kind) -> Run {
        let Data::Variable(variable) = self.data(id) else {
            return Run::default();
        };
        let mut run = if kind == Kind::RecordComponentDef {
            let annotations = self.annotations();
            self.wrap(Kind::Annotations, annotations)
        } else {
            self.modifiers(variable.modifiers)
        };
        let ty = match variable.ty {
            _ if variable.is_var => {
                let word = self.token();
                self.wrap(Kind::Type, word)
            }
            Some(ty) if self.start(ty) < self.end(ty) => self.type_node(ty),
            _ => self.wrap(Kind::Type, Run::default()),
        };
        self.then(&mut run, ty);
        let next = self.accept(TokenKind::Ellipsis);
        self.then(&mut run, next);
        let next = match variable.receiver_name {
            Some(name) => self.ty(name),
            None => self.leaf(Kind::Ident),
        };
        self.then(&mut run, next);
        self.late_dimensions(ty);
        self.wrap(kind, run)
    }

    fn variable(&mut self, id: Id, first: Option<Id>) -> Run {
        let Data::Variable(variable) = self.data(id) else {
            return Run::default();
        };
        let back = self.at;
        if first.is_some() {
            self.at = self.declaration_start(variable.modifiers);
        }
        let mut run = self.modifiers(variable.modifiers);
        let ty = match variable.ty {
            Some(ty) if !variable.is_var => self.type_node(ty),
            _ => {
                let word = self.token();
                self.wrap(Kind::Type, word)
            }
        };
        self.then(&mut run, ty);
        if first.is_some() {
            self.at = back;
        }
        let next = self.leaf(Kind::Ident);
        self.then(&mut run, next);
        self.late_dimensions(ty);
        if let Some(init) = variable.init {
            let node = self.leaf(Kind::Assign);
            let init = self.initializer(init);
            self.adopt(node, init);
            self.then(&mut run, node);
        }
        self.wrap(Kind::VariableDef, run)
    }

    fn declaration_start(&self, modifiers: Id) -> u32 {
        self.start(modifiers)
    }

    fn initializer(&mut self, id: Id) -> Run {
        match self.data(id) {
            Data::NewArray {
                ty: None,
                initializers: Some(values),
                ..
            } => self.array(Kind::ArrayInit, values, Self::initializer),
            _ => self.expression(id),
        }
    }

    fn block(&mut self, statements: &[Id]) -> Run {
        let node = self.leaf(Kind::Slist);
        let statements = self.statements(statements);
        self.adopt(node, statements);
        let close = self.leaf(Kind::Rcurly);
        self.adopt(node, close);
        node
    }

    fn statements(&mut self, ids: &[Id]) -> Run {
        let mut run = Run::default();
        let mut ids = ids.iter().copied().peekable();
        while let Some(id) = ids.next() {
            if let Data::Variable(variable) = self.data(id) {
                let mut group = vec![id];
                while let Some(other) = ids.next_if(|other| {
                    matches!(self.data(*other), Data::Variable(next) if next.modifiers == variable.modifiers)
                }) {
                    group.push(other);
                }
                let next = self.members(&group, true);
                self.then(&mut run, next);
            } else {
                let next = self.statement(id);
                self.then(&mut run, next);
            }
        }
        run
    }

    fn statement(&mut self, id: Id) -> Run {
        match self.data(id) {
            Data::Block { statements, .. } => self.block(statements),
            Data::Class(class) => self.class(class),
            Data::Variable(_) => self.statements(&[id]),
            Data::EmptyStatement => self.leaf(Kind::EmptyStat),
            Data::ExpressionStatement { expr } if self.is_constructor_call(*expr) => {
                self.operand(*expr)
            }
            Data::ExpressionStatement { expr } => {
                let run = self.expression(*expr);
                let end = self.accept(TokenKind::Semicolon);
                self.join(run, end)
            }
            Data::If {
                condition,
                then,
                otherwise,
            } => {
                let node = self.leaf(Kind::LiteralIf);
                self.header(node, *condition);
                let then = self.statement(*then);
                self.adopt(node, then);
                if let Some(otherwise) = otherwise {
                    let other = self.leaf(Kind::LiteralElse);
                    let body = self.statement(*otherwise);
                    self.adopt(other, body);
                    self.adopt(node, other);
                }
                node
            }
            Data::While { condition, body } => {
                let node = self.leaf(Kind::LiteralWhile);
                self.header(node, *condition);
                let body = self.statement(*body);
                self.adopt(node, body);
                node
            }
            Data::DoWhile { body, condition } => {
                let node = self.leaf(Kind::LiteralDo);
                let body = self.statement(*body);
                self.adopt(node, body);
                let word = self.leaf(Kind::DoWhile);
                self.adopt(node, word);
                self.header(node, *condition);
                let end = self.accept(TokenKind::Semicolon);
                self.adopt(node, end);
                node
            }
            Data::For {
                init,
                condition,
                update,
                body,
            } => self.for_loop(init, *condition, update, *body),
            Data::ForEach {
                variable,
                expr,
                body,
            } => {
                let node = self.leaf(Kind::LiteralFor);
                let open = self.leaf(Kind::Lparen);
                self.adopt(node, open);
                let mut run = self.variable(*variable, None);
                let next = self.leaf(Kind::Colon);
                self.then(&mut run, next);
                let next = self.expression(*expr);
                self.then(&mut run, next);
                let clause = self.wrap(Kind::ForEachClause, run);
                self.adopt(node, clause);
                let close = self.leaf(Kind::Rparen);
                self.adopt(node, close);
                let body = self.statement(*body);
                self.adopt(node, body);
                node
            }
            Data::Labeled { body, .. } => {
                let label = self.leaf(Kind::Ident);
                let node = self.leaf(Kind::LabeledStat);
                self.adopt(node, label);
                let body = self.statement(*body);
                self.adopt(node, body);
                node
            }
            Data::Switch { selector, cases } => self.switch(*selector, cases),
            Data::Synchronized { expr, block } => {
                let node = self.leaf(Kind::LiteralSynchronized);
                self.header(node, *expr);
                let block = self.statement(*block);
                self.adopt(node, block);
                node
            }
            Data::Try {
                resources,
                block,
                catches,
                finally,
            } => self.try_statement(resources, *block, catches, *finally),
            Data::Return { expr } => self.simple(Kind::LiteralReturn, expr.as_slice()),
            Data::Throw { expr } => self.simple(Kind::LiteralThrow, &[*expr]),
            Data::Yield { expr } => self.simple(Kind::LiteralYield, &[*expr]),
            Data::Break { label } => self.jump(Kind::LiteralBreak, label.is_some()),
            Data::Continue { label } => self.jump(Kind::LiteralContinue, label.is_some()),
            Data::Assert { condition, detail } => {
                let node = self.leaf(Kind::LiteralAssert);
                let condition = self.expression(*condition);
                self.adopt(node, condition);
                if let Some(detail) = detail {
                    let colon = self.leaf(Kind::Colon);
                    self.adopt(node, colon);
                    let detail = self.expression(*detail);
                    self.adopt(node, detail);
                }
                let end = self.accept(TokenKind::Semicolon);
                self.adopt(node, end);
                node
            }
            _ => Run::default(),
        }
    }

    fn is_constructor_call(&self, id: Id) -> bool {
        let Data::MethodInvocation { select, .. } = self.data(id) else {
            return false;
        };
        matches!(
            self.data(*select),
            Data::Identifier { name } | Data::MemberSelect { name, .. }
                if *name == "super" || *name == "this"
        )
    }

    fn simple(&mut self, kind: Kind, expr: &[Id]) -> Run {
        let node = self.leaf(kind);
        let expr = self.list(expr, Self::expression);
        self.adopt(node, expr);
        let end = self.accept(TokenKind::Semicolon);
        self.adopt(node, end);
        node
    }

    fn jump(&mut self, kind: Kind, has_label: bool) -> Run {
        let node = self.leaf(kind);
        if has_label {
            let label = self.leaf(Kind::Ident);
            self.adopt(node, label);
        }
        let end = self.accept(TokenKind::Semicolon);
        self.adopt(node, end);
        node
    }

    fn header(&mut self, node: Run, expr: Id) {
        let expr = match self.data(expr) {
            Data::Parenthesized { expr } => *expr,
            _ => expr,
        };
        let open = self.leaf(Kind::Lparen);
        self.adopt(node, open);
        let expr = self.expression(expr);
        self.adopt(node, expr);
        let close = self.leaf(Kind::Rparen);
        self.adopt(node, close);
    }

    fn for_loop(&mut self, init: &[Id], condition: Option<Id>, update: &[Id], body: Id) -> Run {
        let node = self.leaf(Kind::LiteralFor);
        let open = self.leaf(Kind::Lparen);
        self.adopt(node, open);
        let is_declared = |id: &Id| matches!(self.data(*id), Data::Variable(_));
        let init = if let Some(first) = init.first().filter(|id| is_declared(id)) {
            self.list(init, |this, id| {
                this.variable(id, (id != *first).then_some(*first))
            })
        } else {
            self.expression_list(init)
        };
        let init = self.wrap(Kind::ForInit, init);
        self.adopt(node, init);
        let end = self.leaf(Kind::Semi);
        self.adopt(node, end);
        let condition = self.list(condition.as_slice(), Self::expression);
        let condition = self.wrap(Kind::ForCondition, condition);
        self.adopt(node, condition);
        let end = self.leaf(Kind::Semi);
        self.adopt(node, end);
        let update = self.expression_list(update);
        let update = self.wrap(Kind::ForIterator, update);
        self.adopt(node, update);
        let close = self.leaf(Kind::Rparen);
        self.adopt(node, close);
        let body = self.statement(body);
        self.adopt(node, body);
        node
    }

    fn expression_list(&mut self, ids: &[Id]) -> Run {
        if ids.is_empty() {
            return Run::default();
        }
        let list = self.list(ids, |this, id| match this.data(id) {
            Data::ExpressionStatement { expr } => this.expression(*expr),
            _ => this.expression(id),
        });
        self.wrap(Kind::Elist, list)
    }

    fn try_statement(
        &mut self,
        resources: &[Id],
        block: Id,
        catches: &[Id],
        finally: Option<Id>,
    ) -> Run {
        let node = self.leaf(Kind::LiteralTry);
        if !resources.is_empty() {
            let mut run = self.leaf(Kind::Lparen);
            let list = self.joined(resources, Kind::Semi, Self::resource);
            let list = self.wrap(Kind::Resources, list);
            self.then(&mut run, list);
            let next = self.accept(TokenKind::Semicolon);
            self.then(&mut run, next);
            let next = self.leaf(Kind::Rparen);
            self.then(&mut run, next);
            let resources = self.wrap(Kind::ResourceSpecification, run);
            self.adopt(node, resources);
        }
        let block = self.statement(block);
        self.adopt(node, block);
        for catch in catches {
            let Data::Catch { param, block } = self.data(*catch) else {
                continue;
            };
            let catch = self.leaf(Kind::LiteralCatch);
            let open = self.leaf(Kind::Lparen);
            self.adopt(catch, open);
            let param = self.parameter(*param, Kind::ParameterDef);
            self.adopt(catch, param);
            let close = self.leaf(Kind::Rparen);
            self.adopt(catch, close);
            let block = self.statement(*block);
            self.adopt(catch, block);
            self.adopt(node, catch);
        }
        if let Some(finally) = finally {
            let word = self.leaf(Kind::LiteralFinally);
            let block = self.statement(finally);
            self.adopt(word, block);
            self.adopt(node, word);
        }
        node
    }

    fn resource(&mut self, id: Id) -> Run {
        let resource = match self.data(id) {
            Data::Variable(_) => {
                let node = self.variable(id, None);
                if let Some(head) = node.head() {
                    self.nodes[head.0 as usize].kind = Kind::Resource;
                }
                return node;
            }
            Data::ExpressionStatement { expr } => self.operand(*expr),
            _ => self.operand(id),
        };
        self.wrap(Kind::Resource, resource)
    }

    fn switch(&mut self, selector: Id, cases: &[Id]) -> Run {
        let node = self.leaf(Kind::LiteralSwitch);
        self.header(node, selector);
        let open = self.leaf(Kind::Lcurly);
        self.adopt(node, open);
        let mut group = Run::default();
        for case in cases {
            let Data::Case {
                labels,
                guard,
                rule,
                statements,
                body,
            } = self.data(*case)
            else {
                continue;
            };
            let label = self.label(labels, *guard);
            if *rule {
                let mut run = label;
                let next = self.leaf(Kind::Lambda);
                self.then(&mut run, next);
                let next = match (body, statements.as_slice()) {
                    (_, [statement]) => self.statement(*statement),
                    (Some(body), _) => {
                        let run = self.statement(*body);
                        if run.0.is_none() {
                            let run = self.expression(*body);
                            let end = self.accept(TokenKind::Semicolon);
                            self.join(run, end)
                        } else {
                            run
                        }
                    }
                    _ => Run::default(),
                };
                self.then(&mut run, next);
                let rule = self.wrap(Kind::SwitchRule, run);
                self.adopt(node, rule);
                continue;
            }
            let colon = self.leaf(Kind::Colon);
            self.adopt(label, colon);
            self.then(&mut group, label);
            if !statements.is_empty() {
                let list = self.statements(statements);
                let list = self.wrap(Kind::Slist, list);
                self.then(&mut group, list);
                let whole = self.wrap(Kind::CaseGroup, group);
                self.adopt(node, whole);
                group = Run::default();
            }
        }
        if group.0.is_some() {
            let whole = self.wrap(Kind::CaseGroup, group);
            self.adopt(node, whole);
        }
        let close = self.leaf(Kind::Rcurly);
        self.adopt(node, close);
        node
    }

    fn label(&mut self, labels: &[Id], guard: Option<Id>) -> Run {
        if self.text() == "default" {
            return self.leaf(Kind::LiteralDefault);
        }
        let node = self.leaf(Kind::LiteralCase);
        let label = self.list(labels, |this, id| match this.data(id) {
            Data::ConstantCaseLabel { expr } => this.expression(*expr),
            Data::PatternCaseLabel { pattern } => this.pattern(*pattern),
            _ => this.leaf(Kind::LiteralDefault),
        });
        if let Some(guard) = guard {
            let when = self.leaf(Kind::LiteralWhen);
            self.adopt(when, label);
            let guard = self.expression(guard);
            self.adopt(when, guard);
            let pattern = self.wrap(Kind::PatternDef, when);
            self.adopt(node, pattern);
        } else {
            self.adopt(node, label);
        }
        node
    }

    fn pattern(&mut self, id: Id) -> Run {
        match self.data(id) {
            Data::BindingPattern { variable } => {
                self.parameter(*variable, Kind::PatternVariableDef)
            }
            Data::DeconstructionPattern {
                deconstructor,
                patterns,
            } => {
                let mut run = self.wrap(Kind::Modifiers, Run::default());
                let next = self.type_node(*deconstructor);
                self.then(&mut run, next);
                let next = self.leaf(Kind::Lparen);
                self.then(&mut run, next);
                let next = self.list(patterns, Self::pattern);
                let next = self.wrap(Kind::RecordPatternComponents, next);
                self.then(&mut run, next);
                let next = self.leaf(Kind::Rparen);
                self.then(&mut run, next);
                self.wrap(Kind::RecordPatternDef, run)
            }
            Data::AnyPattern => self.leaf(Kind::UnnamedPatternDef),
            _ => self.type_node(id),
        }
    }

    fn expression(&mut self, id: Id) -> Run {
        let run = self.operand(id);
        if matches!(self.data(id), Data::Lambda { .. }) {
            run
        } else {
            self.wrap(Kind::Expr, run)
        }
    }

    fn unary(&mut self, kind: Kind, expr: Id) -> Run {
        let node = self.leaf(kind);
        let expr = self.operand(expr);
        self.adopt(node, expr);
        node
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one flat table of cases reads best in one place"
    )]
    fn operand(&mut self, id: Id) -> Run {
        match self.data(id) {
            Data::Parenthesized { expr } => {
                let mut run = self.leaf(Kind::Lparen);
                let next = self.operand(*expr);
                self.then(&mut run, next);
                let next = self.leaf(Kind::Rparen);
                self.join(run, next)
            }
            Data::Binary { .. } => self.binary(id),
            Data::Assignment { target, value } | Data::CompoundAssignment { target, value, .. } => {
                let left = self.operand(*target);
                let node = self.token();
                self.adopt(node, left);
                let right = self.operand(*value);
                self.adopt(node, right);
                node
            }
            Data::Unary { op, expr } => match op {
                UnaryOp::Plus => self.unary(Kind::UnaryPlus, *expr),
                UnaryOp::Minus => self.unary(Kind::UnaryMinus, *expr),
                UnaryOp::Not => self.unary(Kind::Lnot, *expr),
                UnaryOp::Complement => self.unary(Kind::Bnot, *expr),
                UnaryOp::PreIncrement => self.unary(Kind::Inc, *expr),
                UnaryOp::PreDecrement => self.unary(Kind::Dec, *expr),
                UnaryOp::PostIncrement | UnaryOp::PostDecrement => {
                    let expr = self.operand(*expr);
                    let node = self.leaf(if *op == UnaryOp::PostIncrement {
                        Kind::PostInc
                    } else {
                        Kind::PostDec
                    });
                    self.adopt(node, expr);
                    node
                }
            },
            Data::Conditional {
                condition,
                then,
                otherwise,
            } => {
                let condition = self.operand(*condition);
                let node = self.leaf(Kind::Question);
                self.adopt(node, condition);
                let then = self.operand(*then);
                self.adopt(node, then);
                let colon = self.leaf(Kind::Colon);
                self.adopt(node, colon);
                let otherwise = self.operand(*otherwise);
                self.adopt(node, otherwise);
                node
            }
            Data::TypeCast { ty, expr } => {
                let node = self.leaf(Kind::Typecast);
                let ty = match self.data(*ty) {
                    Data::IntersectionType { bounds } => {
                        self.joined(bounds, Kind::TypeExtensionAnd, Self::type_node)
                    }
                    _ => self.type_node(*ty),
                };
                self.adopt(node, ty);
                let close = self.leaf(Kind::Rparen);
                self.adopt(node, close);
                let expr = self.operand(*expr);
                self.adopt(node, expr);
                node
            }
            Data::InstanceOf { expr, target } => {
                let expr = self.operand(*expr);
                let node = self.leaf(Kind::LiteralInstanceof);
                self.adopt(node, expr);
                let target = self.pattern(*target);
                self.adopt(node, target);
                node
            }
            Data::MemberSelect { expr, .. } => {
                let left = self.operand(*expr);
                self.select(left)
            }
            Data::MethodInvocation {
                select,
                args,
                type_args,
            } => self.call(*select, type_args, args),
            Data::NewClass { .. } => self.new_class(id),
            Data::NewArray { .. } => self.new_array(id),
            Data::ArrayAccess { expr, index } => {
                let expr = self.operand(*expr);
                let node = self.leaf(Kind::IndexOp);
                self.adopt(node, expr);
                let index = self.expression(*index);
                self.adopt(node, index);
                let close = self.leaf(Kind::Rbrack);
                self.adopt(node, close);
                node
            }
            Data::Lambda { params, body } => self.lambda(params, *body),
            Data::MemberReference {
                expr, type_args, ..
            } => {
                let expr = match self.data(*expr) {
                    Data::ArrayType { .. } => self.ty(*expr),
                    _ => self.operand(*expr),
                };
                let node = self.leaf(Kind::MethodRef);
                self.adopt(node, expr);
                if !type_args.is_empty() {
                    let args = self.type_arguments(type_args);
                    self.adopt(node, args);
                }
                let name = self.token();
                self.adopt(node, name);
                node
            }
            Data::SwitchExpression { selector, cases } => self.switch(*selector, cases),
            Data::Literal { .. } if self.is_next(TokenKind::TextBlock) => self.text_block(),
            Data::Literal { .. } if self.text() == "-" => {
                let node = self.leaf(Kind::UnaryMinus);
                let number = self.token();
                self.adopt(node, number);
                node
            }
            Data::Identifier { .. } | Data::Literal { .. } | Data::PrimitiveType { .. } => {
                self.token()
            }
            Data::ArrayType { element } => {
                let run = self.operand(*element);
                let dimensions = self.dimensions(Run::default());
                self.follow(run, dimensions)
            }
            _ => self.ty(id),
        }
    }

    fn text_block(&mut self) -> Run {
        let Some(token) = self.peek() else {
            return Run::default();
        };
        self.at = token.end;
        let (open, close) = (token.start + 3, token.end - 3);
        let node = self.new_node(Kind::TextBlockLiteralBegin, token.start, open);
        let content = self.new_node(Kind::TextBlockContent, open, close);
        self.adopt(node, content);
        let end = self.new_node(Kind::TextBlockLiteralEnd, close, token.end);
        self.adopt(node, end);
        node
    }

    fn binary(&mut self, id: Id) -> Run {
        let mut rights = Vec::new();
        let mut left = id;
        while let Data::Binary {
            left: next, right, ..
        } = self.data(left)
        {
            rights.push(*right);
            left = *next;
        }
        let mut run = self.operand(left);
        for right in rights.into_iter().rev() {
            let node = self.token();
            self.adopt(node, run);
            let right = self.operand(right);
            self.adopt(node, right);
            run = node;
        }
        run
    }

    fn select(&mut self, left: Run) -> Run {
        let node = self.leaf(Kind::Dot);
        self.adopt(node, left);
        let annotations = self.type_annotations();
        self.adopt(node, annotations);
        let name = self.token();
        self.adopt(node, name);
        node
    }

    fn call(&mut self, select: Id, type_args: &[Id], args: &[Id]) -> Run {
        let name = match self.data(select) {
            Data::MemberSelect { expr, name } => {
                let left = self.operand(*expr);
                if *name == "super" || *name == "this" {
                    let dot = self.leaf(Kind::Dot);
                    let left = self.join(left, dot);
                    return self.constructor_call(left, type_args, args);
                }
                let node = self.leaf(Kind::Dot);
                self.adopt(node, left);
                if !type_args.is_empty() {
                    let types = self.type_arguments(type_args);
                    self.adopt(node, types);
                }
                let name = self.token();
                self.adopt(node, name);
                node
            }
            Data::Identifier { name } if *name == "super" || *name == "this" => {
                return self.constructor_call(Run::default(), type_args, args);
            }
            _ => self.operand(select),
        };
        let node = self.leaf(Kind::MethodCall);
        self.adopt(node, name);
        let args = self.list(args, Self::expression);
        let args = self.wrap(Kind::Elist, args);
        self.adopt(node, args);
        let close = self.leaf(Kind::Rparen);
        self.adopt(node, close);
        node
    }

    fn constructor_call(&mut self, mut run: Run, type_args: &[Id], args: &[Id]) -> Run {
        if !type_args.is_empty() {
            let types = self.type_arguments(type_args);
            self.then(&mut run, types);
        }
        let node = self.leaf(if self.text() == "super" {
            Kind::SuperCtorCall
        } else {
            Kind::CtorCall
        });
        let args = self.arguments(args);
        self.then(&mut run, args);
        let end = self.accept(TokenKind::Semicolon);
        self.then(&mut run, end);
        self.adopt(node, run);
        node
    }

    fn new_class(&mut self, id: Id) -> Run {
        let Data::NewClass {
            enclosing,
            type_args,
            ty,
            args,
            body,
        } = self.data(id)
        else {
            return Run::default();
        };
        let outer = enclosing.map(|enclosing| {
            let left = self.operand(enclosing);
            let node = self.leaf(Kind::Dot);
            self.adopt(node, left);
            node
        });
        let node = self.leaf(Kind::LiteralNew);
        if !type_args.is_empty() {
            let types = self.type_arguments(type_args);
            self.adopt(node, types);
        }
        let ty = self.ty(*ty);
        self.adopt(node, ty);
        let args = self.arguments(args);
        self.adopt(node, args);
        if let Some(body) = body
            && let Data::Class(class) = self.data(*body)
        {
            let block = self.object_block(class);
            self.adopt(node, block);
        }
        let Some(outer) = outer else {
            return node;
        };
        self.adopt(outer, node);
        outer
    }

    fn new_array(&mut self, id: Id) -> Run {
        let Data::NewArray {
            ty,
            dimensions,
            initializers,
            ..
        } = self.data(id)
        else {
            return Run::default();
        };
        let Some(ty) = ty else {
            return self.initializer(id);
        };
        let mut element = *ty;
        while let Data::ArrayType { element: inner } | Data::AnnotatedType { ty: inner, .. } =
            self.data(element)
        {
            element = *inner;
        }
        let node = self.leaf(Kind::LiteralNew);
        let ty = self.ty(element);
        self.adopt(node, ty);
        for dimension in dimensions {
            let annotations = self.type_annotations();
            self.adopt(node, annotations);
            let open = self.leaf(Kind::ArrayDeclarator);
            let size = self.expression(*dimension);
            self.adopt(open, size);
            let close = self.leaf(Kind::Rbrack);
            self.adopt(open, close);
            self.adopt(node, open);
        }
        let rest = self.empty_dimensions();
        self.adopt(node, rest);
        if let Some(values) = initializers {
            let values = self.array(Kind::ArrayInit, values, Self::initializer);
            self.adopt(node, values);
        }
        node
    }

    fn empty_dimensions(&mut self) -> Run {
        let mut run = Run::default();
        loop {
            let annotations = self.type_annotations();
            self.then(&mut run, annotations);
            let tokens = &self.file.lexed.tokens;
            let index = tokens.partition_point(|token| token.end <= self.at);
            let is_empty = matches!(
                tokens.get(index..index + 2),
                Some([open, close])
                    if open.kind == TokenKind::LeftBracket && close.kind == TokenKind::RightBracket
            );
            if !is_empty {
                return run;
            }
            let node = self.leaf(Kind::ArrayDeclarator);
            let close = self.leaf(Kind::Rbrack);
            self.adopt(node, close);
            self.then(&mut run, node);
        }
    }

    fn lambda(&mut self, params: &[Id], body: Id) -> Run {
        let before = if self.is_next(TokenKind::LeftParen) {
            let mut run = self.leaf(Kind::Lparen);
            let params = self.list(params, |this, id| this.parameter(id, Kind::ParameterDef));
            let params = self.wrap(Kind::Parameters, params);
            self.then(&mut run, params);
            let close = self.leaf(Kind::Rparen);
            self.join(run, close)
        } else {
            self.leaf(Kind::Ident)
        };
        let node = self.leaf(Kind::Lambda);
        self.adopt(node, before);
        let body = match self.data(body) {
            Data::Block { statements, .. } => self.block(statements),
            _ => self.expression(body),
        };
        self.adopt(node, body);
        node
    }
}

#[expect(
    clippy::match_same_arms,
    reason = "arms are listed by meaning and keep their order"
)]
fn kind_of(token: Token, text: &str) -> Kind {
    match token.kind {
        TokenKind::Keyword(keyword) => keyword_kind(keyword, text),
        TokenKind::IntLiteral => Kind::NumInt,
        TokenKind::LongLiteral => Kind::NumLong,
        TokenKind::FloatLiteral => Kind::NumFloat,
        TokenKind::DoubleLiteral if text.ends_with(['d', 'D']) => Kind::NumDouble,
        TokenKind::DoubleLiteral => Kind::NumFloat,
        TokenKind::CharLiteral => Kind::CharLiteral,
        TokenKind::StringLiteral => Kind::StringLiteral,
        TokenKind::True => Kind::LiteralTrue,
        TokenKind::False => Kind::LiteralFalse,
        TokenKind::Null => Kind::LiteralNull,
        TokenKind::LeftParen => Kind::Lparen,
        TokenKind::RightParen => Kind::Rparen,
        TokenKind::LeftBrace => Kind::Lcurly,
        TokenKind::RightBrace => Kind::Rcurly,
        TokenKind::LeftBracket => Kind::ArrayDeclarator,
        TokenKind::RightBracket => Kind::Rbrack,
        TokenKind::Semicolon => Kind::Semi,
        TokenKind::Comma => Kind::Comma,
        TokenKind::Dot => Kind::Dot,
        TokenKind::Ellipsis => Kind::Ellipsis,
        TokenKind::At => Kind::At,
        TokenKind::DoubleColon => Kind::MethodRef,
        TokenKind::Arrow => Kind::Lambda,
        TokenKind::Assign => Kind::Assign,
        TokenKind::Operator => operator_kind(text),
        TokenKind::Identifier if text == "sealed" => Kind::LiteralSealed,
        _ => Kind::Ident,
    }
}

fn operator_kind(text: &str) -> Kind {
    match text {
        "+=" => Kind::PlusAssign,
        "-=" => Kind::MinusAssign,
        "*=" => Kind::StarAssign,
        "/=" => Kind::DivAssign,
        "%=" => Kind::ModAssign,
        ">>=" => Kind::SrAssign,
        ">>>=" => Kind::BsrAssign,
        "<<=" => Kind::SlAssign,
        "&=" => Kind::BandAssign,
        "^=" => Kind::BxorAssign,
        "|=" => Kind::BorAssign,
        "||" => Kind::Lor,
        "&&" => Kind::Land,
        "|" => Kind::Bor,
        "^" => Kind::Bxor,
        "&" => Kind::Band,
        "!=" => Kind::NotEqual,
        "==" => Kind::Equal,
        "<" => Kind::Lt,
        ">" => Kind::Gt,
        "<=" => Kind::Le,
        ">=" => Kind::Ge,
        "<<" => Kind::Sl,
        ">>" => Kind::Sr,
        ">>>" => Kind::Bsr,
        "+" => Kind::Plus,
        "-" => Kind::Minus,
        "*" => Kind::Star,
        "/" => Kind::Div,
        "%" => Kind::Mod,
        "++" => Kind::Inc,
        "--" => Kind::Dec,
        "!" => Kind::Lnot,
        "~" => Kind::Bnot,
        "?" => Kind::Question,
        _ => Kind::Colon,
    }
}

fn keyword_kind(keyword: Keyword, text: &str) -> Kind {
    match keyword {
        Keyword::Abstract => Kind::Abstract,
        Keyword::Final => Kind::Final,
        Keyword::Strictfp => Kind::Strictfp,
        Keyword::Enum => Kind::Enum,
        _ => {
            let name = format!("LITERAL_{}", text.to_ascii_uppercase());
            Kind::parse(&name).unwrap_or(Kind::Ident)
        }
    }
}
