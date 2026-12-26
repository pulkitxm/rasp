use std::collections::{HashMap, HashSet};

use super::super::File;
use super::super::report::place;
use super::super::tree::name_span;
use crate::ast::{ClassKind, Data, Flags, Id};
use crate::lint::checkstyle::project::{Pattern, Word, regular, words};

const DEEPEST: usize = 40;
const MODIFIERS: (&str, &str) = ("pmd-java:modifiers()", "@pmd-modifiers");
const GONE: [&str; 12] = [
    "AllocationExpression",
    "ClassOrInterfaceBody",
    "ClassOrInterfaceBodyDeclaration",
    "ClassOrInterfaceDeclaration",
    "ClassOrInterfaceType",
    "MarkerAnnotation",
    "MethodDeclarator",
    "NormalAnnotation",
    "PrimaryExpression",
    "PrimaryPrefix",
    "PrimarySuffix",
    "SingleMemberAnnotation",
];
const ON_COMMENT: [&str; 2] = ["CommentContent", "CommentSize"];
const ON_METHOD: [&str; 1] = ["UselessOverridingMethod"];

pub struct Hiding(Vec<Path>);

struct Path {
    reach: Reach,
    kind: NodeKind,
    filters: Vec<Expr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    Anywhere,
    Above,
    AboveOrSelf,
    Beside,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeKind {
    Class,
    Enum,
    Record,
    Annotation,
    Method,
    Constructor,
    CompactConstructor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attribute {
    SimpleName,
    Name,
    Image,
}

enum Expr {
    Any(Vec<Self>),
    All(Vec<Self>),
    Not(Box<Self>),
    Is(Attribute, String),
    Differs(Attribute, String),
    Matches(Attribute, Pattern),
    Search(fn(&str, &str) -> bool, Attribute, String),
    Arity(usize),
    Has(Flags),
}

impl Hiding {
    pub fn parse(rule: &str, text: &str) -> Option<Self> {
        let mut parser = Parser {
            words: words(&text.replace(MODIFIERS.0, MODIFIERS.1))?,
            at: 0,
            depth: 0,
        };
        let mut paths = Vec::new();
        loop {
            paths.extend(parser.path()?);
            if !parser.eat("|") {
                break;
            }
        }
        let is_known = |path: &Path| match path.reach {
            Reach::Anywhere => true,
            Reach::Above | Reach::AboveOrSelf => !ON_COMMENT.contains(&rule),
            Reach::Beside => ON_METHOD.contains(&rule),
        };
        let is_read = parser.at == parser.words.len() && paths.iter().all(is_known);
        is_read.then_some(Self(paths))
    }

    pub fn hides<'f>(&'f self, file: &'f File<'f>) -> impl Fn((u32, u32)) -> bool + use<'f> {
        let nodes = |path: &'f Path| {
            let nodes = file.nodes().map(|(id, _)| id);
            nodes.filter(move |id| path.kind.is(file, *id) && path.accepts(file, *id))
        };
        let is_anywhere = |path: &Path| path.reach == Reach::Anywhere;
        let everywhere = self.0.iter().filter(|path| is_anywhere(path));
        let hides_all = everywhere.clone().any(|path| nodes(path).next().is_some());
        let mut own: HashMap<Place, bool> = HashMap::new();
        for path in everywhere {
            for (id, _) in file.nodes().filter(|(id, _)| path.kind.is(file, *id)) {
                let place = place(file, name_span(file, id).0);
                *own.entry(place).or_default() |= path.accepts(file, id);
            }
        }
        let mut near = Near::default();
        for path in self.0.iter().filter(|path| !is_anywhere(path)) {
            for id in nodes(path) {
                near.add(file, path.reach, id);
            }
        }
        near.starts.sort_unstable();
        near.ends.sort_unstable();
        move |at| own.get(&at).copied().unwrap_or(hides_all) || near.has(at)
    }
}

type Place = (u32, u32);

#[derive(Default)]
struct Near {
    starts: Vec<Place>,
    ends: Vec<Place>,
    own: HashMap<Place, usize>,
    beside: HashSet<Place>,
    classes: HashSet<Id>,
}

impl Near {
    fn add(&mut self, file: &File<'_>, reach: Reach, id: Id) {
        let named = |id: Id| place(file, name_span(file, id).0);
        if reach == Reach::Beside {
            let class = file.parent(id).filter(|class| self.classes.insert(*class));
            if let Some(Data::Class(class)) = class.map(|class| file.data(class)) {
                self.beside.extend(class.members.iter().copied().map(named));
            }
            return;
        }
        let node = &file.ast[id];
        self.starts.push(place(file, node.start));
        self.ends.push(place(file, node.end));
        if reach == Reach::Above {
            *self.own.entry(named(id)).or_default() += 1;
        }
    }

    fn has(&self, at: Place) -> bool {
        let opened = self.starts.partition_point(|start| *start <= at);
        let closed = self.ends.partition_point(|end| *end <= at);
        let own = self.own.get(&at).copied().unwrap_or(0);
        opened > closed + own || self.beside.contains(&at)
    }
}

impl NodeKind {
    fn is(self, file: &File<'_>, id: Id) -> bool {
        match file.data(id) {
            Data::Class(class) if class.name.is_empty() => false,
            Data::Class(class) => match class.kind {
                ClassKind::Class | ClassKind::Interface => self == Self::Class,
                ClassKind::Enum => self == Self::Enum,
                ClassKind::Record => self == Self::Record,
                ClassKind::Annotation => self == Self::Annotation,
                ClassKind::Implicit => false,
            },
            Data::Method(method) if method.compact => self == Self::CompactConstructor,
            Data::Method(method) if method.constructor => self == Self::Constructor,
            Data::Method(_) => self == Self::Method,
            _ => false,
        }
    }
}

impl Attribute {
    fn of<'f>(self, file: &'f File<'_>, id: Id) -> Option<&'f str> {
        match (self, file.data(id)) {
            (Self::SimpleName, Data::Class(class)) => Some(class.name),
            (Self::Image, Data::Class(_)) => Some(""),
            (Self::Name, Data::Method(method)) if !method.compact => Some(name(file, id)),
            (Self::Image, Data::Method(method)) if method.constructor || method.compact => {
                Some(name(file, id))
            }
            (Self::Image, Data::Method(_)) => Some(""),
            _ => None,
        }
    }
}

fn name<'f>(file: &'f File<'_>, id: Id) -> &'f str {
    let (start, end) = name_span(file, id);
    file.text(start, end)
}

impl Path {
    fn accepts(&self, file: &File<'_>, id: Id) -> bool {
        self.filters.iter().all(|filter| filter.is_true(file, id))
    }
}

impl Expr {
    fn is_true(&self, file: &File<'_>, id: Id) -> bool {
        let text = |attribute: &Attribute| attribute.of(file, id);
        match self {
            Self::Any(all) => all.iter().any(|one| one.is_true(file, id)),
            Self::All(all) => all.iter().all(|one| one.is_true(file, id)),
            Self::Not(one) => !one.is_true(file, id),
            Self::Is(attribute, wanted) => text(attribute) == Some(wanted),
            Self::Differs(attribute, other) => text(attribute).is_some_and(|text| text != other),
            Self::Matches(attribute, pattern) => pattern.finds(text(attribute).unwrap_or_default()),
            Self::Search(search, attribute, part) => {
                search(text(attribute).unwrap_or_default(), part)
            }
            Self::Arity(count) => match file.data(id) {
                Data::Method(method) => !method.compact && method.params.len() == *count,
                _ => false,
            },
            Self::Has(flags) => match file.data(id) {
                Data::Method(method) => match file.data(method.modifiers) {
                    Data::Modifiers { flags: known, .. } => known.contains(*flags),
                    _ => false,
                },
                _ => false,
            },
        }
    }
}

struct Parser {
    words: Vec<Word>,
    at: usize,
    depth: usize,
}

impl Parser {
    fn eat(&mut self, symbol: &str) -> bool {
        let is_next =
            matches!(self.words.get(self.at), Some(Word::Symbol(known)) if *known == symbol);
        self.at += usize::from(is_next);
        is_next
    }

    fn eat_name(&mut self, name: &str) -> bool {
        let is_next = matches!(self.words.get(self.at), Some(Word::Name(known)) if known == name);
        self.at += usize::from(is_next);
        is_next
    }

    fn name(&mut self) -> Option<String> {
        let Some(Word::Name(name)) = self.words.get(self.at) else {
            return None;
        };
        let name = name.clone();
        self.at += 1;
        Some(name)
    }

    fn text(&mut self) -> Option<String> {
        let Some(Word::Text(text)) = self.words.get(self.at) else {
            return None;
        };
        let text = text.clone();
        self.at += 1;
        Some(text)
    }

    #[expect(
        clippy::option_option,
        reason = "a path that can never match differs from one that cannot be read"
    )]
    fn path(&mut self) -> Option<Option<Path>> {
        let reach = if self.eat("//") {
            Reach::Anywhere
        } else if self.eat("..") {
            if !self.eat("/") {
                return None;
            }
            Reach::Beside
        } else {
            if self.eat(".") && !self.eat("/") {
                return None;
            }
            let reach = match self.name()?.as_str() {
                "ancestor" => Reach::Above,
                "ancestor-or-self" => Reach::AboveOrSelf,
                _ => return None,
            };
            if !self.eat("::") {
                return None;
            }
            reach
        };
        let name = self.name()?;
        if GONE.contains(&name.as_str()) {
            return self.unread().map(|()| None);
        }
        let kind = match name.as_str() {
            "ClassDeclaration" => NodeKind::Class,
            "EnumDeclaration" => NodeKind::Enum,
            "RecordDeclaration" => NodeKind::Record,
            "AnnotationTypeDeclaration" => NodeKind::Annotation,
            "MethodDeclaration" => NodeKind::Method,
            "ConstructorDeclaration" => NodeKind::Constructor,
            "CompactConstructorDeclaration" => NodeKind::CompactConstructor,
            _ => return None,
        };
        if reach == Reach::Beside && kind != NodeKind::Method {
            return None;
        }
        let mut filters = Vec::new();
        while self.eat("[") {
            filters.push(self.expr(kind)?);
            if !self.eat("]") {
                return None;
            }
        }
        Some(Some(Path {
            reach,
            kind,
            filters,
        }))
    }

    fn follows_slash(&self) -> bool {
        let before = self.at.checked_sub(1).and_then(|at| self.words.get(at));
        matches!(before, Some(Word::Symbol("/" | "//")))
    }

    fn unread(&mut self) -> Option<()> {
        let mut depth = 0_usize;
        while let Some(word) = self.words.get(self.at) {
            match word {
                Word::Symbol("|") if depth == 0 => break,
                Word::Symbol("[" | "(") if depth > 0 => depth += 1,
                Word::Symbol("[") => depth = 1,
                Word::Symbol("]" | ")") => depth = depth.checked_sub(1)?,
                Word::Symbol("/" | "//") => {}
                Word::Name(_) if depth == 0 && self.follows_slash() => {}
                _ if depth == 0 => return None,
                _ => {}
            }
            self.at += 1;
        }
        (depth == 0).then_some(())
    }

    fn expr(&mut self, kind: NodeKind) -> Option<Expr> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let mut any = Vec::new();
        loop {
            let mut all = vec![self.one(kind)?];
            while self.eat_name("and") {
                all.push(self.one(kind)?);
            }
            any.push(Expr::All(all));
            if !self.eat_name("or") {
                break;
            }
        }
        self.depth -= 1;
        Some(Expr::Any(any))
    }

    fn one(&mut self, kind: NodeKind) -> Option<Expr> {
        if self.eat("(") {
            let expr = self.expr(kind)?;
            return self.eat(")").then_some(expr);
        }
        if self.eat("@") {
            return self.comparison(kind);
        }
        let function = self.name()?;
        if !self.eat("(") {
            return None;
        }
        if function == "not" {
            let expr = self.expr(kind)?;
            return self.eat(")").then(|| Expr::Not(Box::new(expr)));
        }
        if !self.eat("@") {
            return None;
        }
        let attribute = attribute(&self.name()?)?;
        if !self.eat(",") {
            return None;
        }
        let text = self.text()?;
        if !self.eat(")") {
            return None;
        }
        Some(match function.as_str() {
            "matches" => Expr::Matches(attribute, regular(&text)?),
            "contains" => Expr::Search(|text, part| text.contains(part), attribute, text),
            "starts-with" => Expr::Search(|text, part| text.starts_with(part), attribute, text),
            "ends-with" => Expr::Search(|text, part| text.ends_with(part), attribute, text),
            _ => return None,
        })
    }

    fn comparison(&mut self, kind: NodeKind) -> Option<Expr> {
        let name = self.name()?;
        let is_equal = self.eat("=");
        if !is_equal && !self.eat("!=") {
            return None;
        }
        if is_equal && name == "Arity" {
            let Some(Word::Number(number)) = self.words.get(self.at) else {
                return None;
            };
            let number = *number;
            self.at += 1;
            return (0..=255_u8)
                .find(|count| f64::from(*count).total_cmp(&number).is_eq())
                .map(|count| Expr::Arity(usize::from(count)));
        }
        let text = self.text()?;
        if name == "pmd-modifiers" {
            let flags = match text.as_str() {
                "public" => Flags::PUBLIC,
                "protected" => Flags::PROTECTED,
                _ => return None,
            };
            let is_written = is_equal && kind == NodeKind::Constructor;
            return is_written.then_some(Expr::Has(flags));
        }
        let attribute = attribute(&name)?;
        Some(if is_equal {
            Expr::Is(attribute, text)
        } else {
            Expr::Differs(attribute, text)
        })
    }
}

fn attribute(name: &str) -> Option<Attribute> {
    Some(match name {
        "SimpleName" => Attribute::SimpleName,
        "Name" => Attribute::Name,
        "Image" => Attribute::Image,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::Hiding;

    #[test]
    fn a_query_that_is_not_read_whole_is_refused() {
        for query in [
            "//ClassOrInterfaceDeclaration",
            "//ClassOrInterfaceDeclaration[@Image='A' or @Image='B']/ClassOrInterfaceBody",
            "//ClassOrInterfaceDeclaration | //ClassDeclaration",
        ] {
            assert!(Hiding::parse("ShortVariable", query).is_some(), "{query}");
        }
        for query in [
            "//ClassOrInterfaceDeclaration union //ClassDeclaration",
            "//ClassOrInterfaceDeclaration or //ClassDeclaration",
            "//ClassOrInterfaceDeclaration, //ClassDeclaration",
            "//ClassOrInterfaceDeclaration = 1",
        ] {
            assert!(Hiding::parse("ShortVariable", query).is_none(), "{query}");
        }
    }
}
