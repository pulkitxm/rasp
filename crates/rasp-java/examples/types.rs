#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use std::fmt::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use rasp_java::ast::{Data, Id};
use rasp_java::lint::File;
use rasp_java::lint::pmd::types::{ContextKind, Invocation, NameKind, Types, Variable};

struct Dump<'a, 's> {
    file: &'a File<'s>,
    types: Types<'a, 's>,
    offsets: Vec<u32>,
    out: String,
}

fn escape_length(source: &str) -> Option<usize> {
    let digits = source.strip_prefix('\\')?;
    let after = digits.trim_start_matches('u');
    let marks = digits.len() - after.len();
    let value = after.get(..4)?;
    let is_escape = marks > 0 && value.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_escape.then_some(marks + 5)
}

fn offsets(source: &str) -> Vec<u32> {
    let mut found = vec![0; source.len() + 1];
    let mut at = 0;
    let mut skip = 0;
    let mut is_escaped = false;
    for (index, c) in source.char_indices() {
        if let Some(slot) = found.get_mut(index) {
            *slot = at;
        }
        if skip > 0 {
            skip -= 1;
            continue;
        }
        if c == '\\'
            && !is_escaped
            && let Some(length) = source.get(index..).and_then(escape_length)
        {
            skip = length - 1;
            at += 1;
            continue;
        }
        is_escaped = c == '\\' && !is_escaped;
        let rest = source.get(index + 1..);
        let is_joined = c == '\r' && rest.is_some_and(|rest| rest.starts_with('\n'));
        at += if is_joined || index == 0 && c == '\u{feff}' {
            0
        } else {
            u32::try_from(c.len_utf16()).unwrap_or(1)
        };
    }
    if let Some(last) = found.last_mut() {
        *last = at;
    }
    found
}

impl Dump<'_, '_> {
    fn offset(&self, at: u32) -> u32 {
        self.offsets.get(at as usize).copied().unwrap_or_default()
    }

    fn line(&mut self, start: u32, end: u32, kind: &str, value: &str) {
        let (start, end) = (self.offset(start), self.offset(end));
        _ = writeln!(self.out, "{start}\t{end}\t{kind}\t{value}");
    }

    fn name_start(&self, variable: Id) -> (u32, u32) {
        let node = &self.file.ast[variable];
        let Data::Variable(data) = &node.data else {
            return (node.start, node.end);
        };
        let from = data.ty.map_or(node.start, |ty| {
            let mut ty = ty;
            while let Data::ArrayType { element, .. } = self.file.data(ty) {
                ty = *element;
            }
            self.file.ast[ty].end
        });
        let from = from.max(self.file.ast[data.modifiers].end);
        let tokens = self.file.tokens(from.max(node.start), node.end);
        let token = tokens
            .iter()
            .find(|token| self.file.text(token.start, token.end) == data.name);
        token.map_or((node.start, node.end), |token| (token.start, token.end))
    }

    fn invocation(&mut self, node: Id, start: u32, end: u32) {
        let Invocation {
            sig,
            is_failed,
            is_varargs,
            is_unchecked,
        } = self.types.call(node);
        let mut text = self.types.describe_method(&sig);
        for (is_set, mark) in [(is_failed, " F"), (is_varargs, " V"), (is_unchecked, " U")] {
            if is_set {
                text.push_str(mark);
            }
        }
        self.line(start, end, "M", &text);
    }

    fn variable(&mut self, node: Id) {
        let (start, end) = self.name_start(node);
        let ty = self.types.describe(self.types.type_of(node));
        self.line(start, end, "V", &ty);
        let mut usages = String::new();
        for usage in self.types.usages(node).iter() {
            _ = write!(usages, "{} ", self.offset(self.region(*usage).0));
        }
        self.line(start, end, "L", &usages);
    }

    fn region(&self, node: Id) -> (u32, u32) {
        let mut node = node;
        while let Some(parent) = self
            .file
            .parent(node)
            .filter(|parent| matches!(self.file.data(*parent), Data::Parenthesized { .. }))
        {
            node = parent;
        }
        if let Some(owner) = self.file.parent(node)
            && matches!(
                self.file.data(owner),
                Data::If { .. }
                    | Data::While { .. }
                    | Data::DoWhile { .. }
                    | Data::Switch { .. }
                    | Data::SwitchExpression { .. }
                    | Data::Synchronized { .. }
            )
            && let Data::Parenthesized { expr } = self.file.data(node)
        {
            node = *expr;
        }
        (self.file.ast[node].start, self.file.ast[node].end)
    }

    fn symbol(&self, node: Id) -> String {
        match self.types.reference(node) {
            None => "-".to_owned(),
            Some(Variable::Field { owner, field }) => {
                if self.types.component(owner).is_some() {
                    let owner = self.types.describe(owner);
                    let name = owner
                        .split('<')
                        .next()
                        .unwrap_or("")
                        .trim_start_matches('*');
                    let dimensions = owner.rsplit('>').next().filter(|_| owner.contains('>'));
                    return format!("{name}{}.length", dimensions.unwrap_or(""));
                }
                let field = self.types.field(field);
                format!("{}.{}", self.types.class(field.owner).binary, field.name)
            }
            Some(Variable::Local(node)) => {
                format!("@{}", self.offset(self.name_start(node).0))
            }
        }
    }

    fn expression(&mut self, node: Id) {
        let (start, end) = self.region(node);
        let ty = self.types.describe(self.types.type_of(node));
        self.line(start, end, "E", &ty);
        if matches!(self.file.data(node), Data::Literal { .. })
            && let Some(digits) = self.file.text(start, end).strip_prefix('-')
        {
            let skipped = digits.len() - digits.trim_start().len() + 1;
            let from = start + u32::try_from(skipped).unwrap_or(1);
            self.line(from, end, "E", &ty);
            self.line(from, end, "X", &format!("NUMERIC {ty}"));
            if let Some(folded) = self.types.constant(node) {
                let (kind, text) = (folded.value.kind(), folded.value.text());
                let text = if text.trim_start_matches('-') == "2147483648"
                    || text.trim_start_matches('-') == "9223372036854775808"
                {
                    text
                } else {
                    text.trim_start_matches('-').to_owned()
                };
                self.line(from, end, "C", &format!("c {kind} {text}"));
            }
        }
        match self.file.data(node) {
            Data::MethodInvocation { .. } | Data::NewClass { .. } => {
                self.invocation(node, start, end);
            }
            Data::MemberReference { .. } => {
                let sig = self.types.call(node).sig;
                let text = self.types.describe_method(&sig);
                self.line(start, end, "R", &text);
            }
            _ => {}
        }
        if matches!(
            self.file.data(node),
            Data::MemberReference { .. } | Data::Lambda { .. }
        ) {
            let text = self.types.describe_method(&self.types.function(node));
            self.line(start, end, "F", &text);
        }
        if self.types.name_kind(node) == NameKind::Variable {
            let text = self.symbol(node);
            self.line(start, end, "S", &text);
        }
        if let Some(folded) = self.types.constant(node) {
            let mark = if folded.is_constant { "c" } else { "v" };
            let text = folded.value.text();
            let text = text
                .replace('\n', "\\n")
                .replace('\r', "\\r")
                .replace('\t', "\\t");
            let kind = folded.value.kind();
            let between = if kind == "array" { "" } else { " " };
            self.line(start, end, "C", &format!("{mark} {kind}{between}{text}"));
        }
        let (kind, ty) = self.types.conversion(node);
        let kind = match kind {
            ContextKind::Text => "STRING".to_owned(),
            ContextKind::Conditional => "TERNARY".to_owned(),
            other => format!("{other:?}").to_uppercase(),
        };
        let ty = ty.map_or_else(|| "-".to_owned(), |ty| self.types.describe(ty));
        self.line(start, end, "X", &format!("{kind} {ty}"));
    }

    fn is_constant(&self, node: Id) -> bool {
        self.file.parent(node).is_some_and(
            |parent| matches!(self.file.data(parent), Data::Variable(data) if data.enum_constant),
        )
    }

    fn is_covered(&self, node: Id, parent: Id) -> bool {
        match self.file.data(parent) {
            Data::ParameterizedType { ty, .. } | Data::AnnotatedType { ty, .. } => *ty == node,
            Data::NewClass { ty, .. } => *ty == node && self.is_constant(parent),
            Data::ArrayType { .. } => matches!(self.file.data(node), Data::ArrayType { .. }),
            Data::NewArray { ty, .. } => {
                *ty == Some(node) && matches!(self.file.data(node), Data::ArrayType { .. })
            }
            _ => false,
        }
    }

    fn is_listed(&self, node: Id) -> bool {
        let mut above = self.file.ancestors(node);
        let is_annotation = |id: &Id| matches!(self.file.data(*id), Data::Annotation { .. });
        above
            .find(|id| {
                !matches!(
                    self.file.data(*id),
                    Data::NewArray { ty: None, .. } | Data::Assignment { .. }
                )
            })
            .is_some_and(|id| is_annotation(&id))
    }

    fn is_explicit(&self, select: Id) -> bool {
        matches!(self.file.data(select), Data::Identifier { name } | Data::MemberSelect { name, .. }
            if matches!(*name, "this" | "super"))
    }

    fn visit(&mut self, node: Id) {
        let (start, end) = (self.file.ast[node].start, self.file.ast[node].end);
        match self.file.data(node) {
            Data::Variable(variable) => {
                self.variable(node);
                if variable.enum_constant
                    && let Some(init) = variable.init
                {
                    self.invocation(init, start, end);
                }
                return;
            }
            Data::Method(method) if method.return_type.is_some() => {
                let text = self.types.overridden(node).is_some().to_string();
                self.line(start, end, "O", &text);
                return;
            }
            Data::Parenthesized { .. } => return,
            Data::NewArray { ty: None, .. } if self.is_listed(node) => return,
            Data::NewArray {
                ty: Some(element),
                initializers,
                ..
            } => {
                let array = self.types.type_of(node);
                let text = self.types.describe(array);
                self.line(self.file.ast[*element].start, end, "T", &text);
                if initializers.is_some() {
                    let from = self.file.ast[*element].end;
                    let brace = self
                        .file
                        .tokens(from, end)
                        .iter()
                        .find(|token| self.file.text(token.start, token.end) == "{");
                    if let Some(brace) = brace {
                        let text = self.types.describe(array);
                        let start = brace.start;
                        self.line(start, end, "E", &text);
                        self.line(start, end, "X", "MISSING -");
                        let mut values = initializers.iter().flatten();
                        if values.all(|value| self.types.constant(*value).is_some()) {
                            self.line(start, end, "C", "c array");
                        }
                    }
                }
            }
            Data::NewClass { .. } if self.is_constant(node) => return,
            Data::InstanceOf { target, .. } => {
                let (start, end) = (self.file.ast[*target].start, self.file.ast[*target].end);
                let ty = match self.file.data(*target) {
                    Data::BindingPattern { variable } => Some(*variable),
                    Data::DeconstructionPattern { .. } => Some(*target),
                    _ => None,
                };
                if let Some(ty) = ty {
                    let ty = self.types.describe(self.types.type_of(ty));
                    self.line(start, end, "E", &ty);
                    self.line(start, end, "X", "MISSING -");
                }
            }
            Data::MethodInvocation { select, .. } if self.is_explicit(*select) => {
                let end = self
                    .file
                    .parent(node)
                    .map_or(end, |parent| self.file.ast[parent].end);
                self.invocation(node, start, end);
                return;
            }
            _ if self
                .file
                .parent(node)
                .is_some_and(|parent| self.is_covered(node, parent)) =>
            {
                return;
            }
            _ => {}
        }
        if self.types.is_type(node) {
            let ty = self.types.describe(self.types.type_of(node));
            let parent = self.file.parent(node).map(|parent| self.file.data(parent));
            if ty == "?U" && matches!(parent, Some(Data::MemberSelect { .. })) {
                return;
            }
            self.line(start, end, "T", &ty);
        } else if self.types.is_expression(node) {
            match self.types.name_kind(node) {
                NameKind::Type => {
                    let ty = self.types.describe(self.types.type_of(node));
                    self.line(start, end, "T", &ty);
                }
                NameKind::Unresolved
                    if self.file.parent(node).is_some_and(|parent| {
                        matches!(self.file.data(parent), Data::MemberSelect { .. })
                            && self.types.name_kind(parent) != NameKind::Variable
                            && (self.types.is_type(parent) || self.types.is_expression(parent))
                    }) => {}
                _ => self.expression(node),
            }
        }
    }
}

fn dump(name: &str, source: &str) -> String {
    let file = match File::new(name, source) {
        Ok(file) => file,
        Err(error) => return format!("0\t0\t!\t{} {}\n", error.offset, error.message),
    };
    let nodes: Vec<Id> = file.nodes().map(|(id, _)| id).collect();
    let mut dump = Dump {
        file: &file,
        types: file.types(),
        offsets: offsets(source),
        out: String::new(),
    };
    let mut seen = std::collections::HashSet::new();
    for node in nodes {
        if seen.insert(node) {
            dump.visit(node);
        }
    }
    dump.out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [base, list, out, rest @ ..] = args.as_slice() else {
        println!("types BASE LIST OUT|- [THREADS]");
        return;
    };
    let list = std::fs::read_to_string(list).unwrap_or_default();
    let files: Vec<&str> = list.lines().collect();
    let threads = rest.first().and_then(|text| text.parse().ok()).unwrap_or(2);
    let next = AtomicUsize::new(0);
    let slow = Mutex::new(Vec::new());
    let started = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let run = || {
                while let Some(name) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let bytes = std::fs::read(format!("{base}/{name}")).unwrap_or_default();
                    let source = String::from_utf8_lossy(&bytes);
                    let began = Instant::now();
                    let text = dump(name, &source);
                    let took = began.elapsed().as_micros();
                    if let Ok(mut slow) = slow.lock() {
                        slow.push((took, *name));
                    }
                    if out != "-" {
                        let target = format!("{out}/{}.t", name.replace('/', "#"));
                        drop(std::fs::write(target, text));
                    }
                }
            };
            drop(
                std::thread::Builder::new()
                    .stack_size(256 << 20)
                    .spawn_scoped(scope, run),
            );
        }
    });
    let mut slow = slow.into_inner().unwrap_or_default();
    slow.sort_unstable_by(|a, b| b.cmp(a));
    println!("{} files in {:?}", files.len(), started.elapsed());
    for (took, name) in slow.iter().take(5) {
        println!("{took} us {name}");
    }
}
