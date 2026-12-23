/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use super::types::{Dims, TypeWithDims};
use super::{
    BlankLine, Class, ClassKind, Data, Declares, Direction, Id, TYPE_ANNOTATIONS, Visitor, ZERO,
};
use crate::ast::{Method, Variable};
use crate::layout::{Break, BreakMode, Indent};

pub(super) struct Declaration<'s> {
    pub declares: Declares,
    pub direction: Direction,
    pub modifiers: Option<Id>,
    pub ty: Option<Id>,
    pub name: &'s str,
    pub equals: &'static str,
    pub init: Option<Id>,
    pub trailing: Option<&'static str>,
    pub receiver: Option<Id>,
    pub with_dims: Option<TypeWithDims>,
}

impl<'a, 's> Visitor<'a, 's> {
    pub(super) fn visit_top_level(&mut self, id: Id, data: &'a Data<'s>) {
        match data {
            Data::CompilationUnit {
                package,
                imports,
                types,
                module,
            } => {
                self.record_markdown(id);
                self.visit_compilation_unit(*package, imports, types, *module);
            }
            Data::Import {
                is_static,
                is_module,
                name,
            } => {
                self.check_type_annotation(*name);
                self.sync(id);
                self.token("import");
                self.builder.space();
                if *is_module {
                    self.token("module");
                    self.builder.space();
                }
                if *is_static {
                    self.token("static");
                    self.builder.space();
                }
                self.visit_name(*name);
                self.token(";");
            }
            Data::Module {
                annotations,
                open,
                name,
                directives,
                ..
            } => {
                self.record_markdown(id);
                for annotation in annotations {
                    self.scan(*annotation);
                    self.builder.forced_break();
                }
                if *open {
                    self.token("open");
                    self.builder.space();
                }
                self.token("module");
                self.builder.space();
                self.scan(*name);
                self.builder.space();
                self.visit_directives(directives);
            }
            Data::Requires { name } => {
                self.token("requires");
                self.builder.space();
                while matches!(self.builder.peek(), "static" | "transitive") {
                    let word = self.builder.peek();
                    if word == "transitive" && self.builder.peek_at(1) == ";" {
                        break;
                    }
                    self.token(word);
                    self.builder.space();
                }
                self.scan(*name);
                self.token(";");
            }
            Data::Exports { name, targets } => {
                self.visit_directive("exports", "to", *name, targets.as_deref());
            }
            Data::Opens { name, targets } => {
                self.visit_directive("opens", "to", *name, targets.as_deref());
            }
            Data::Provides {
                name,
                implementations,
            } => self.visit_directive("provides", "with", *name, Some(implementations)),
            Data::Uses { name } => {
                self.token("uses");
                self.builder.space();
                self.scan(*name);
                self.token(";");
            }
            _ => {}
        }
    }

    #[expect(
        clippy::useless_let_if_seq,
        reason = "the statements read in the order they apply"
    )]
    fn visit_compilation_unit(
        &mut self,
        package: Option<Id>,
        imports: &[Id],
        types: &[Id],
        module: Option<Id>,
    ) {
        let mut after_first = false;
        if let Some(package) = package
            && let Data::Package {
                annotations, name, ..
            } = self.data(package)
        {
            self.mark();
            self.visit_package(*name, annotations);
            self.builder.forced_break();
            after_first = true;
        }
        self.drop_empty_declarations();
        if !imports.is_empty() {
            if after_first {
                self.blank_line(BlankLine::Yes);
            }
            for import in imports {
                self.mark();
                self.blank_line(BlankLine::Preserve);
                self.scan(*import);
                self.builder.forced_break();
            }
            after_first = true;
        }
        self.drop_empty_declarations();
        for ty in types {
            if after_first {
                self.blank_line(BlankLine::Yes);
            }
            self.mark();
            self.scan(*ty);
            self.builder.forced_break();
            after_first = true;
            self.drop_empty_declarations();
        }
        if let Some(module) = module {
            if after_first {
                self.blank_line(BlankLine::Yes);
            }
            self.mark();
            if let Data::Module { .. } = self.data(module) {
                let data = self.data(module);
                self.visit_top_level(module, data);
            }
            self.builder.forced_break();
        }
        self.mark();
    }

    fn visit_package(&mut self, name: Id, annotations: &[Id]) {
        for annotation in annotations {
            self.builder.forced_break();
            self.scan(*annotation);
        }
        if !annotations.is_empty() {
            self.builder.forced_break();
        }
        self.builder.open(self.plus(4));
        self.token("package");
        self.builder.space();
        self.visit_name(name);
        self.builder.close();
        self.token(";");
    }

    fn check_type_annotation(&mut self, import: Id) {
        let Data::MemberSelect { expr, name } = self.data(import) else {
            return;
        };
        let mut package = Vec::new();
        let mut at = *expr;
        loop {
            match self.data(at) {
                Data::MemberSelect { expr, name } => {
                    package.push(*name);
                    at = *expr;
                }
                Data::Identifier { name } => {
                    package.push(name);
                    break;
                }
                _ => return,
            }
        }
        package.reverse();
        let known = TYPE_ANNOTATIONS
            .iter()
            .any(|(known, simple)| simple == name && known.split('.').eq(package.iter().copied()));
        if known {
            _ = self.type_annotation_names.insert(name);
        }
    }

    fn visit_name(&mut self, id: Id) {
        if let Data::MemberSelect { expr, name } = self.data(id) {
            self.visit_name(*expr);
            self.token(".");
            self.token(name);
        } else if let Data::Identifier { name } = self.data(id) {
            self.token(name);
        }
    }

    fn visit_directives(&mut self, directives: &[Id]) {
        if directives.is_empty() {
            self.open_brace();
            self.blank_line(BlankLine::No);
            self.close_brace();
            return;
        }
        self.builder.open(self.plus(2));
        self.token("{");
        self.builder.forced_break();
        let mut previous = None;
        for directive in directives {
            self.mark();
            let kind = std::mem::discriminant(self.data(*directive));
            let changed = previous.is_some_and(|previous| previous != kind);
            self.blank_line(if changed {
                BlankLine::Yes
            } else {
                BlankLine::No
            });
            self.builder.forced_break();
            self.scan(*directive);
            previous = Some(kind);
        }
        self.builder.close();
        self.builder.forced_break();
        self.mark();
        self.token("}");
    }

    fn visit_directive(&mut self, word: &str, separator: &str, name: Id, items: Option<&[Id]>) {
        self.token(word);
        self.builder.space();
        self.scan(name);
        let Some(items) = items else {
            self.token(";");
            return;
        };
        self.builder.open(self.plus(4));
        self.builder.space();
        self.token(separator);
        self.builder.forced_break();
        for (at, item) in items.iter().enumerate() {
            if at > 0 {
                self.token(",");
                self.builder.forced_break();
            }
            self.scan(*item);
        }
        self.token(";");
        self.builder.close();
    }

    pub(super) fn visit_class(&mut self, id: Id, class: &'a Class<'s>) {
        if class.kind == ClassKind::Implicit {
            self.builder.open(self.plus(-2));
            self.body_declarations(&class.members, false, true);
            self.builder.close();
            return;
        }
        self.record_markdown(id);
        self.sync(id);
        match class.kind {
            ClassKind::Annotation => self.visit_annotation_type(class),
            ClassKind::Enum => self.visit_enum(class),
            ClassKind::Record => self.visit_record(class),
            _ => self.visit_class_declaration(class),
        }
    }

    fn visit_annotation_type(&mut self, class: &Class<'s>) {
        self.builder.open(ZERO);
        self.type_declaration_modifiers(class.modifiers);
        self.builder.open(ZERO);
        self.token("@");
        self.token("interface");
        self.builder.break_op(" ");
        self.token(class.name);
        self.builder.close();
        self.builder.close();
        self.body_declarations(&class.members, true, true);
        self.builder.guess_token(";");
    }

    fn visit_class_declaration(&mut self, class: &Class<'s>) {
        self.type_declaration_modifiers(class.modifiers);
        let interface = class.kind == ClassKind::Interface;
        self.token(if interface { "interface" } else { "class" });
        self.builder.space();
        self.token(class.name);
        if !class.type_params.is_empty() {
            self.token("<");
        }
        self.builder.open(self.plus(4));
        if !class.type_params.is_empty() {
            let more = class.extends.is_some()
                || !class.implements.is_empty()
                || !class.permits.is_empty();
            self.type_parameters_rest(&class.type_params, more);
        }
        if let Some(extends) = class.extends {
            self.builder.break_to_fill(" ");
            self.token("extends");
            self.builder.space();
            self.scan(extends);
        }
        let word = if interface { "extends" } else { "implements" };
        self.class_type_list(word, &class.implements);
        self.class_type_list("permits", &class.permits);
        self.builder.close();
        self.body_declarations(&class.members, true, true);
        self.drop_empty_declarations();
    }

    fn class_type_list(&mut self, word: &str, types: &[Id]) {
        if types.is_empty() {
            return;
        }
        self.builder.break_to_fill(" ");
        self.builder
            .open(if types.len() > 1 { self.plus(4) } else { ZERO });
        self.token(word);
        self.builder.space();
        self.separated(types, ",", " ");
        self.builder.close();
    }

    fn visit_record(&mut self, class: &Class<'s>) {
        self.type_declaration_modifiers(class.modifiers);
        self.token("record");
        self.builder.space();
        self.token(class.name);
        if !class.type_params.is_empty() {
            self.token("<");
        }
        self.builder.open(self.plus(4));
        if !class.type_params.is_empty() {
            self.type_parameters_rest(&class.type_params, !class.implements.is_empty());
        }
        self.token("(");
        if !class.record_components.is_empty() {
            self.builder.break_to_fill("");
        }
        self.visit_formals(None, &class.record_components);
        self.token(")");
        self.class_type_list("implements", &class.implements);
        self.builder.close();
        self.body_declarations(&class.members, true, true);
        self.drop_empty_declarations();
    }

    fn visit_enum(&mut self, class: &Class<'s>) {
        self.builder.open(ZERO);
        self.type_declaration_modifiers(class.modifiers);
        self.builder.open(self.plus(4));
        self.token("enum");
        self.builder.break_op(" ");
        self.token(class.name);
        self.builder.close();
        self.builder.close();
        if !class.implements.is_empty() {
            self.builder.open(self.plus(4));
            self.builder.break_op(" ");
            self.builder.open(self.plus(4));
            self.token("implements");
            self.builder.break_op(" ");
            self.builder.open(ZERO);
            for (at, ty) in class.implements.iter().enumerate() {
                if at > 0 {
                    self.token(",");
                    self.builder.break_to_fill(" ");
                }
                self.scan(*ty);
            }
            self.builder.close();
            self.builder.close();
            self.builder.close();
        }
        self.builder.space();
        self.open_brace();
        let (constants, members): (Vec<Id>, Vec<Id>) = class.members.iter().partition(
            |member| matches!(self.data(**member), Data::Variable(variable) if variable.enum_constant),
        );
        if constants.is_empty() && members.is_empty() {
            self.visit_empty_enum();
        } else {
            self.visit_enum_body(&constants, &members);
        }
        self.builder.guess_token(";");
    }

    #[expect(
        clippy::branches_sharing_code,
        reason = "each branch keeps its whole sequence together"
    )]
    fn visit_empty_enum(&mut self) {
        if self.builder.peek() == ";" {
            self.builder.open(self.plus(2));
            self.builder.forced_break();
            self.token(";");
            self.builder.forced_break();
            self.drop_empty_declarations();
            self.builder.close();
            self.builder.open(ZERO);
            self.builder.forced_break();
            self.blank_line(BlankLine::No);
            self.close_brace();
            self.builder.close();
        } else {
            self.builder.open(ZERO);
            self.blank_line(BlankLine::No);
            self.token("}");
            self.builder.close();
        }
    }

    fn visit_enum_body(&mut self, constants: &[Id], members: &[Id]) {
        self.builder.open(self.plus(2));
        self.blank_line(BlankLine::No);
        self.builder.forced_break();
        self.builder.open(ZERO);
        for (at, constant) in constants.iter().enumerate() {
            if at > 0 {
                self.token(",");
                self.builder.forced_break();
                self.blank_line(BlankLine::Preserve);
            }
            self.mark();
            self.visit_enum_constant(*constant);
        }
        if self.builder.peek() == "," {
            self.token(",");
            self.builder.forced_break();
        }
        self.builder.close();
        self.builder.close();
        if self.builder.peek() == ";" {
            self.builder.open(self.plus(2));
            self.builder.fence_comments();
            self.token(";");
            self.builder.forced_break();
            self.drop_empty_declarations();
            self.builder.close();
        }
        self.builder.open(ZERO);
        self.body_declarations(members, false, false);
        self.builder.forced_break();
        self.blank_line(BlankLine::No);
        self.mark();
        self.close_brace();
        self.builder.close();
    }

    fn visit_enum_constant(&mut self, id: Id) {
        self.record_markdown(id);
        let Data::Variable(constant) = self.data(id) else {
            return;
        };
        for annotation in self.annotations_of(constant.modifiers) {
            self.scan(*annotation);
            self.builder.forced_break();
        }
        self.token(constant.name);
        let Some(init) = constant.init else { return };
        let Data::NewClass { args, body, .. } = self.data(init) else {
            return;
        };
        if args.is_empty() {
            self.builder.guess_token("(");
            self.builder.guess_token(")");
        } else {
            if body.is_some() {
                self.do_not_hug(init);
            }
            self.add_arguments(args, self.plus(4), ZERO);
        }
        if let Some(class) = body.and_then(|body| self.class_body(body)) {
            self.body_declarations(&class.members, true, true);
        }
    }

    fn fragments<'i>(&self, items: &'i [Id]) -> Option<(&'i [Id], &'i [Id])> {
        let is_variable = |id: Id| matches!(self.data(id), Data::Variable(_));
        let (first, rest) = items.split_first()?;
        if !is_variable(*first) {
            return None;
        }
        let start = self.node(*first).start;
        let more = rest
            .iter()
            .take_while(|id| is_variable(**id) && self.node(**id).start == start)
            .count();
        items.split_at_checked(1 + more)
    }

    pub(super) fn body_declarations(&mut self, members: &[Id], braces: bool, first: bool) {
        if members.is_empty() {
            if braces {
                self.builder.space();
                self.open_brace();
                self.blank_line(BlankLine::No);
                self.builder.open(ZERO);
                if self.builder.peek() == ";" {
                    self.builder.open(self.plus(2));
                    self.drop_empty_declarations();
                    self.builder.close();
                    self.builder.forced_break();
                }
                self.close_brace();
                self.builder.close();
            }
            return;
        }
        if braces {
            self.builder.space();
            self.open_brace();
            self.builder.open(ZERO);
        }
        self.builder.open(self.plus(2));
        let mut first = first;
        let mut last_had_blank = false;
        let mut rest = members;
        while let Some((&member, after)) = rest.split_first() {
            self.drop_empty_declarations();
            self.builder.forced_break();
            let variable = match self.data(member) {
                Data::Variable(variable) => Some(variable),
                _ => None,
            };
            let gets_blank = variable.is_none() || self.javadoc_position(member).is_some();
            if first {
                self.blank_line(BlankLine::Preserve);
            } else if gets_blank || last_had_blank {
                self.blank_line(BlankLine::Yes);
            }
            self.mark();
            if let Some(variable) = variable
                && let Some((group, after)) = self.fragments(rest)
            {
                let direction = self.field_annotation_direction(variable.modifiers);
                self.visit_variables(group, Declares::Field, direction);
                rest = after;
            } else {
                self.scan(member);
                rest = after;
            }
            first = false;
            last_had_blank = gets_blank;
        }
        self.drop_empty_declarations();
        self.builder.forced_break();
        self.builder.close();
        self.builder.forced_break();
        self.mark();
        if braces {
            self.blank_line(BlankLine::No);
            self.close_brace();
            self.builder.close();
        }
    }

    pub(super) fn visit_statements(&mut self, statements: &[Id]) {
        self.drop_empty_declarations();
        let mut rest = statements;
        while let Some((&statement, after)) = rest.split_first() {
            self.builder.forced_break();
            if rest.len() < statements.len() {
                self.blank_line(BlankLine::Preserve);
            }
            self.mark();
            if let Data::Variable(variable) = self.data(statement)
                && let Some((group, after)) = self.fragments(rest)
            {
                let direction = self.local_annotation_direction(variable.modifiers);
                self.visit_variables(group, Declares::Other, direction);
                rest = after;
            } else {
                self.scan(statement);
                rest = after;
            }
        }
    }

    pub(super) fn visit_variables(
        &mut self,
        fragments: &[Id],
        declares: Declares,
        direction: Direction,
    ) {
        let [id] = fragments else {
            self.declare_many(fragments, direction);
            return;
        };
        let Data::Variable(variable) = self.data(*id) else {
            return;
        };
        if declares == Declares::Field {
            self.record_markdown(*id);
        }
        self.declare_one(Declaration {
            declares,
            direction,
            modifiers: Some(variable.modifiers),
            ty: variable.ty,
            name: variable.name,
            equals: "=",
            init: variable.init,
            trailing: Some(";"),
            receiver: None,
            with_dims: variable.ty.map(|ty| self.extract_dims(ty, true)),
        });
    }

    pub(super) fn visit_to_declare(
        &mut self,
        id: Id,
        declares: Declares,
        init: Option<Id>,
        equals: &'static str,
        trailing: Option<&'static str>,
    ) {
        self.sync(id);
        let Data::Variable(variable) = self.data(id) else {
            return;
        };
        let with_dims = variable.ty.map(|ty| self.extract_dims(ty, true));
        self.declare_one(Declaration {
            declares,
            direction: Direction::Horizontal,
            modifiers: Some(variable.modifiers),
            ty: with_dims.as_ref().and_then(|with_dims| with_dims.node),
            name: variable.name,
            equals,
            init,
            trailing,
            receiver: None,
            with_dims,
        });
    }

    pub(super) fn declare_parameter(
        &mut self,
        variable: &Variable<'s>,
        equals: &'static str,
        direction: Direction,
    ) {
        self.declare_one(Declaration {
            declares: Declares::Parameter,
            direction,
            modifiers: Some(variable.modifiers),
            ty: variable.ty,
            name: variable.name,
            equals,
            init: variable.init,
            trailing: None,
            receiver: None,
            with_dims: None,
        });
    }

    pub(super) fn visit_formals(&mut self, receiver: Option<Id>, parameters: &[Id]) {
        if receiver.is_none() && parameters.is_empty() {
            return;
        }
        self.builder.open(ZERO);
        if let Some(receiver) = receiver
            && let Data::Variable(variable) = self.data(receiver)
        {
            self.declare_one(Declaration {
                declares: Declares::Parameter,
                direction: Direction::Horizontal,
                modifiers: Some(variable.modifiers),
                ty: variable.ty,
                name: variable.name,
                equals: "",
                init: None,
                trailing: (!parameters.is_empty()).then_some(","),
                receiver: variable.receiver_name,
                with_dims: None,
            });
        }
        for (at, parameter) in parameters.iter().enumerate() {
            if at > 0 || receiver.is_some() {
                self.builder.break_op(" ");
            }
            let trailing = (at + 1 < parameters.len()).then_some(",");
            self.visit_to_declare(*parameter, Declares::Parameter, None, "=", trailing);
        }
        self.builder.close();
    }

    #[expect(
        clippy::branches_sharing_code,
        reason = "each branch keeps its whole sequence together"
    )]
    pub(super) fn declare_one(&mut self, declaration: Declaration<'s>) {
        let Declaration {
            declares,
            direction,
            modifiers,
            ty,
            name,
            equals,
            init,
            trailing,
            receiver,
            with_dims,
        } = declaration;
        let type_break = self.builder.new_tag();
        let annotation_break = self.builder.new_tag();
        let after_type = Indent::If {
            tag: type_break,
            then: 4 * self.multiplier,
            otherwise: 0,
        };
        let field = declares == Declares::Field;
        if field {
            self.blank_line(BlankLine::IfBroken(vec![annotation_break]));
        }
        let split = modifiers.map_or_default(|modifiers| {
            self.split_modifiers(modifiers, self.annotations_of(modifiers))
        });
        let indented = declares == Declares::Parameter && split.has_declaration_annotation();
        self.builder
            .open(if indented { self.plus(4) } else { ZERO });
        let annotations = self.visit_modifiers(split, direction, Some(annotation_break));
        let is_var =
            self.builder.peek() == "var" && (name != "var" || self.builder.peek_at(1) == "var");
        let has_type = ty.is_some() || is_var;
        self.builder
            .open(if has_type { self.plus(4) } else { ZERO });
        self.builder.open(ZERO);
        self.builder.open(ZERO);
        self.visit_annotations(&annotations, true);
        let (node, mut dims) =
            with_dims.map_or_default(|with_dims| (with_dims.node, with_dims.dims));
        if is_var {
            self.token("var");
        } else if let Some(node) = node {
            self.scan(node);
            self.builder.open(self.plus(4));
            self.maybe_add_dims(&mut dims);
            self.builder.close();
        } else if let Some(ty) = ty {
            self.scan(ty);
        }
        self.builder.close();
        if has_type {
            self.builder.push_break(Break {
                tag: Some(type_break),
                ..Break::new(BreakMode::Fill, " ", ZERO)
            });
        }
        self.builder.open(after_type);
        if let Some(receiver) = receiver {
            self.scan(receiver);
        } else {
            self.variable_name(name);
        }
        self.maybe_add_dims(&mut dims);
        self.builder.close();
        self.builder.close();
        if let Some(init) = init {
            self.builder.space();
            self.token(equals);
            if matches!(self.data(init), Data::NewArray { ty: None, .. }) {
                self.builder.open(self.plus(-4));
                self.builder.space();
                let data = self.data(init);
                self.visit_expression(init, data);
                self.builder.close();
            } else {
                self.builder.open(after_type);
                self.builder.break_to_fill(" ");
                self.scan(init);
                self.builder.close();
            }
        }
        if let Some(trailing) = trailing {
            self.builder.guess_token(trailing);
        }
        self.builder.close();
        self.builder.close();
        if field {
            self.blank_line(BlankLine::IfBroken(vec![annotation_break]));
        }
    }

    fn variable_name(&mut self, name: &str) {
        self.token(if name.is_empty() { "_" } else { name });
    }

    #[expect(
        clippy::useless_let_if_seq,
        reason = "the statements read in the order they apply"
    )]
    fn declare_many(&mut self, fragments: &[Id], direction: Direction) {
        let Some(Data::Variable(first)) = fragments.first().map(|id| self.data(*id)) else {
            return;
        };
        self.builder.open(ZERO);
        self.visit_and_break_modifiers(first.modifiers, direction);
        self.builder.open(self.plus(4));
        self.builder.open(ZERO);
        let mut base_dims = 0;
        if let Some(ty) = first.ty {
            let extracted = self.extract_dims(ty, true);
            if let Some(node) = extracted.node {
                self.scan(node);
            }
            let mut dims = extracted.dims;
            let before = dims.len();
            self.maybe_add_dims(&mut dims);
            base_dims = before - dims.len();
        }
        for (at, fragment) in fragments.iter().enumerate() {
            let Data::Variable(variable) = self.data(*fragment) else {
                continue;
            };
            if at > 0 {
                self.token(",");
            }
            let mut dims = Dims::new();
            if let Some(ty) = variable.ty {
                dims = self.extract_dims(ty, at == 0).dims;
                if at > 0 {
                    dims.truncate(dims.len().saturating_sub(base_dims));
                }
            }
            self.builder.break_op(" ");
            self.builder.open(ZERO);
            self.maybe_add_dims(&mut dims);
            self.variable_name(variable.name);
            self.maybe_add_dims(&mut dims);
            if let Some(init) = variable.init {
                self.builder.space();
                self.token("=");
                self.builder.open(self.plus(4));
                self.builder.break_op(" ");
                self.scan(init);
                self.builder.close();
            }
            self.builder.close();
            if at == 0 {
                self.builder.close();
            }
        }
        self.builder.close();
        self.token(";");
        self.builder.close();
    }

    #[expect(
        clippy::useless_let_if_seq,
        reason = "the statements read in the order they apply"
    )]
    pub(super) fn visit_method(&mut self, id: Id, method: &'a Method<'s>) {
        self.record_markdown(id);
        self.sync(id);
        let mut annotations = self.annotations_of(method.modifiers);
        let mut return_annotations = Vec::new();
        if let Some(first) = method.type_params.first() {
            let start = self.node(*first).start;
            let split = annotations
                .iter()
                .position(|annotation| self.node(*annotation).start > start);
            if let Some((before, after)) = split.and_then(|at| annotations.split_at_checked(at)) {
                return_annotations = after.to_vec();
                annotations = before;
            }
        }
        let split = self.split_modifiers(method.modifiers, annotations);
        let mut type_annotations = self.visit_modifiers(split, Direction::Vertical, None);
        if method.type_params.is_empty() && method.return_type.is_some() {
            return_annotations = std::mem::take(&mut type_annotations);
        }
        let mut dims = None;
        let mut return_type = None;
        if let Some(ty) = method.return_type {
            let extracted = self.extract_dims(ty, true);
            return_type = extracted.node;
            dims = Some(extracted.dims);
        } else {
            self.vertical_annotations(&std::mem::take(&mut type_annotations));
        }
        self.builder.open(self.plus(4));
        let before_name = self.builder.new_tag();
        let before_type = self.builder.new_tag();
        let if_broken = |tag| Indent::If {
            tag,
            then: 4 * self.multiplier,
            otherwise: 0,
        };
        let (after_name, after_type) = (if_broken(before_name), if_broken(before_type));
        self.builder.open(ZERO);
        let mut after_first = false;
        if !type_annotations.is_empty() {
            self.visit_annotations(&type_annotations, false);
            after_first = true;
        }
        if !method.type_params.is_empty() {
            if after_first {
                self.builder.break_to_fill(" ");
            }
            self.token("<");
            self.type_parameters_rest(&method.type_params, true);
            after_first = true;
        }
        let fill = |tag| Break {
            tag: Some(tag),
            ..Break::new(BreakMode::Fill, " ", ZERO)
        };
        if let Some(return_type) = return_type {
            if after_first {
                self.builder.push_break(fill(before_type));
            }
            after_first = true;
            self.builder.open(after_type);
            self.builder.open(ZERO);
            if !return_annotations.is_empty() {
                self.visit_annotations(&return_annotations, false);
                self.builder.break_op(" ");
            }
            self.scan(return_type);
            if let Some(dims) = &mut dims {
                self.maybe_add_dims(dims);
            }
            self.builder.close();
        }
        if after_first {
            self.builder.push_break(fill(before_name));
        }
        if return_type.is_none() {
            self.builder.open(ZERO);
        }
        let name = if method.constructor {
            self.builder.peek()
        } else {
            method.name
        };
        self.token(name);
        if !method.compact {
            self.token("(");
        }
        self.builder.close();
        self.builder.close();
        self.builder.open(after_name);
        self.builder.open(after_type);
        self.builder.open(ZERO);
        self.visit_method_signature(method, dims);
        self.builder.close();
        self.builder.close();
        self.builder.close();
        if method.body.is_some() {
            self.builder.space();
            let two = self.plus(2);
            self.builder.token_with("{", two, Some(two));
        } else {
            self.token(";");
        }
        self.builder.close();
        if let Some(body) = method.body {
            self.method_body(body);
        }
    }

    fn visit_method_signature(&mut self, method: &Method<'s>, dims: Option<Dims>) {
        if !method.compact {
            if !method.params.is_empty() || method.receiver.is_some() {
                self.builder.break_to_fill("");
                self.visit_formals(method.receiver, &method.params);
            }
            self.token(")");
        }
        if let Some(mut dims) = dims {
            self.maybe_add_dims(&mut dims);
        }
        if !method.throws.is_empty() {
            self.builder.break_to_fill(" ");
            self.builder.open(self.plus(4));
            self.token("throws");
            self.builder.break_to_fill(" ");
            self.separated(&method.throws, ",", " ");
            self.builder.close();
        }
        let Some(value) = method.default_value else {
            return;
        };
        self.builder.space();
        self.token("default");
        if matches!(self.data(value), Data::NewArray { .. }) {
            self.builder.open(self.plus(-4));
            self.builder.space();
        } else {
            self.builder.open(ZERO);
            self.builder.break_to_fill(" ");
        }
        self.scan(value);
        self.builder.close();
    }

    fn method_body(&mut self, body: Id) {
        let statements: &[Id] = match self.data(body) {
            Data::Block { statements, .. } => statements,
            _ => &[],
        };
        if statements.is_empty() {
            self.blank_line(BlankLine::No);
        } else {
            self.builder.open(self.plus(2));
            self.builder.forced_break();
            self.blank_line(BlankLine::Preserve);
            self.visit_statements(statements);
            self.builder.close();
            self.builder.forced_break();
            self.blank_line(BlankLine::No);
            self.mark();
        }
        self.close_brace();
    }
}
