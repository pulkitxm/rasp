use super::super::super::tree::Kind;
use super::super::pattern::Pattern;
pub(crate) use words::{Word, words};

mod words;

const DEEPEST: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Axis {
    Itself,
    Child,
    Parent,
    Ancestor,
    AncestorOrSelf,
    Descendant,
    DescendantOrSelf,
    Following,
    FollowingSibling,
    Preceding,
    PrecedingSibling,
}

pub(super) enum Test {
    Anything,
    Element,
    Kinds(Vec<Kind>),
}

pub(super) struct Step {
    pub axis: Axis,
    pub test: Test,
    pub filters: Vec<Expr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ending {
    Node,
    Text,
    Unknown,
}

pub(super) struct Path {
    pub id: usize,
    pub is_absolute: bool,
    pub steps: Vec<Step>,
    pub ending: Ending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Relation {
    Equal,
    Unequal,
    Less,
    LessOrEqual,
    More,
    MoreOrEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Search {
    Contains,
    Starts,
    Ends,
}

pub(super) enum Expr {
    Any(Vec<Self>),
    All(Vec<Self>),
    Not(Box<Self>),
    Fixed(bool),
    Paths(Vec<Path>),
    Text(String),
    Number(f64),
    Position,
    Last,
    Count(Vec<Path>),
    Length(Box<Self>),
    Compare(Box<Self>, Relation, Box<Self>),
    Search(Search, Box<Self>, Box<Self>),
    Matches(Box<Self>, Pattern),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Truth,
    Number,
    Text,
    Texts,
    Nodes,
}

impl Shape {
    pub(super) fn of(paths: &[Path]) -> Option<Self> {
        let is_text = |path: &Path| path.ending != Ending::Node;
        if paths.iter().all(is_text) {
            Some(Self::Texts)
        } else if paths.iter().any(is_text) {
            None
        } else {
            Some(Self::Nodes)
        }
    }
}

impl Expr {
    fn shape(&self) -> Option<Shape> {
        Some(match self {
            Self::Paths(paths) => return Shape::of(paths),
            Self::Text(_) => Shape::Text,
            Self::Number(_) | Self::Position | Self::Last | Self::Count(_) | Self::Length(_) => {
                Shape::Number
            }
            _ => Shape::Truth,
        })
    }

    pub(super) fn is_placed(&self) -> bool {
        match self {
            Self::Position | Self::Last => true,
            Self::Any(all) | Self::All(all) => all.iter().any(Self::is_placed),
            Self::Not(one) | Self::Length(one) | Self::Matches(one, _) => one.is_placed(),
            Self::Compare(one, _, other) | Self::Search(_, one, other) => {
                one.is_placed() || other.is_placed()
            }
            _ => false,
        }
    }

    fn truth(self) -> Option<Self> {
        match (self.shape()?, self) {
            (Shape::Number, _) => None,
            (_, Self::Text(text)) => Some(Self::Fixed(!text.is_empty())),
            (_, expr) => Some(expr),
        }
    }
}

impl Step {
    fn is_known(&self) -> bool {
        let is_counted = matches!(
            self.axis,
            Axis::Descendant | Axis::DescendantOrSelf | Axis::Following | Axis::Preceding
        );
        let may_reach_root = matches!(
            self.axis,
            Axis::Ancestor | Axis::AncestorOrSelf | Axis::Preceding
        );
        !(is_counted && self.is_placed() || may_reach_root && matches!(self.test, Test::Anything))
    }

    const fn new(axis: Axis, test: Test) -> Self {
        Self {
            axis,
            test,
            filters: Vec::new(),
        }
    }

    pub(super) fn is_placed(&self) -> bool {
        self.filters.iter().any(Expr::is_placed)
    }
}

impl Path {
    pub(super) fn is_placed(&self) -> bool {
        self.steps.iter().any(Step::is_placed)
    }

    fn names(&self) -> Option<&[Kind]> {
        match self.steps.as_slice() {
            [
                Step {
                    axis: Axis::Child,
                    test: Test::Kinds(kinds),
                    filters,
                },
            ] if filters.is_empty() && !self.is_absolute && self.ending == Ending::Node => {
                Some(kinds)
            }
            _ => None,
        }
    }
}

#[expect(
    clippy::manual_let_else,
    reason = "the match shows both outcomes side by side"
)]
pub(super) fn parse(text: &str) -> Option<Vec<Path>> {
    let mut parser = Parser {
        words: words(text)?,
        at: 0,
        paths: 0,
        depth: 0,
    };
    let paths = match parser.union()? {
        Expr::Paths(paths) => paths,
        _ => return None,
    };
    (parser.at == parser.words.len()).then_some(paths)
}

struct Parser {
    words: Vec<Word>,
    at: usize,
    paths: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self, ahead: usize) -> Option<&Word> {
        self.words.get(self.at + ahead)
    }

    fn is(&self, ahead: usize, symbol: &str) -> bool {
        matches!(self.peek(ahead), Some(Word::Symbol(known)) if *known == symbol)
    }

    fn eat(&mut self, symbol: &str) -> bool {
        let is_next = self.is(0, symbol);
        self.at += usize::from(is_next);
        is_next
    }

    fn eat_name(&mut self, name: &str) -> bool {
        let is_next = matches!(self.peek(0), Some(Word::Name(known)) if known == name);
        self.at += usize::from(is_next);
        is_next
    }

    fn name(&mut self) -> Option<String> {
        let Some(Word::Name(name)) = self.peek(0) else {
            return None;
        };
        let name = name.clone();
        self.at += 1;
        Some(name)
    }

    fn expr(&mut self) -> Option<Expr> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let expr = self.chain("or", Self::all, Expr::Any);
        self.depth -= 1;
        expr
    }

    fn all(&mut self) -> Option<Expr> {
        self.chain("and", Self::compare, Expr::All)
    }

    fn chain(
        &mut self,
        word: &str,
        part: fn(&mut Self) -> Option<Expr>,
        join: fn(Vec<Expr>) -> Expr,
    ) -> Option<Expr> {
        let first = part(self)?;
        if !matches!(self.peek(0), Some(Word::Name(known)) if known == word) {
            return Some(first);
        }
        let mut all = vec![first.truth()?];
        while self.eat_name(word) {
            all.push(part(self)?.truth()?);
        }
        Some(join(all))
    }

    fn relation(&mut self) -> Option<Relation> {
        let relations = [
            ("=", Relation::Equal),
            ("!=", Relation::Unequal),
            ("<", Relation::Less),
            ("<=", Relation::LessOrEqual),
            (">", Relation::More),
            (">=", Relation::MoreOrEqual),
        ];
        let relation = relations.into_iter().find(|(symbol, _)| self.eat(symbol));
        relation.map(|(_, relation)| relation)
    }

    fn compare(&mut self) -> Option<Expr> {
        let left = self.union()?;
        let Some(relation) = self.relation() else {
            return Some(left);
        };
        let right = self.union()?;
        let is_plain = matches!(relation, Relation::Equal | Relation::Unequal);
        let shapes = [left.shape()?, right.shape()?];
        let is_number = |shape| matches!(shape, Shape::Number | Shape::Texts);
        let is_text = |shape| matches!(shape, Shape::Text | Shape::Texts);
        let is_known = shapes.contains(&Shape::Number) && shapes.into_iter().all(is_number)
            || is_plain && shapes.into_iter().all(is_text);
        is_known.then(|| Expr::Compare(Box::new(left), relation, Box::new(right)))
    }

    fn union(&mut self) -> Option<Expr> {
        let first = self.primary()?;
        if !self.is_union() {
            return Some(first);
        }
        let Expr::Paths(mut paths) = first else {
            return None;
        };
        while self.is_union() {
            self.at += 1;
            let Expr::Paths(more) = self.primary()? else {
                return None;
            };
            paths.extend(more);
        }
        Some(Expr::Paths(paths))
    }

    fn is_union(&self) -> bool {
        self.is(0, "|") || matches!(self.peek(0), Some(Word::Name(name)) if name == "union")
    }

    fn primary(&mut self) -> Option<Expr> {
        let expr = match self.peek(0)? {
            Word::Text(text) => Expr::Text(text.clone()),
            Word::Number(number) => Expr::Number(*number),
            Word::Symbol("(") => return self.parens(),
            Word::Name(name) if self.is(1, "(") && name != "node" => {
                let name = name.clone();
                self.at += 2;
                return self.call(&name);
            }
            _ => return self.path().map(|path| Expr::Paths(vec![path])),
        };
        self.at += 1;
        Some(expr)
    }

    fn parens(&mut self) -> Option<Expr> {
        self.at += 1;
        let expr = self.expr()?;
        if !self.eat(")") || self.is(0, "[") {
            return None;
        }
        if !self.is(0, "/") && !self.is(0, "//") {
            return Some(expr);
        }
        let step = Step::new(Axis::Child, Test::Kinds(group(&expr)?));
        self.steps(false, vec![step])
            .map(|path| Expr::Paths(vec![path]))
    }

    fn call(&mut self, name: &str) -> Option<Expr> {
        let mut arguments = Vec::new();
        while !self.eat(")") {
            if !arguments.is_empty() && !self.eat(",") {
                return None;
            }
            arguments.push(self.expr()?);
        }
        if self.is(0, "/") || self.is(0, "//") || self.is(0, "[") {
            return None;
        }
        let mut arguments = arguments.into_iter();
        let given = [arguments.next(), arguments.next(), arguments.next()];
        function(name, given)
    }

    fn path(&mut self) -> Option<Path> {
        let mut steps = Vec::new();
        if self.eat("//") {
            steps.push(Step::new(Axis::DescendantOrSelf, Test::Anything));
            self.step(&mut steps)
                .and_then(|ending| self.rest(true, steps, ending))
        } else if self.eat("/") {
            self.step(&mut steps)
                .and_then(|ending| self.rest(true, steps, ending))
        } else {
            self.step(&mut steps)
                .and_then(|ending| self.rest(false, steps, ending))
        }
    }

    fn steps(&mut self, is_absolute: bool, steps: Vec<Step>) -> Option<Path> {
        self.rest(is_absolute, steps, Ending::Node)
    }

    fn rest(
        &mut self,
        is_absolute: bool,
        mut steps: Vec<Step>,
        mut ending: Ending,
    ) -> Option<Path> {
        loop {
            let is_deep = self.eat("//");
            if !is_deep && !self.eat("/") {
                break;
            }
            if ending != Ending::Node {
                return None;
            }
            if is_deep {
                steps.push(Step::new(Axis::DescendantOrSelf, Test::Anything));
            }
            ending = self.step(&mut steps)?;
        }
        self.paths += 1;
        Some(Path {
            id: self.paths,
            is_absolute,
            steps: shorten(steps),
            ending,
        })
    }

    fn step(&mut self, steps: &mut Vec<Step>) -> Option<Ending> {
        if self.eat("@") || self.eat_axis("attribute") {
            let ending = match self.name()?.as_str() {
                "text" => Ending::Text,
                _ => Ending::Unknown,
            };
            return (!self.is(0, "[")).then_some(ending);
        }
        let mut step = if self.eat("..") {
            Step::new(Axis::Parent, Test::Anything)
        } else if self.eat(".") {
            Step::new(Axis::Itself, Test::Anything)
        } else {
            let axis = self.axis()?;
            Step::new(axis, self.test(axis)?)
        };
        while self.eat("[") {
            let expr = self.expr()?;
            let filter = if expr.shape()? == Shape::Number {
                Expr::Compare(Box::new(Expr::Position), Relation::Equal, Box::new(expr))
            } else {
                expr.truth()?
            };
            step.filters.push(filter);
            if !self.eat("]") {
                return None;
            }
        }
        if !step.is_known() {
            return None;
        }
        steps.push(step);
        Some(Ending::Node)
    }

    fn eat_axis(&mut self, name: &str) -> bool {
        let is_next = self.is(1, "::") && self.eat_name(name);
        self.at += usize::from(is_next);
        is_next
    }

    fn axis(&mut self) -> Option<Axis> {
        if !self.is(1, "::") {
            return Some(Axis::Child);
        }
        let axis = match self.name()?.as_str() {
            "self" => Axis::Itself,
            "child" => Axis::Child,
            "parent" => Axis::Parent,
            "ancestor" => Axis::Ancestor,
            "ancestor-or-self" => Axis::AncestorOrSelf,
            "descendant" => Axis::Descendant,
            "descendant-or-self" => Axis::DescendantOrSelf,
            "following" => Axis::Following,
            "following-sibling" => Axis::FollowingSibling,
            "preceding" => Axis::Preceding,
            "preceding-sibling" => Axis::PrecedingSibling,
            _ => return None,
        };
        self.at += 1;
        Some(axis)
    }

    fn test(&mut self, axis: Axis) -> Option<Test> {
        if self.eat("*") {
            return Some(Test::Element);
        }
        if self.is(0, "(") && axis == Axis::Child {
            self.at += 1;
            let kinds = group(&self.expr()?)?;
            return self.eat(")").then_some(Test::Kinds(kinds));
        }
        let name = self.name()?;
        if !self.eat("(") {
            return Some(Test::Kinds(Kind::parse(&name).into_iter().collect()));
        }
        (name == "node" && self.eat(")")).then_some(Test::Anything)
    }
}

fn group(expr: &Expr) -> Option<Vec<Kind>> {
    let Expr::Paths(paths) = expr else {
        return None;
    };
    let mut kinds = Vec::new();
    for path in paths {
        kinds.extend(path.names()?);
    }
    Some(kinds)
}

fn shorten(steps: Vec<Step>) -> Vec<Step> {
    let mut short: Vec<Step> = Vec::new();
    for mut step in steps {
        let is_after = short.last().is_some_and(|last| {
            last.axis == Axis::DescendantOrSelf
                && matches!(last.test, Test::Anything)
                && last.filters.is_empty()
        });
        if is_after && step.axis == Axis::Child && !step.is_placed() {
            step.axis = Axis::Descendant;
            drop(short.pop());
        }
        short.push(step);
    }
    short
}

fn function(name: &str, given: [Option<Expr>; 3]) -> Option<Expr> {
    let texts = |expr: Expr| {
        let is_text = matches!(expr.shape(), Some(Shape::Text | Shape::Texts));
        is_text.then(|| Box::new(expr))
    };
    let exists = |expr: Expr| {
        let is_list = matches!(expr.shape(), Some(Shape::Nodes | Shape::Texts));
        is_list.then_some(expr)
    };
    let search = match name {
        "contains" => Some(Search::Contains),
        "starts-with" => Some(Search::Starts),
        "ends-with" => Some(Search::Ends),
        _ => None,
    };
    match (name, given) {
        ("true", [None, ..]) => Some(Expr::Fixed(true)),
        ("false", [None, ..]) => Some(Expr::Fixed(false)),
        ("position", [None, ..]) => Some(Expr::Position),
        ("last", [None, ..]) => Some(Expr::Last),
        ("not", [Some(one), None, _]) => Some(Expr::Not(Box::new(one.truth()?))),
        ("exists", [Some(one), None, _]) => exists(one),
        ("empty", [Some(one), None, _]) => Some(Expr::Not(Box::new(exists(one)?))),
        ("count", [Some(Expr::Paths(paths)), None, _]) => {
            (Shape::of(&paths) == Some(Shape::Nodes)).then_some(Expr::Count(paths))
        }
        ("string-length", [Some(one), None, _]) => Some(Expr::Length(texts(one)?)),
        ("matches", [Some(one), Some(Expr::Text(pattern)), None]) => {
            Some(Expr::Matches(texts(one)?, regular(&pattern)?))
        }
        (_, [Some(one), Some(other), None]) => {
            Some(Expr::Search(search?, texts(one)?, texts(other)?))
        }
        _ => None,
    }
}

pub(crate) fn regular(pattern: &str) -> Option<Pattern> {
    let mut chars = pattern.chars().peekable();
    let mut in_class = false;
    let mut before = ' ';
    while let Some(c) = chars.next() {
        let is_fine = match c {
            '\\' => chars.next().is_some_and(|c| "\\.[]{}()*+?^$|-".contains(c)),
            '[' => !std::mem::replace(&mut in_class, true),
            ']' => std::mem::replace(&mut in_class, false),
            '&' => before != '&',
            '?' if !in_class && before == '(' => chars.peek() == Some(&':'),
            '+' if !in_class => !"+*?}".contains(before),
            _ => c.is_ascii(),
        };
        if !is_fine {
            return None;
        }
        before = if c == '\\' { ' ' } else { c };
    }
    Pattern::new(pattern)
}
