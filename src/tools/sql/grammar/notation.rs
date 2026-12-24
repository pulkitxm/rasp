use sqruff_lib_core::dialects::syntax::SyntaxKind;
use sqruff_lib_core::helpers::ToMatchable as _;
use sqruff_lib_core::parser::grammar::anyof::{self, AnyNumberOf};
use sqruff_lib_core::parser::grammar::delimited::Delimited;
use sqruff_lib_core::parser::grammar::sequence::{Bracketed, Sequence};
use sqruff_lib_core::parser::grammar::{Anything, Ref};
use sqruff_lib_core::parser::matchable::Matchable;
use sqruff_lib_core::parser::parsers::{MultiStringParser, StringParser, TypedParser};
use sqruff_lib_core::parser::segments::meta::MetaSegment;

pub(super) struct Notation {
    pub(super) matchable: Matchable,
    pub(super) keywords: Vec<&'static str>,
}

impl Notation {
    pub(super) fn read(text: &'static str) -> Option<Self> {
        let mut reader = Reader {
            rest: text.trim(),
            keywords: Vec::new(),
        };
        let matchable = reader.choice()?;
        reader.rest.is_empty().then_some(Self {
            matchable,
            keywords: reader.keywords,
        })
    }
}

struct Reader {
    rest: &'static str,
    keywords: Vec<&'static str>,
}

pub(super) fn one_of(mut choices: Vec<Matchable>) -> Matchable {
    match (choices.len(), choices.pop()) {
        (1, Some(only)) => only,
        (_, last) => {
            choices.extend(last);
            anyof::one_of(choices).to_matchable()
        }
    }
}

pub(super) fn sequence(mut parts: Vec<Matchable>) -> Matchable {
    match (parts.len(), parts.pop()) {
        (1, Some(only)) => only,
        (_, last) => {
            parts.extend(last);
            Sequence::new(parts).to_matchable()
        }
    }
}

fn optional(choice: Matchable) -> Matchable {
    let mut found = anyof::one_of(vec![choice]);
    found.optional();
    found.to_matchable()
}

impl Reader {
    fn eat(&mut self, sign: &str) -> bool {
        let Some(rest) = self.rest.strip_prefix(sign) else {
            return false;
        };
        self.rest = rest.trim_start();
        true
    }

    fn choice(&mut self) -> Option<Matchable> {
        let mut choices = vec![self.parts()?];
        while self.eat("|") {
            choices.push(self.parts()?);
        }
        Some(one_of(choices))
    }

    fn parts(&mut self) -> Option<Matchable> {
        let mut parts = Vec::new();
        while !self.rest.is_empty() && !self.rest.starts_with(['|', '}', ']', ')']) {
            parts.push(self.repeated()?);
        }
        (!parts.is_empty()).then(|| sequence(parts))
    }

    fn repeated(&mut self) -> Option<Matchable> {
        let part = self.part()?;
        if self.eat(", ...") {
            return Some(Delimited::new(vec![part]).to_matchable());
        }
        if self.eat("...") {
            let mut many = AnyNumberOf::new(vec![part]);
            many.min_times(1);
            return Some(many.to_matchable());
        }
        Some(part)
    }

    fn part(&mut self) -> Option<Matchable> {
        if self.eat("{") {
            let choice = self.choice()?;
            return self.eat("}").then_some(choice);
        }
        if self.eat("[") {
            let choice = self.choice()?;
            return self.eat("]").then(|| optional(choice));
        }
        if self.eat("(") {
            return self.bracketed("round");
        }
        if let Some(quoted) = self.rest.strip_prefix('\'') {
            let (sign, rest) = quoted.split_once('\'')?;
            self.rest = rest.trim_start();
            return Some(StringParser::new(sign, SyntaxKind::Symbol).to_matchable());
        }
        let is_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
        let end = self
            .rest
            .find(|letter| !is_name(letter))
            .unwrap_or(self.rest.len());
        let (name, rest) = self.rest.split_at_checked(end)?;
        self.rest = rest;
        if name.starts_with(|letter: char| letter.is_ascii_lowercase()) {
            return self.special(name);
        }
        self.rest = rest.trim_start();
        if name.is_empty() {
            return None;
        }
        if !name.contains(|letter: char| letter.is_ascii_lowercase()) {
            self.keywords.push(name);
            return Some(Ref::keyword(name).to_matchable());
        }
        let mut found = Ref::new(name);
        if self.eat("- ") {
            found.exclude = Some(self.part()?);
        }
        Some(found.to_matchable())
    }

    fn special(&mut self, name: &'static str) -> Option<Matchable> {
        if let kind @ ("square" | "curly" | "angle") = name {
            return self.eat("(").then(|| self.bracketed(kind)).flatten();
        }
        if name == "word" {
            let (inside, rest) = self.rest.strip_prefix('(')?.split_once(')')?;
            let (kind, word) = inside.split_once(' ')?;
            self.rest = rest.trim_start();
            let kind = kind.parse::<SyntaxKind>().ok()?;
            return Some(StringParser::new(word, kind).to_matchable());
        }
        if name == "name" {
            let (words, rest) = self.rest.strip_prefix('(')?.split_once(')')?;
            self.rest = rest.trim_start();
            let words = words.split_whitespace().map(str::to_owned).collect();
            let kind = SyntaxKind::NakedIdentifier;
            return Some(MultiStringParser::new(words, kind).to_matchable());
        }
        if name == "joined" {
            return self.eat("(").then(|| self.joined()).flatten();
        }
        if name == "token" {
            let (kind, rest) = self.rest.strip_prefix('(')?.split_once(')')?;
            self.rest = rest.trim_start();
            let (kind, node) = kind.split_once(' ').unwrap_or((kind, kind));
            let kind = kind.parse::<SyntaxKind>().ok()?;
            let node = node.parse::<SyntaxKind>().ok()?;
            return Some(TypedParser::new(kind, node).to_matchable());
        }
        self.rest = self.rest.trim_start();
        Some(match name {
            "indent" => MetaSegment::indent().to_matchable(),
            "dedent" => MetaSegment::dedent().to_matchable(),
            "anything" => Anything::new().to_matchable(),
            _ => return None,
        })
    }

    fn joined(&mut self) -> Option<Matchable> {
        let mut parts = Vec::new();
        while !self.eat(")") {
            let part = self.part()?;
            parts.push(if self.eat("...") {
                let mut many = AnyNumberOf::new(vec![part]);
                many.min_times(1);
                many.disallow_gaps();
                many.to_matchable()
            } else {
                part
            });
        }
        let mut found = Sequence::new(parts);
        found.disallow_gaps();
        Some(found.to_matchable())
    }

    fn bracketed(&mut self, kind: &'static str) -> Option<Matchable> {
        let inside = if self.rest.starts_with(')') {
            Vec::new()
        } else {
            vec![self.choice()?]
        };
        let mut found = Bracketed::new(inside);
        found.bracket_type(kind);
        self.eat(")").then(|| found.to_matchable())
    }
}
