use std::sync::{Arc, PoisonError, RwLock};

use anyhow::Result;
use hashbrown::HashMap;
use twox_hash::XxHash3_128;

use super::lexer::{Kind, Lexer, Syntax, Token};
use super::rules::SeenCases;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Literal {
    Text,
    Whole,
    Decimal,
    InList,
}

const NULL: &str = "NULL";
const LOWER_NULL: &str = "null";

fn literal(token: &Token<'_>) -> Option<Literal> {
    let bytes = token.text.as_bytes();
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    match token.kind {
        Kind::Quoted => (bytes.len() > 1
            && bytes.first() == Some(&b'\'')
            && bytes.last() == Some(&b'\'')
            && !bytes.iter().any(u8::is_ascii_control))
        .then_some(Literal::Text),
        Kind::Word if digits(token.text) => Some(Literal::Whole),
        Kind::Word => {
            let (whole, part) = token.text.split_once('.')?;
            (digits(whole) && digits(part)).then_some(Literal::Decimal)
        }
        _ => None,
    }
}

fn literals(text: &str, syntax: Syntax) -> impl Iterator<Item = (Literal, Token<'_>)> {
    let mut opened = false;
    let mut tokens = Lexer::new(text, syntax).peekable();
    std::iter::from_fn(move || {
        loop {
            let token = tokens.next()?;
            let symbol = |token: &Token<'_>, among: [&str; 2]| {
                token.kind == Kind::Symbol && among.contains(&token.text)
            };
            let in_list = opened && tokens.peek().is_some_and(|next| symbol(next, [",", ")"]));
            opened = symbol(&token, ["(", ","]);
            let found = literal(&token);
            if in_list
                && (found.is_some()
                    || token.kind == Kind::Word && [NULL, LOWER_NULL].contains(&token.text))
            {
                return Some((Literal::InList, token));
            }
            if let Some(kind) = found {
                return Some((kind, token));
            }
        }
    })
}

struct Value<'a> {
    kind: Literal,
    text: &'a str,
    letters: u32,
}

struct Statement<'a> {
    text: &'a str,
    values: Vec<Value<'a>>,
    key: u128,
}

impl<'a> Statement<'a> {
    fn new(text: &'a str, syntax: Syntax) -> Self {
        let mut hasher = XxHash3_128::new();
        let mut values = Vec::new();
        let mut at = 0;
        for (kind, token) in literals(text, syntax) {
            hasher.write(text.as_bytes().get(at..token.start).unwrap_or_default());
            hasher.write(&[0, kind as u8]);
            at = token.start + token.text.len();
            values.push(Value {
                kind,
                text: token.text,
                letters: count(token.text),
            });
        }
        hasher.write(text.as_bytes().get(at..).unwrap_or_default());
        let nulls = values.iter().filter_map(|value| {
            [NULL, LOWER_NULL]
                .iter()
                .position(|null| *null == value.text)
        });
        let mut nulls: Vec<_> = nulls.filter_map(|null| u8::try_from(null).ok()).collect();
        nulls.dedup();
        hasher.write(&nulls);
        Self {
            text,
            values,
            key: hasher.finish_128(),
        }
    }

    fn fill(&self, template: &Template) -> String {
        let mut text = String::with_capacity(self.text.len());
        for (index, part) in template.parts.iter().enumerate() {
            text.push_str(part);
            text.push_str(self.values.get(index).map_or("", |value| value.text));
        }
        text
    }
}

fn count(text: &str) -> u32 {
    u32::try_from(text.chars().count()).unwrap_or(u32::MAX)
}

fn size(text: &str) -> u32 {
    u32::try_from(text.len()).unwrap_or(u32::MAX)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    Fixed {
        letters: u32,
        bytes: u32,
        solid: bool,
    },
    Value(usize),
    End,
}

#[derive(Debug, PartialEq, Eq)]
struct Template {
    parts: Vec<Box<str>>,
    items: Vec<Item>,
}

impl Template {
    fn new(text: &str, statement: &Statement<'_>, syntax: Syntax) -> Option<Self> {
        let mut made = Self {
            parts: Vec::with_capacity(statement.values.len() + 1),
            items: Vec::new(),
        };
        let mut expected = statement.values.iter();
        let mut at = 0;
        for (kind, token) in literals(text, syntax) {
            let value = expected.next()?;
            if (value.kind, value.text) != (kind, token.text) {
                return None;
            }
            made.push(text.get(at..token.start)?);
            made.items.push(Item::Value(made.parts.len() - 1));
            at = token.start + token.text.len();
        }
        made.push(text.get(at..)?);
        made.items.push(Item::End);
        expected.next().is_none().then_some(made)
    }

    fn push(&mut self, part: &str) {
        for (index, line) in part.split('\n').enumerate() {
            if index > 0 {
                self.items.push(Item::End);
            }
            let mut rest = line;
            while let Some(first) = rest.chars().next() {
                let solid = !first.is_whitespace();
                let end = if solid {
                    first.len_utf8()
                } else {
                    rest.find(|letter: char| !letter.is_whitespace())
                        .unwrap_or(rest.len())
                };
                let (piece, others) = rest.split_at(end);
                self.items.push(Item::Fixed {
                    letters: count(piece),
                    bytes: size(piece),
                    solid,
                });
                rest = others;
            }
        }
        self.parts.push(part.into());
    }

    fn decisions(&self, statement: &Statement<'_>, limit: u32, found: &mut Vec<u32>) {
        found.clear();
        let mut start = 0;
        for (end, item) in self.items.iter().enumerate() {
            if *item == Item::End {
                let line = self.items.get(start..end).unwrap_or_default();
                decide(line, statement, limit, found);
                start = end + 1;
            }
        }
    }
}

fn decide(line: &[Item], statement: &Statement<'_>, limit: u32, found: &mut Vec<u32>) {
    let measure = |item: &Item| match item {
        Item::Fixed {
            letters,
            bytes,
            solid,
        } => (*letters, *bytes, *solid),
        Item::Value(index) => statement.values.get(*index).map_or((0, 0, true), |value| {
            (value.letters, size(value.text), true)
        }),
        Item::End => (0, 0, false),
    };
    let width: u32 = line.iter().map(|item| measure(item).0).sum();
    if limit == 0 || width <= limit {
        found.push(u32::MAX);
        return;
    }
    let (mut letters, mut bytes) = (0, 0);
    let mut starts = [0; 2];
    for item in line {
        let (more_letters, more_bytes, solid) = measure(item);
        for (starts, at) in starts.iter_mut().zip([letters, bytes]) {
            *starts += u32::from(solid && at < limit);
        }
        letters += more_letters;
        bytes += more_bytes;
    }
    found.extend(starts);
}

#[derive(Clone)]
enum Next {
    Step(usize),
    Done(Arc<Template>, SeenCases),
}

struct Step {
    template: Template,
    next: HashMap<Box<[u32]>, Next>,
}

#[derive(Default)]
struct Shape {
    steps: Vec<Step>,
    useless: bool,
}

const SHARDS: usize = 64;
const MOST_STEPS: usize = 256;
const MOST_SHAPES: usize = 1024;

pub(super) type Formatted = Option<(String, SeenCases)>;

pub(super) struct Shapes {
    shards: Vec<RwLock<HashMap<u128, Shape>>>,
    limit: u32,
}

impl Shapes {
    pub(super) fn new(limit: u32) -> Self {
        Self {
            shards: (0..SHARDS).map(|_| RwLock::default()).collect(),
            limit,
        }
    }

    pub(super) const fn limit(&self) -> u32 {
        self.limit
    }

    fn shard(&self, key: u128) -> Option<&RwLock<HashMap<u128, Shape>>> {
        self.shards
            .get(usize::try_from(key % SHARDS as u128).unwrap_or(0))
    }

    fn known(&self, statement: &Statement<'_>) -> (Formatted, bool) {
        self.shard(statement.key).map_or((None, true), |shard| {
            shard
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&statement.key)
                .map_or((None, false), |shape| shape.known(statement, self.limit))
        })
    }

    pub(super) fn format(
        &self,
        text: &str,
        syntax: Syntax,
        run: impl Fn(&str) -> Result<Option<(String, SeenCases, Vec<String>)>>,
    ) -> Result<Formatted> {
        let statement = Statement::new(text, syntax);
        let (found, useless) = self.known(&statement);
        if found.is_some() {
            return Ok(found);
        }
        let Some((output, seen, passes)) = run(text)? else {
            return Ok(None);
        };
        if !useless && let Some(shard) = self.shard(statement.key) {
            let made = passes
                .iter()
                .chain([&output])
                .map(|text| Template::new(text, &statement, syntax))
                .collect::<Option<Vec<_>>>();
            let mut shard = shard.write().unwrap_or_else(PoisonError::into_inner);
            if shard.len() >= MOST_SHAPES {
                shard.clear();
            }
            let shape = shard.entry(statement.key).or_default();
            let learnt = made.is_some_and(|made| shape.learn(made, &seen, &statement, self.limit));
            if !learnt {
                shape.steps.clear();
                shape.useless = true;
            }
            drop(shard);
        }
        Ok(Some((output, seen)))
    }
}

impl Shape {
    fn known(&self, statement: &Statement<'_>, limit: u32) -> (Formatted, bool) {
        let mut found = Vec::new();
        let mut at = 0;
        while let Some(step) = self.steps.get(at) {
            step.template.decisions(statement, limit, &mut found);
            match step.next.get(found.as_slice()) {
                Some(Next::Step(next)) => at = *next,
                Some(Next::Done(template, seen)) => {
                    return (Some((statement.fill(template), seen.clone())), false);
                }
                None => break,
            }
        }
        (None, self.useless)
    }

    fn learn(
        &mut self,
        mut passes: Vec<Template>,
        seen: &SeenCases,
        statement: &Statement<'_>,
        limit: u32,
    ) -> bool {
        let Some(output) = passes.pop() else {
            return false;
        };
        passes.dedup();
        let mut found = Vec::new();
        let mut from: Option<(usize, Box<[u32]>)> = None;
        for template in passes {
            template.decisions(statement, limit, &mut found);
            let known = match &from {
                None if self.steps.is_empty() => None,
                None => Some(0),
                Some((step, decisions)) => match self
                    .steps
                    .get(*step)
                    .and_then(|step| step.next.get(decisions))
                {
                    Some(Next::Step(next)) => Some(*next),
                    Some(Next::Done(..)) => return false,
                    None => None,
                },
            };
            let at = match known {
                Some(at)
                    if self
                        .steps
                        .get(at)
                        .is_some_and(|step| step.template == template) =>
                {
                    at
                }
                Some(_) => return false,
                None if self.steps.iter().any(|step| step.template == template) => self
                    .steps
                    .iter()
                    .position(|step| step.template == template)
                    .unwrap_or(0),
                None => {
                    if self.steps.len() >= MOST_STEPS {
                        return false;
                    }
                    self.steps.push(Step {
                        template,
                        next: HashMap::new(),
                    });
                    self.steps.len() - 1
                }
            };
            if let Some((step, decisions)) = from.take()
                && let Some(step) = self.steps.get_mut(step)
            {
                drop(step.next.insert(decisions, Next::Step(at)));
            }
            from = Some((at, found.as_slice().into()));
        }
        let Some((step, decisions)) = from else {
            return false;
        };
        let Some(step) = self.steps.get_mut(step) else {
            return false;
        };
        match step.next.get(&decisions) {
            Some(Next::Done(template, _)) => **template == output,
            Some(Next::Step(_)) => false,
            None => {
                let done = Next::Done(Arc::new(output), seen.clone());
                drop(step.next.insert(decisions, done));
                true
            }
        }
    }
}
