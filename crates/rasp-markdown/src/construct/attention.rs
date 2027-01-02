use crate::event::{Event, Kind, Name, Point};
use crate::record;
use crate::resolve::Name as ResolveName;
use crate::state::{Name as StateName, State};
use crate::subtokenize::Subresult;
use crate::tokenizer::Tokenizer;
use crate::util::char::{
    Kind as CharacterKind, after_index as char_after_index, before_index as char_before_index,
    classify_opt,
};
use alloc::{collections::BTreeMap, vec, vec::Vec};

#[derive(Debug)]
struct Sequence {
    marker: u8,
    parent: Option<usize>,
    index: usize,
    start_point: Point,
    end_point: Point,
    size: usize,
    open: bool,
    close: bool,
}

pub fn start(tokenizer: &mut Tokenizer) -> State {
    if (tokenizer.parse_state.options.constructs.attention
        && matches!(tokenizer.current, Some(b'*' | b'_')))
        || (tokenizer.parse_state.options.constructs.gfm_strikethrough
            && tokenizer.current == Some(b'~'))
    {
        tokenizer.tokenize_state.marker = tokenizer.current.unwrap();
        tokenizer.enter(Name::AttentionSequence);
        State::Retry(StateName::AttentionInside)
    } else {
        State::Nok
    }
}

pub fn inside(tokenizer: &mut Tokenizer) -> State {
    if tokenizer.current == Some(tokenizer.tokenize_state.marker) {
        tokenizer.consume();
        State::Next(StateName::AttentionInside)
    } else {
        tokenizer.exit(Name::AttentionSequence);
        tokenizer.register_resolver(ResolveName::Attention);
        tokenizer.tokenize_state.marker = 0;
        State::Ok
    }
}

#[derive(Clone, Copy)]
struct Opener {
    sequence: usize,
    depth: usize,
    since: usize,
}

#[derive(Default)]
struct Openers {
    list: Vec<Opener>,
    failed: [Option<usize>; 6],
}

fn kind_of_closer(sequence: &Sequence) -> usize {
    let size = match (sequence.marker, sequence.size) {
        (b'~', 1 | 2) => sequence.size,
        (b'~', _) => 0,
        _ => sequence.size % 3,
    };
    size * 2 + usize::from(sequence.open)
}

fn matches(tokenizer: &Tokenizer, open: &Sequence, close: &Sequence) -> bool {
    if (open.close || close.open)
        && !close.size.is_multiple_of(3)
        && (open.size + close.size).is_multiple_of(3)
    {
        return false;
    }

    close.marker != b'~'
        || (close.size == open.size
            && close.size <= 2
            && (close.size != 1 || tokenizer.parse_state.options.gfm_strikethrough_single_tilde))
}

pub fn resolve(tokenizer: &mut Tokenizer) -> Option<Subresult> {
    let mut sequences = get_sequences(tokenizer);

    let mut open: Vec<usize> = vec![];
    let mut groups: BTreeMap<(u8, Option<usize>), Openers> = BTreeMap::new();

    for close in 0..sequences.len() {
        let now = close * 2;
        let group = groups
            .entry((sequences[close].marker, sequences[close].parent))
            .or_default();

        while group
            .list
            .last()
            .is_some_and(|opener| open.get(opener.depth) != Some(&opener.sequence))
        {
            group.list.pop();
        }

        while sequences[close].close && sequences[close].size > 0 {
            let kind = kind_of_closer(&sequences[close]);
            let found = group
                .list
                .iter()
                .rposition(|opener| {
                    group.failed[kind].is_some_and(|failed| opener.since <= failed)
                        || matches(tokenizer, &sequences[opener.sequence], &sequences[close])
                })
                .filter(|at| {
                    matches(
                        tokenizer,
                        &sequences[group.list[*at].sequence],
                        &sequences[close],
                    )
                });
            let Some(found) = found else {
                group.failed[kind] = Some(now);
                break;
            };

            group.list.truncate(found + 1);
            let opener = &mut group.list[found];
            opener.since = now;
            let opener = *opener;
            open.truncate(opener.depth + 1);
            match_sequences(tokenizer, &mut sequences, opener.sequence, close);

            if sequences[opener.sequence].size == 0 {
                group.list.pop();
                open.pop();
            }
        }

        if sequences[close].open && sequences[close].size > 0 {
            group.list.push(Opener {
                sequence: close,
                depth: open.len(),
                since: now + 1,
            });
            open.push(close);
        }
    }

    for sequence in sequences.iter().filter(|sequence| sequence.size > 0) {
        record::marker(tokenizer, &sequence.start_point, &sequence.end_point);
        tokenizer.events[sequence.index].name = Name::Data;
        tokenizer.events[sequence.index + 1].name = Name::Data;
    }

    tokenizer.map.consume(&mut tokenizer.events);
    None
}

fn get_sequences(tokenizer: &mut Tokenizer) -> Vec<Sequence> {
    let mut index = 0;
    let mut stack = vec![];
    let mut sequences = vec![];

    while index < tokenizer.events.len() {
        let enter = &tokenizer.events[index];

        if enter.name == Name::AttentionSequence {
            if enter.kind == Kind::Enter {
                let end = index + 1;
                let exit = &tokenizer.events[end];

                let marker = tokenizer.parse_state.bytes[enter.point.index];
                let before_char = char_before_index(tokenizer.parse_state.bytes, enter.point.index);
                let before = classify_opt(before_char);
                let after_char = char_after_index(tokenizer.parse_state.bytes, exit.point.index);
                let after = classify_opt(after_char);
                let open = after == CharacterKind::Other
                    || (after == CharacterKind::Punctuation && before != CharacterKind::Other)
                    || (marker != b'~' && matches!(after_char, Some('*' | '_')))
                    || (marker != b'~'
                        && tokenizer.parse_state.options.constructs.gfm_strikethrough
                        && matches!(after_char, Some('~')));
                let close = before == CharacterKind::Other
                    || (before == CharacterKind::Punctuation && after != CharacterKind::Other)
                    || (marker != b'~' && matches!(before_char, Some('*' | '_')))
                    || (marker != b'~'
                        && tokenizer.parse_state.options.constructs.gfm_strikethrough
                        && matches!(before_char, Some('~')));

                sequences.push(Sequence {
                    index,
                    parent: stack.last().copied(),
                    start_point: enter.point.clone(),
                    end_point: exit.point.clone(),
                    size: exit.point.index - enter.point.index,
                    open: if marker == b'_' {
                        open && (before != CharacterKind::Other || !close)
                    } else {
                        open
                    },
                    close: if marker == b'_' {
                        close && (after != CharacterKind::Other || !open)
                    } else {
                        close
                    },
                    marker,
                });
            }
        } else if enter.kind == Kind::Enter {
            stack.push(index);
        } else {
            stack.pop();
        }

        index += 1;
    }

    sequences
}

#[allow(clippy::too_many_lines)]
fn match_sequences(
    tokenizer: &mut Tokenizer,
    sequences: &mut [Sequence],
    open: usize,
    close: usize,
) {
    let take = if sequences[open].size > 1 && sequences[close].size > 1 {
        2
    } else {
        1
    };

    let (group_name, seq_name, text_name) = if sequences[open].marker == b'~' {
        (
            Name::GfmStrikethrough,
            Name::GfmStrikethroughSequence,
            Name::GfmStrikethroughText,
        )
    } else if take == 1 {
        (Name::Emphasis, Name::EmphasisSequence, Name::EmphasisText)
    } else {
        (Name::Strong, Name::StrongSequence, Name::StrongText)
    };
    let open_index = sequences[open].index;
    let close_index = sequences[close].index;
    let open_exit = sequences[open].end_point.clone();
    let close_enter = sequences[close].start_point.clone();

    sequences[open].size -= take;
    sequences[close].size -= take;
    sequences[open].end_point.column -= take;
    sequences[open].end_point.index -= take;
    sequences[close].start_point.column += take;
    sequences[close].start_point.index += take;

    tokenizer.map.add_before(
        open_index + 2,
        0,
        vec![
            Event {
                kind: Kind::Enter,
                name: group_name.clone(),
                point: sequences[open].end_point.clone(),
                link: None,
            },
            Event {
                kind: Kind::Enter,
                name: seq_name.clone(),
                point: sequences[open].end_point.clone(),
                link: None,
            },
            Event {
                kind: Kind::Exit,
                name: seq_name.clone(),
                point: open_exit.clone(),
                link: None,
            },
            Event {
                kind: Kind::Enter,
                name: text_name.clone(),
                point: open_exit,
                link: None,
            },
        ],
    );
    tokenizer.map.add(
        close_index,
        0,
        vec![
            Event {
                kind: Kind::Exit,
                name: text_name,
                point: close_enter.clone(),
                link: None,
            },
            Event {
                kind: Kind::Enter,
                name: seq_name.clone(),
                point: close_enter,
                link: None,
            },
            Event {
                kind: Kind::Exit,
                name: seq_name,
                point: sequences[close].start_point.clone(),
                link: None,
            },
            Event {
                kind: Kind::Exit,
                name: group_name,
                point: sequences[close].start_point.clone(),
                link: None,
            },
        ],
    );

    if sequences[close].size == 0 {
        tokenizer.map.add(close_index, 2, vec![]);
    } else {
        tokenizer.events[close_index].point = sequences[close].start_point.clone();
    }

    if sequences[open].size == 0 {
        tokenizer.map.add(open_index, 2, vec![]);
    } else {
        tokenizer.events[open_index + 1].point = sequences[open].end_point.clone();
    }
}
