use crate::event::{Event, Kind, Name, Point};
use crate::tokenizer::{LabelKind, LabelStart, Tokenizer};
use alloc::vec::Vec;

#[derive(Debug, Default)]
pub struct Record {
    pub events: Vec<Event>,
    pub undefined: Vec<Undefined>,
    pub indents: Vec<Indent>,
    pub leftovers: Vec<(usize, usize)>,
    pub markers: Vec<(usize, usize)>,
    pub brackets: Vec<(usize, usize)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reference {
    Shortcut,
    Collapsed,
    Full,
}

#[derive(Debug)]
pub struct Undefined {
    pub reference: Reference,
    pub start: usize,
    pub end: usize,
    pub label_start: usize,
    pub label_end: usize,
    pub inside: Vec<Event>,
}

#[derive(Clone, Copy, Debug)]
pub struct Indent {
    pub index: usize,
    pub columns: usize,
}

pub fn indent(tokenizer: &Tokenizer, columns: usize) {
    if let Some(record) = &tokenizer.parse_state.record {
        record.borrow_mut().indents.push(Indent {
            index: tokenizer.point.index,
            columns,
        });
    }
}

pub fn leftover(tokenizer: &Tokenizer, start: &Point, end: &Point) {
    if let Some(record) = &tokenizer.parse_state.record {
        record.borrow_mut().leftovers.push((start.index, end.index));
    }
}

pub fn marker(tokenizer: &Tokenizer, start: &Point, end: &Point) {
    if let Some(record) = &tokenizer.parse_state.record {
        record.borrow_mut().markers.push((start.index, end.index));
    }
}

pub fn bracket(tokenizer: &Tokenizer, opened: &LabelStart) {
    if let Some(record) = &tokenizer.parse_state.record {
        let start = tokenizer.events[opened.start.0].point.index;
        let brackets = &mut record.borrow_mut().brackets;
        brackets.push((start, tokenizer.point.index));
    }
}

pub fn undefined(tokenizer: &Tokenizer, failed: Option<&LabelStart>) {
    if let Some(record) = &tokenizer.parse_state.record
        && let Some(found) = find(tokenizer, failed)
    {
        append(&mut record.borrow_mut().undefined, found, tokenizer);
    }
}

fn find(tokenizer: &Tokenizer, failed: Option<&LabelStart>) -> Option<Undefined> {
    let bytes = tokenizer.parse_state.bytes;
    let is_open_footnote = |index: usize| {
        let is_it = |start: &LabelStart| {
            start.start.0 == index
                && matches!(
                    start.kind,
                    LabelKind::GfmFootnote | LabelKind::GfmUndefinedFootnote
                )
        };
        failed.is_some_and(is_it)
            || tokenizer
                .tokenize_state
                .label_starts_loose
                .iter()
                .rev()
                .any(is_it)
    };
    let is_closed = |index: usize| {
        let closed = tokenizer.tokenize_state.labels.iter().rev();
        closed.into_iter().any(|label| label.start.0 == index)
    };
    let mut index = tokenizer.events.len();

    while index > 0 {
        index -= 1;
        let event = &tokenizer.events[index];

        if event.kind == Kind::Exit {
            continue;
        }

        let is_footnote = event.name == Name::GfmFootnoteCallLabel;

        if (matches!(event.name, Name::LabelImage | Name::LabelLink) && !is_closed(index))
            || (is_footnote && is_open_footnote(index))
        {
            let inside = tokenizer.events[index..]
                .iter()
                .filter(|event| is_kept(&event.name))
                .cloned()
                .collect();
            let end = tokenizer.events.last()?.point.index;
            let label_start = if is_footnote {
                tokenizer.events[index + 3].point.index
            } else {
                end
            };
            return Some(Undefined {
                reference: Reference::Shortcut,
                start: event.point.index,
                end,
                label_start,
                label_end: if is_footnote { label_start + 1 } else { end },
                inside,
            });
        }

        if is_kept(&event.name)
            && bytes[event.point.index..tokenizer.events[index + 1].point.index].contains(&b']')
        {
            return None;
        }
    }

    None
}

fn append(known: &mut Vec<Undefined>, mut found: Undefined, tokenizer: &Tokenizer) {
    let is_empty = found.inside.is_empty() && found.label_start == found.label_end;

    if let Some(before) = known.last_mut()
        && before.end == found.start
    {
        if is_empty {
            before.reference = Reference::Collapsed;
            before.end = found.end;
        } else {
            found.reference = Reference::Full;
            found.start = before.start;
            known.pop();
        }
    }

    let bytes = tokenizer.parse_state.bytes;
    let holds_text = found.label_start != found.label_end
        || found
            .inside
            .chunk_by(|first, second| first.kind == Kind::Enter && second.kind == Kind::Exit)
            .any(|pair| match pair {
                [enter, exit] => bytes[enter.point.index..exit.point.index]
                    .iter()
                    .any(|byte| !byte.is_ascii_whitespace()),
                _ => false,
            });

    if holds_text {
        known.push(found);
    }
}

const fn is_kept(name: &Name) -> bool {
    matches!(
        name,
        Name::AttentionSequence
            | Name::Autolink
            | Name::AutolinkEmail
            | Name::AutolinkMarker
            | Name::AutolinkProtocol
            | Name::CodeTextData
            | Name::CodeTextSequence
            | Name::Data
            | Name::GfmAutolinkLiteralProtocol
            | Name::GfmAutolinkLiteralWww
            | Name::HtmlText
            | Name::HtmlTextData
            | Name::LineEnding
            | Name::MathText
            | Name::MathTextData
            | Name::MathTextSequence
    )
}
