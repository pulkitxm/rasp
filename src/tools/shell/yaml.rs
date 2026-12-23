use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use oxc_allocator::Allocator;
use oxc_formatter_yaml::yaml_parser::ast::{
    BlockScalar, Content, FlowSequenceEntry, MappingItem, Node,
};
use oxc_formatter_yaml::yaml_parser::{ErrorKind, Parser, Span};

use super::text::Text;
use crate::fmt::depth::{MAX_NESTING, Syntax, nesting};

const MOST_COPIED: usize = 32 << 20;
const MERGED_ENTRY: usize = 16;
pub(super) const TOO_REPEATED: &str = "it repeats too much text to check all of it";

type Entry = (String, Rc<Value>);

#[derive(Debug)]
pub(super) enum Value {
    Text(Text),
    List(Vec<Rc<Self>>),
    Map(Vec<(String, Rc<Self>)>),
    Reference(Rc<Self>),
    Other,
}

impl Value {
    pub(super) fn get(&self, key: &str) -> Option<&Rc<Self>> {
        self.entries()
            .iter()
            .rev()
            .find_map(|(name, value)| (name == key).then_some(value))
    }

    pub(super) fn weight(&self) -> usize {
        let length = |value: &Self| value.text().map_or(0, |text| text.value.len());
        let items = self.items().iter().map(|item| length(item) + 1);
        1 + length(self) + self.entries().len() + items.sum::<usize>()
    }

    pub(super) fn entries(&self) -> &[(String, Rc<Self>)] {
        match self {
            Self::Map(entries) => entries,
            _ => &[],
        }
    }

    pub(super) fn items(&self) -> &[Rc<Self>] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }

    pub(super) const fn text(&self) -> Option<&Text> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(super) enum Refused {
    Invalid(String),
    TooDeep,
    TooRepeated,
}

impl From<Refused> for String {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::Invalid(error) => format!("not valid YAML: {error}"),
            Refused::TooDeep => format!("nested more than {MAX_NESTING} levels deep"),
            Refused::TooRepeated => TOO_REPEATED.to_owned(),
        }
    }
}

pub(super) fn read(source: &str) -> Result<Vec<Rc<Value>>, Refused> {
    if nesting(source, Syntax::Yaml) > MAX_NESTING {
        return Err(Refused::TooDeep);
    }
    let allocator = Allocator::new();
    let root = Parser::new(&allocator, source)
        .parse()
        .map_err(|error| match error.kind {
            ErrorKind::TooDeep => Refused::TooDeep,
            _ => Refused::Invalid(error.to_string()),
        })?;
    let documents = root.children.iter();
    let contents = documents.filter_map(|document| document.body.content.as_deref());
    let mut reader = Reader {
        source,
        anchors: HashMap::new(),
        level: 0,
        deepest: 0,
        copied: 0,
    };
    let read = |node| {
        reader.anchors.clear();
        let value = reader.value(node);
        if reader.deepest > MAX_NESTING {
            return Err(Refused::TooDeep);
        }
        if reader.copied > MOST_COPIED {
            return Err(Refused::TooRepeated);
        }
        Ok(value)
    };
    contents.map(read).collect()
}

struct Reader<'a> {
    source: &'a str,
    anchors: HashMap<&'a str, (Rc<Value>, usize)>,
    level: usize,
    deepest: usize,
    copied: usize,
}

impl Reader<'_> {
    fn value(&mut self, node: &Node<'_>) -> Rc<Value> {
        self.level += 1;
        let outside = std::mem::replace(&mut self.deepest, self.level);
        let content = self.content(node);
        self.level -= 1;
        let height = self.deepest - self.level;
        self.deepest = self.deepest.max(outside);
        let tag = node
            .props
            .tag
            .as_ref()
            .map(|tag| tag.span.slice(self.source));
        let value = match (tag, content) {
            (Some("!reference"), content) => Rc::new(Value::Reference(content)),
            (Some(tag), _) if tag != "!" && !tag.starts_with("!!") => Rc::new(Value::Other),
            (_, content) => content,
        };
        if let Some(anchor) = &node.props.anchor {
            let name = anchor.span.slice(self.source).trim_start_matches('&');
            drop(self.anchors.insert(name, (Rc::clone(&value), height)));
        }
        value
    }

    fn below(&mut self, node: Option<&Node<'_>>) -> Rc<Value> {
        node.map_or_else(|| Rc::new(Value::Other), |node| self.value(node))
    }

    fn mapping(&mut self, items: &[MappingItem<'_>]) -> Value {
        let mut entries = Vec::with_capacity(items.len());
        for item in items {
            let key = self.below(item.key_content());
            let value = self.below(item.value_content());
            if let Some(key) = key.text()
                && self.copy(key.value.len()).is_some()
            {
                entries.push((key.value.clone(), value));
            }
        }
        let (merges, mut own): (Vec<_>, Vec<_>) =
            entries.into_iter().partition(|(key, _)| key == "<<");
        if !merges.is_empty() {
            let _is_whole = self.merge(&merges, &mut own);
        }
        Value::Map(own)
    }

    fn copy(&mut self, size: usize) -> Option<()> {
        self.copied += size;
        (self.copied <= MOST_COPIED).then_some(())
    }

    fn merge(&mut self, merges: &[Entry], own: &mut Vec<Entry>) -> Option<()> {
        let mut known: HashSet<String> = own.iter().map(|(key, _)| key.clone()).collect();
        for (_, merge) in merges {
            let single = matches!(**merge, Value::Map(_)).then_some(merge);
            for map in single.into_iter().chain(merge.items()) {
                self.copy(1)?;
                for (key, value) in map.entries() {
                    self.copy(key.len() + MERGED_ENTRY)?;
                    if known.insert(key.clone()) {
                        own.push((key.clone(), Rc::clone(value)));
                    }
                }
            }
        }
        Some(())
    }

    fn content(&mut self, node: &Node<'_>) -> Rc<Value> {
        let source = self.source;
        Rc::new(match &node.content {
            Content::Plain(scalar) => Value::Text(folded(source, scalar.span, false)),
            Content::QuoteSingle(scalar) => {
                let inner = folded(source, inside(scalar.span), false);
                Value::Text(unquoted(&inner, |rest| {
                    rest.starts_with("''").then(|| (2, "'".to_owned()))
                }))
            }
            Content::QuoteDouble(scalar) => {
                let inner = folded(source, inside(scalar.span), true);
                Value::Text(unquoted(&inner, escape))
            }
            Content::BlockLiteral(block) => Value::Text(literal(source, block)),
            Content::BlockFolded(block) => Value::Text(joined(&literal(source, block))),
            Content::Mapping(mapped) => self.mapping(&mapped.children),
            Content::FlowMapping(mapped) => self.mapping(&mapped.children),
            Content::Sequence(list) => {
                let items = list.children.iter();
                Value::List(
                    items
                        .map(|item| self.below(item.content.as_deref()))
                        .collect(),
                )
            }
            Content::FlowSequence(list) => {
                let items = list.children.iter().map(|entry| match entry {
                    FlowSequenceEntry::Item(node) => self.value(node),
                    FlowSequenceEntry::Pair(_) => Rc::new(Value::Other),
                });
                Value::List(items.collect())
            }
            Content::Alias(alias) => {
                let name = alias.span.slice(source).trim_start_matches('*');
                let known = self.anchors.get(name);
                let Some((value, height)) = known.filter(|(_, height)| *height <= MAX_NESTING)
                else {
                    return Rc::new(Value::Other);
                };
                self.deepest = self.deepest.max(self.level - 1 + height);
                return Rc::clone(value);
            }
        })
    }
}

const fn inside(span: Span) -> Span {
    Span {
        start: span.start + 1,
        end: span.end - 1,
    }
}

fn lines(source: &str, start: usize, end: usize) -> impl Iterator<Item = (usize, &str)> {
    let mut at = start;
    let text = source.get(start..end).unwrap_or_default();
    text.split_inclusive('\n').map(move |line| {
        let from = at;
        at += line.len();
        (from, line.trim_end_matches(['\n', '\r']))
    })
}

fn folded(source: &str, span: Span, escapes: bool) -> Text {
    let mut out = Text::default();
    let (start, end) = (span.start as usize, span.end as usize);
    let last = source
        .get(start..end)
        .unwrap_or_default()
        .matches('\n')
        .count();
    let mut blank = 0;
    for (count, (at, line)) in lines(source, start, end).enumerate() {
        let mut text = if count > 0 {
            line.trim_start_matches([' ', '\t'])
        } else {
            line
        };
        let from = at + line.len() - text.len();
        if count < last {
            text = text.trim_end_matches([' ', '\t']);
        }
        if count > 0 && text.is_empty() && count < last {
            blank += 1;
            continue;
        }
        if count > 0 {
            let slashes = out.value.len() - out.value.trim_end_matches('\\').len();
            let breaks = if blank > 0 {
                "\n".repeat(blank)
            } else {
                " ".to_owned()
            };
            if !escapes || slashes % 2 == 0 {
                out.push(&breaks, at.saturating_sub(1));
            } else {
                out.push("\n", at.saturating_sub(1));
            }
            blank = 0;
        }
        out.push(text, from);
    }
    out
}

pub(super) fn unquoted(text: &Text, read: impl Fn(&str) -> Option<(usize, String)>) -> Text {
    let mut out = Text::default();
    let mut at = 0;
    while let Some(rest) = text.value.get(at..).filter(|rest| !rest.is_empty()) {
        let place = text.place(at).unwrap_or_default();
        let (len, piece) = read(rest).unwrap_or_else(|| {
            let len = rest.chars().next().map_or(1, char::len_utf8);
            (len, rest.get(..len).unwrap_or_default().to_owned())
        });
        out.push(&piece, place);
        at += len;
    }
    out
}

fn escape(rest: &str) -> Option<(usize, String)> {
    let next = rest.strip_prefix('\\')?.chars().next()?;
    let digits = match next {
        'x' => 2,
        'u' => 4,
        'U' => 8,
        _ => 0,
    };
    if digits > 0 {
        let number = |text: &str| u32::from_str_radix(text.get(2..2 + digits)?, 16).ok();
        let code = number(rest)?;
        let next = rest
            .get(2 + digits..)
            .filter(|next| next.starts_with("\\u"));
        if let (0xd800..0xdc00, Some(low @ 0xdc00..0xe000)) = (code, next.and_then(number)) {
            let whole = 0x1_0000 + ((code - 0xd800) << 10) + (low - 0xdc00);
            return Some((2 * (2 + digits), char::from_u32(whole)?.to_string()));
        }
        let char = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
        return Some((2 + digits, char.to_string()));
    }
    let char = match next {
        '\n' => return Some((2, String::new())),
        '0' => '\0',
        'a' => '\u{7}',
        'b' => '\u{8}',
        't' | '\t' => '\t',
        'n' => '\n',
        'v' => '\u{b}',
        'f' => '\u{c}',
        'r' => '\r',
        'e' => '\u{1b}',
        'N' => '\u{85}',
        '_' => '\u{a0}',
        'L' => '\u{2028}',
        'P' => '\u{2029}',
        other => other,
    };
    Some((1 + next.len_utf8(), char.to_string()))
}

fn literal(source: &str, block: &BlockScalar) -> Text {
    let mut out = Text::default();
    let indent = block.content_indent as usize;
    let (start, end) = (block.content_start as usize, block.content_end as usize);
    for (at, line) in lines(source, start, end) {
        let spaces = line.len() - line.trim_start_matches(' ').len();
        let cut = spaces.min(indent);
        out.push(line.get(cut..).unwrap_or_default(), at + cut);
        out.push("\n", at + line.len());
    }
    out
}

fn joined(text: &Text) -> Text {
    let mut out = Text::default();
    let mut at = 0_usize;
    let mut blank = 0;
    let mut before: Option<bool> = None;
    for line in text.value.split_inclusive('\n') {
        let words = line.trim_end_matches('\n');
        let place = |offset| text.place(offset).unwrap_or_default();
        if words.is_empty() {
            blank += 1;
        } else {
            let deeper = words.starts_with([' ', '\t']);
            if let Some(last) = before {
                let kept = deeper || last;
                let breaks = blank + usize::from(kept);
                let gap = if breaks == 0 {
                    " ".to_owned()
                } else {
                    "\n".repeat(breaks)
                };
                out.push(&gap, place(at.saturating_sub(1)));
            }
            out.push(words, place(at));
            before = Some(deeper);
            blank = 0;
        }
        at += line.len();
    }
    out.push("\n", text.place(at.saturating_sub(1)).unwrap_or_default());
    out
}

#[cfg(test)]
mod tests {
    use super::{Refused, Value, read};

    fn items(source: &str) -> Vec<(String, Vec<usize>)> {
        let documents = read(source).unwrap();
        let lists = documents.iter().flat_map(|document| document.items());
        lists
            .filter_map(|item| item.text())
            .map(|text| {
                let places = (0..text.value.len()).filter_map(|at| text.place(at));
                (text.value.clone(), places.collect())
            })
            .collect()
    }

    #[test]
    fn every_style_gives_the_value_that_yaml_defines() {
        for (source, value) in [
            ("- a b\n", "a b"),
            ("- a\n  b\n\n  c\n", "a b\nc"),
            ("- ! 'a'\n", "a"),
            ("- 'it''s'\n", "it's"),
            ("- 'a\n  b'\n", "a b"),
            ("- \"a\\tb\\n\\\"\\x41\\u00e9\\\\\"\n", "a\tb\n\"A\u{e9}\\"),
            ("- \"a\\\n  b\"\n", "ab"),
            ("- |\n  a\n\n    b\n  c\n", "a\n\n  b\nc\n"),
            ("- |-\n  a\n", "a\n"),
            ("- |2\n    a\n", "  a\n"),
            ("- >\n  a\n  b\n\n  c\n", "a b\nc\n"),
            ("- >\n  a\n    b\n  c\n", "a\n  b\nc\n"),
            ("- |\r\n  a\r\n  b\r\n", "a\nb\n"),
            ("- a \\\n  b\n", "a \\ b"),
            ("- 'a \\\n  b'\n", "a \\ b"),
            ("- \"\\ud83d\\ude80!\"\n", "\u{1f680}!"),
            ("- \"\\ud83d a \\ude80\"\n", "\u{fffd} a \u{fffd}"),
        ] {
            let found = items(source);
            assert_eq!(found.first().unwrap().0, value, "{source:?}");
        }
    }

    #[test]
    fn every_character_knows_its_place() {
        for source in [
            "- a \u{e9} b\n- c\n",
            "- 'a b' # c\n- \"d e\"\n",
            "- |\n  a $b\n    c\n- >\n  d\n  e\n",
        ] {
            for (value, places) in items(source) {
                for (byte, place) in value.bytes().zip(places) {
                    let there = source.as_bytes()[place];
                    assert!(
                        byte == there || (byte == b' ' && there == b'\n'),
                        "{source:?} {value:?} {place}"
                    );
                }
            }
        }
    }

    #[test]
    fn aliases_merges_and_references_are_followed() {
        let source = "\
base: &base
  a: &a [x, y]
  b: 1
job:
  <<: *base
  b: 2
  c: !reference [base, a]
  d: *a
  e: *missing
  f: !vault z
";
        let documents = read(source).unwrap();
        let job = documents.first().unwrap().get("job").unwrap();
        assert_eq!(job.get("a").unwrap().items().len(), 2);
        assert_eq!(job.get("b").unwrap().text().unwrap().value, "2");
        assert!(
            matches!(&**job.get("c").unwrap(), Value::Reference(names) if names.items().len() == 2)
        );
        assert_eq!(job.get("d").unwrap().items().len(), 2);
        assert!(matches!(**job.get("e").unwrap(), Value::Other));
        assert!(matches!(**job.get("f").unwrap(), Value::Other));
        assert!(matches!(read("a: [b"), Err(Refused::Invalid(_))));
    }

    #[test]
    fn hidden_levels_are_refused_and_wide_files_are_read() {
        for (open, again) in [
            ("", "["),
            ("a:\t", "["),
            ("--- ", "{? "),
            ("\u{feff}", "- "),
            ("a: [it's, ", "["),
            ("# a\r", "["),
            ("a:\t# b >\n  ", "- ? "),
            ("a:\t# b >\r  ", ": "),
            ("[", ": "),
            ("[", ":\n"),
        ] {
            let source = open.to_owned() + &again.repeat(200_000);
            let found =
                crate::fmt::on_large_stack(|| read(&source).map(|found| found.len())).unwrap();
            assert!(matches!(found, Err(Refused::TooDeep)), "{open:?}");
        }
        for wide in [
            format!("a: \"{}\"\n", "b".repeat(50_000)),
            format!("# {}\na: b\n", "-".repeat(50_000)),
            "- [b]\n".repeat(50_000),
        ] {
            assert_eq!(read(&wide).unwrap().len(), 1);
        }
        let key = |at| format!("  a{at}: b\n");
        let map: String = (0..1000).map(key).collect();
        let job = |at| format!("j{at}:\n  <<: *a\n");
        let jobs: String = (0..1800).map(job).collect();
        let merges = format!("a: &a\n{map}{jobs}");
        assert!(matches!(read(&merges), Err(Refused::TooRepeated)));
        let jobs: String = (0..900).map(job).collect();
        let document = format!("---\na: &a\n{map}{jobs}");
        assert_eq!(read(&document).unwrap().len(), 1);
        assert!(matches!(
            read(&document.repeat(2)),
            Err(Refused::TooRepeated)
        ));
        let long = format!("a: &a {}\n", "x".repeat(100_000));
        for copy in ["*a : 1", "? *a", "{*a : 1}"] {
            let copies = format!("{long}b:\n{}", format!("  - {copy}\n").repeat(1_000));
            assert!(matches!(read(&copies), Err(Refused::TooRepeated)), "{copy}");
        }
        let names = format!("{long}b:\n{}", "  - !reference [*a]\n".repeat(1_000));
        assert_eq!(read(&names).unwrap().len(), 1);
        let empty = format!("a: &a\n{}", "  - {}\n".repeat(10_000));
        let empty = empty + &(0..5_000).map(job).collect::<String>();
        assert!(matches!(read(&empty), Err(Refused::TooRepeated)));
        let chain = |links: usize| {
            let link = |at| format!("- &a{} [*a{at}]\n", at + 1);
            "- &a0 [b]\n".to_owned() + &(0..links).map(link).collect::<String>()
        };
        assert_eq!(read(&chain(900)).unwrap().len(), 1);
        assert!(matches!(read(&chain(5_000)), Err(Refused::TooDeep)));
        let same = "- &a [b]\n".to_owned() + &"- &a [*a]\n".repeat(5_000);
        assert!(matches!(read(&same), Err(Refused::TooDeep)));
    }
}
