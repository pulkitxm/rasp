use rasp_java::ast::{
    Ast, BinaryOp, ClassKind, Data, Flags, Id, LiteralKind, UnaryOp, WildcardKind,
};
use rasp_java::lexer::lex;
use rasp_java::parser::parse;
use rasp_java::token::{Lexed, SyntaxError, TokenKind};

const FLAGS: [(Flags, &str); 14] = [
    (Flags::PUBLIC, "public"),
    (Flags::PROTECTED, "protected"),
    (Flags::PRIVATE, "private"),
    (Flags::ABSTRACT, "abstract"),
    (Flags::DEFAULT, "default"),
    (Flags::STATIC, "static"),
    (Flags::SEALED, "sealed"),
    (Flags::NON_SEALED, "non-sealed"),
    (Flags::FINAL, "final"),
    (Flags::TRANSIENT, "transient"),
    (Flags::VOLATILE, "volatile"),
    (Flags::SYNCHRONIZED, "synchronized"),
    (Flags::NATIVE, "native"),
    (Flags::STRICTFP, "strictfp"),
];

pub(crate) fn dump(source: &str, with_tokens: bool) -> Result<String, SyntaxError> {
    let lexed = lex(source)?;
    let (ast, root) = parse(source, &lexed)?;
    let mut dump = Dump {
        ast: &ast,
        comments: lexed.comments.iter().map(|comment| comment.start).collect(),
        units: units(source),
        out: String::new(),
        depth: 0,
    };
    if with_tokens {
        dump.tokens(&lexed);
    }
    dump.node(root);
    Ok(dump.out)
}

fn units(source: &str) -> Vec<u32> {
    if source.is_ascii() {
        return Vec::new();
    }
    let mut units = Vec::with_capacity(source.len() + 1);
    let mut count = 0;
    for c in source.chars() {
        for _ in 0..c.len_utf8() {
            units.push(count);
        }
        count += u32::try_from(c.len_utf16()).unwrap_or(1);
    }
    units.push(count);
    units
}

struct Dump<'a, 's> {
    ast: &'a Ast<'s>,
    comments: Vec<u32>,
    units: Vec<u32>,
    out: String,
    depth: usize,
}

const fn binary(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Or => "||",
        BinaryOp::And => "&&",
        BinaryOp::BitOr => "|",
        BinaryOp::BitXor => "^",
        BinaryOp::BitAnd => "&",
        BinaryOp::Equal => "==",
        BinaryOp::NotEqual => "!=",
        BinaryOp::Less => "<",
        BinaryOp::LessEqual => "<=",
        BinaryOp::Greater => ">",
        BinaryOp::GreaterEqual => ">=",
        BinaryOp::ShiftLeft => "<<",
        BinaryOp::ShiftRight => ">>",
        BinaryOp::UnsignedShiftRight => ">>>",
        BinaryOp::Plus => "+",
        BinaryOp::Minus => "-",
        BinaryOp::Multiply => "*",
        BinaryOp::Divide => "/",
        BinaryOp::Remainder => "%",
    }
}

const fn unary(op: UnaryOp) -> &'static str {
    match op {
        UnaryOp::Plus => "+",
        UnaryOp::Minus => "-",
        UnaryOp::Not => "!",
        UnaryOp::Complement => "~",
        UnaryOp::PreIncrement => "++",
        UnaryOp::PreDecrement => "--",
        UnaryOp::PostIncrement => "++ post",
        UnaryOp::PostDecrement => "-- post",
    }
}

const fn literal(kind: LiteralKind) -> &'static str {
    match kind {
        LiteralKind::Int => "int",
        LiteralKind::Long => "long",
        LiteralKind::Float => "float",
        LiteralKind::Double => "double",
        LiteralKind::Char => "char",
        LiteralKind::String => "string",
        LiteralKind::TextBlock => "text",
        LiteralKind::Boolean => "boolean",
        LiteralKind::Null => "null",
    }
}

const fn class(kind: ClassKind) -> &'static str {
    match kind {
        ClassKind::Class => "class",
        ClassKind::Interface => "interface",
        ClassKind::Enum => "enum",
        ClassKind::Record => "record",
        ClassKind::Annotation => "annotation_type",
        ClassKind::Implicit => "implicit",
    }
}

const fn token(kind: TokenKind) -> &'static str {
    match kind {
        TokenKind::Identifier => "id",
        TokenKind::IntLiteral => "int",
        TokenKind::LongLiteral => "long",
        TokenKind::FloatLiteral => "float",
        TokenKind::DoubleLiteral => "double",
        TokenKind::CharLiteral => "char",
        TokenKind::StringLiteral => "string",
        TokenKind::TextBlock => "text",
        _ => "t",
    }
}

impl Dump<'_, '_> {
    fn unit(&self, offset: u32) -> u32 {
        self.units.get(offset as usize).copied().unwrap_or(offset)
    }

    fn tokens(&mut self, lexed: &Lexed) {
        let mut comments = lexed.comments.iter().peekable();
        for item in &lexed.tokens {
            while let Some(comment) = comments.next_if(|comment| comment.start < item.start) {
                self.raw("C", Some(comment.start), Some(comment.end), "");
            }
            if item.kind != TokenKind::Eof {
                self.raw(token(item.kind), Some(item.start), Some(item.end), "");
            }
        }
        for comment in comments {
            self.raw("C", Some(comment.start), Some(comment.end), "");
        }
    }

    fn line(&mut self, text: &str) {
        self.out.extend(std::iter::repeat_n(' ', self.depth));
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn raw(&mut self, kind: &str, start: Option<u32>, end: Option<u32>, attributes: &str) {
        let shown = |offset: Option<u32>| {
            offset.map_or_else(|| "_".to_owned(), |offset| self.unit(offset).to_string())
        };
        let mut text = format!("{kind} {} {}", shown(start), shown(end));
        if !attributes.is_empty() {
            text.push(' ');
            text.push_str(attributes);
        }
        self.line(&text);
    }

    fn open(&mut self, kind: &str, id: Id, attributes: &str) {
        let node = &self.ast[id];
        self.raw(kind, Some(node.start), Some(node.end), attributes);
    }

    fn list(&mut self, ids: &[Id]) {
        self.depth += 1;
        self.line(&format!("[{}", ids.len()));
        self.depth += 1;
        for &id in ids {
            self.node(id);
        }
        self.depth -= 2;
    }

    fn list_or_none(&mut self, ids: Option<&Vec<Id>>) {
        match ids {
            Some(ids) => self.list(ids),
            None => self.child(None),
        }
    }

    fn child(&mut self, id: Option<Id>) {
        self.depth += 1;
        match id {
            Some(id) => self.node(id),
            None => self.line("-"),
        }
        self.depth -= 1;
    }

    fn one(&mut self, id: Id) {
        self.child(Some(id));
    }

    fn doc(&self, doc: Option<u32>) -> String {
        doc.and_then(|index| self.comments.get(index as usize))
            .map_or_else(String::new, |&start| format!(" doc={}", self.unit(start)))
    }

    fn modifiers(&mut self, id: Id) {
        let Data::Modifiers { flags, annotations } = &self.ast[id].data else {
            return self.line("?");
        };
        let names: Vec<&str> = FLAGS
            .iter()
            .filter(|(flag, _)| flags.contains(*flag))
            .map(|(_, name)| *name)
            .collect();
        if names.is_empty() && annotations.is_empty() {
            self.raw("Modifiers", None, None, "");
        } else {
            self.open("Modifiers", id, &names.join(","));
        }
        self.list(annotations);
    }

    fn enum_constant(&mut self, init: Option<Id>) {
        let ast = self.ast;
        let Some(init) = init else {
            return self.child(None);
        };
        let Data::NewClass { ty, args, body, .. } = &ast[init].data else {
            return self.line("?");
        };
        let node = &ast[init];
        let end = (!args.is_empty() || body.is_some()).then_some(node.end);
        self.depth += 1;
        self.raw("NewClass", Some(node.start), end, "");
        self.child(None);
        self.list(&[]);
        self.depth += 1;
        if let Data::Identifier { name } = &ast[*ty].data {
            self.raw("Ident", Some(ast[*ty].start), None, &format!("'{name}'"));
        }
        self.depth -= 1;
        self.list(args);
        self.child(*body);
        self.depth -= 1;
    }

    fn node(&mut self, id: Id) {
        if !self.statement(id) && !self.expression(id) && !self.type_or_pattern(id) {
            self.declaration(id);
        }
    }

    fn chain(&mut self, id: Id) {
        let ast = self.ast;
        let depth = self.depth;
        let mut rights = Vec::new();
        let mut current = id;
        while let Data::Binary { op, left, right } = &ast[current].data {
            self.open("Binary", current, binary(*op));
            self.depth += 1;
            rights.push(*right);
            current = *left;
        }
        self.node(current);
        while let Some(right) = rights.pop() {
            self.depth = depth + rights.len() + 1;
            self.node(right);
        }
        self.depth = depth;
    }

    fn declaration(&mut self, id: Id) {
        let ast = self.ast;
        match &ast[id].data {
            Data::CompilationUnit {
                package,
                imports,
                types,
                module,
            } => {
                self.raw("Unit", None, None, "");
                self.child(*package);
                self.list(imports);
                self.list(types);
                self.child(*module);
            }
            Data::Package {
                annotations,
                name,
                doc,
            } => {
                let doc = self.doc(*doc);
                self.open("Package", id, doc.trim());
                self.list(annotations);
                self.one(*name);
            }
            Data::Import {
                is_static,
                is_module,
                name,
            } => {
                let attributes = match (is_static, is_module) {
                    (_, true) => "module",
                    (true, _) => "static",
                    _ => "",
                };
                self.open("Import", id, attributes);
                self.one(*name);
            }
            Data::Module {
                annotations,
                open,
                name,
                directives,
                doc,
            } => {
                let attributes = format!("{}{}", if *open { "open" } else { "" }, self.doc(*doc));
                self.open("Module", id, attributes.trim());
                self.list(annotations);
                self.one(*name);
                self.list(directives);
            }
            Data::Requires { name } => {
                self.open("Requires", id, "");
                self.one(*name);
            }
            Data::Uses { name } => {
                self.open("Uses", id, "");
                self.one(*name);
            }
            Data::Exports { name, targets } => {
                self.open("Exports", id, "");
                self.one(*name);
                self.list_or_none(targets.as_ref());
            }
            Data::Opens { name, targets } => {
                self.open("Opens", id, "");
                self.one(*name);
                self.list_or_none(targets.as_ref());
            }
            Data::Provides {
                name,
                implementations,
            } => {
                self.open("Provides", id, "");
                self.one(*name);
                self.list(implementations);
            }
            Data::Class(_) => self.class(id),
            Data::Method(_) => self.method(id),
            Data::Variable(_) => self.variable(id),
            Data::Modifiers { .. } => self.modifiers(id),
            Data::Annotation {
                ty,
                args,
                type_annotation,
            } => {
                self.open("Annotation", id, if *type_annotation { "type" } else { "" });
                self.one(*ty);
                self.list(args);
            }
            Data::TypeParameter {
                annotations,
                name,
                bounds,
            } => {
                self.open("TypeParameter", id, &format!("'{name}'"));
                self.list(annotations);
                self.list(bounds);
            }
            _ => self.line("UNKNOWN"),
        }
    }

    fn class(&mut self, id: Id) {
        let ast = self.ast;
        let Data::Class(data) = &ast[id].data else {
            return;
        };
        if data.kind == ClassKind::Implicit {
            self.raw("Class", Some(ast[id].start), None, "implicit");
            return self.list(&data.members);
        }
        let attributes = format!("{} '{}'{}", class(data.kind), data.name, self.doc(data.doc));
        self.open("Class", id, &attributes);
        self.one(data.modifiers);
        self.list(&data.type_params);
        self.child(data.extends);
        self.list(&data.implements);
        self.list(&data.permits);
        self.list(&data.record_components);
        self.list(&data.members);
    }

    fn method(&mut self, id: Id) {
        let ast = self.ast;
        let Data::Method(data) = &ast[id].data else {
            return;
        };
        let name = if data.constructor {
            "'<init>' ctor".to_owned()
        } else {
            format!("'{}'", data.name)
        };
        let compact = if data.compact { " compact" } else { "" };
        let doc = self.doc(data.doc);
        self.open("Method", id, &format!("{name}{compact}{doc}"));
        self.one(data.modifiers);
        self.list(&data.type_params);
        self.child(data.return_type);
        self.child(data.receiver);
        self.list(&data.params);
        self.list(&data.throws);
        self.child(data.body);
        self.child(data.default_value);
    }

    fn variable(&mut self, id: Id) {
        let ast = self.ast;
        let Data::Variable(data) = &ast[id].data else {
            return;
        };
        let constant = if data.enum_constant { " enum" } else { "" };
        let var = if data.is_var { " var" } else { "" };
        let doc = self.doc(data.doc);
        self.open(
            "Variable",
            id,
            &format!("'{}'{constant}{var}{doc}", data.name),
        );
        self.one(data.modifiers);
        if data.enum_constant {
            return self.enum_constant(data.init);
        }
        self.child(data.ty);
        self.child(data.receiver_name);
        self.child(data.init);
    }

    fn statement(&mut self, id: Id) -> bool {
        let ast = self.ast;
        match &ast[id].data {
            Data::Block {
                is_static,
                statements,
            } => {
                self.open("Block", id, if *is_static { "static" } else { "" });
                self.list(statements);
            }
            Data::EmptyStatement => self.open("Empty", id, ""),
            Data::ExpressionStatement { expr } => {
                self.open("ExprStmt", id, "");
                self.one(*expr);
            }
            Data::If {
                condition,
                then,
                otherwise,
            } => {
                self.open("If", id, "");
                self.one(*condition);
                self.one(*then);
                self.child(*otherwise);
            }
            Data::While { condition, body } => {
                self.open("While", id, "");
                self.one(*condition);
                self.one(*body);
            }
            Data::DoWhile { body, condition } => {
                self.open("DoWhile", id, "");
                self.one(*body);
                self.one(*condition);
            }
            Data::For {
                init,
                condition,
                update,
                body,
            } => {
                self.open("For", id, "");
                self.list(init);
                self.child(*condition);
                self.list(update);
                self.one(*body);
            }
            Data::ForEach {
                variable,
                expr,
                body,
            } => {
                self.open("ForEach", id, "");
                self.one(*variable);
                self.one(*expr);
                self.one(*body);
            }
            Data::Labeled { label, body } => {
                self.open("Labeled", id, &format!("'{label}'"));
                self.one(*body);
            }
            Data::Switch { selector, cases } => {
                self.open("Switch", id, "");
                self.one(*selector);
                self.list(cases);
            }
            Data::Case {
                labels,
                guard,
                rule,
                statements,
                body,
            } => {
                self.open("Case", id, if *rule { "rule" } else { "" });
                self.list(labels);
                self.child(*guard);
                self.list(statements);
                self.child(*body);
            }
            Data::DefaultCaseLabel => self.open("DefaultLabel", id, ""),
            Data::ConstantCaseLabel { expr } => {
                self.open("ConstantLabel", id, "");
                self.one(*expr);
            }
            Data::PatternCaseLabel { pattern } => {
                self.open("PatternLabel", id, "");
                self.one(*pattern);
            }
            Data::Synchronized { expr, block } => {
                self.open("Synchronized", id, "");
                self.one(*expr);
                self.one(*block);
            }
            Data::Try {
                resources,
                block,
                catches,
                finally,
            } => {
                self.open("Try", id, "");
                self.list(resources);
                self.one(*block);
                self.list(catches);
                self.child(*finally);
            }
            Data::Catch { param, block } => {
                self.open("Catch", id, "");
                self.one(*param);
                self.one(*block);
            }
            _ => return self.jump(id),
        }
        true
    }

    fn jump(&mut self, id: Id) -> bool {
        let ast = self.ast;
        let quoted = |label: Option<&str>| label.map_or(String::new(), |name| format!("'{name}'"));
        match &ast[id].data {
            Data::Return { expr } => {
                self.open("Return", id, "");
                self.child(*expr);
            }
            Data::Throw { expr } => {
                self.open("Throw", id, "");
                self.one(*expr);
            }
            Data::Break { label } => self.open("Break", id, &quoted(*label)),
            Data::Continue { label } => self.open("Continue", id, &quoted(*label)),
            Data::Yield { expr } => {
                self.open("Yield", id, "");
                self.one(*expr);
            }
            Data::Assert { condition, detail } => {
                self.open("Assert", id, "");
                self.one(*condition);
                self.child(*detail);
            }
            _ => return false,
        }
        true
    }

    fn expression(&mut self, id: Id) -> bool {
        let ast = self.ast;
        match &ast[id].data {
            Data::SwitchExpression { selector, cases } => {
                self.open("SwitchExpr", id, "");
                self.one(*selector);
                self.list(cases);
            }
            Data::Identifier { name } => self.open("Ident", id, &format!("'{name}'")),
            Data::MemberSelect { expr, name } => {
                self.open("Select", id, &format!("'{name}'"));
                self.one(*expr);
            }
            Data::MethodInvocation {
                type_args,
                select,
                args,
            } => {
                self.open("Call", id, "");
                self.list(type_args);
                self.one(*select);
                self.list(args);
            }
            Data::NewClass {
                enclosing,
                type_args,
                ty,
                args,
                body,
            } => {
                self.open("NewClass", id, "");
                self.child(*enclosing);
                self.list(type_args);
                self.one(*ty);
                self.list(args);
                self.child(*body);
            }
            Data::NewArray {
                ty,
                dimensions,
                annotations,
                dim_annotations,
                initializers,
            } => {
                self.open("NewArray", id, "");
                self.child(*ty);
                self.list(dimensions);
                self.list(annotations);
                self.depth += 1;
                self.line(&format!("[{}", dim_annotations.len()));
                for list in dim_annotations {
                    self.list(list);
                }
                self.depth -= 1;
                self.list_or_none(initializers.as_ref());
            }
            Data::ArrayAccess { expr, index } => {
                self.open("Index", id, "");
                self.one(*expr);
                self.one(*index);
            }
            Data::Lambda { params, body } => {
                self.open("Lambda", id, "");
                self.list(params);
                self.one(*body);
            }
            Data::MemberReference {
                expr,
                type_args,
                name,
                is_new,
            } => {
                let shown = if *is_new {
                    "new".to_owned()
                } else {
                    format!("'{name}'")
                };
                self.open("MemberRef", id, &shown);
                self.one(*expr);
                self.list(type_args);
            }
            Data::Literal { kind } => self.open("Literal", id, literal(*kind)),
            _ => return self.operation(id),
        }
        true
    }

    fn operation(&mut self, id: Id) -> bool {
        let ast = self.ast;
        match &ast[id].data {
            Data::Parenthesized { expr } => {
                self.open("Parens", id, "");
                self.one(*expr);
            }
            Data::Assignment { target, value } => {
                self.open("Assign", id, "");
                self.one(*target);
                self.one(*value);
            }
            Data::CompoundAssignment { op, target, value } => {
                self.open("AssignOp", id, &format!("{}=", binary(*op)));
                self.one(*target);
                self.one(*value);
            }
            Data::Unary { op, expr } => {
                self.open("Unary", id, unary(*op));
                self.one(*expr);
            }
            Data::Binary { .. } => self.chain(id),
            Data::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.open("Conditional", id, "");
                self.one(*condition);
                self.one(*then);
                self.one(*otherwise);
            }
            Data::TypeCast { ty, expr } => {
                self.open("Cast", id, "");
                self.one(*ty);
                self.one(*expr);
            }
            Data::InstanceOf { expr, target } => {
                self.open("InstanceOf", id, "");
                self.one(*expr);
                self.one(*target);
            }
            _ => return false,
        }
        true
    }

    fn type_or_pattern(&mut self, id: Id) -> bool {
        let ast = self.ast;
        match &ast[id].data {
            Data::BindingPattern { variable } => {
                self.open("BindingPattern", id, "");
                self.one(*variable);
            }
            Data::DeconstructionPattern {
                deconstructor,
                patterns,
            } => {
                self.open("RecordPattern", id, "");
                self.one(*deconstructor);
                self.list(patterns);
            }
            Data::AnyPattern => self.raw("AnyPattern", None, None, ""),
            Data::PrimitiveType { name } => self.open("Primitive", id, name),
            Data::ArrayType { element } => {
                self.open("ArrayType", id, "");
                self.one(*element);
            }
            Data::ParameterizedType { ty, args } => {
                self.open("Parameterized", id, "");
                self.one(*ty);
                self.list(args);
            }
            Data::AnnotatedType { annotations, ty } => {
                self.open("AnnotatedType", id, "");
                self.list(annotations);
                self.one(*ty);
            }
            Data::UnionType { alternatives } => {
                self.open("Union", id, "");
                self.list(alternatives);
            }
            Data::IntersectionType { bounds } => {
                self.open("Intersection", id, "");
                self.list(bounds);
            }
            Data::Wildcard { kind, bound } => {
                let shown = match kind {
                    WildcardKind::Unbounded => "unbounded",
                    WildcardKind::Extends => "extends",
                    WildcardKind::Super => "super",
                };
                self.open("Wildcard", id, shown);
                self.child(*bound);
            }
            _ => return false,
        }
        true
    }
}
