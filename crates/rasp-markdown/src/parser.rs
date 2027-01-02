use crate::ParseOptions;
use crate::event::{Event, Point};
use crate::message;
use crate::record::Record;
use crate::state::{Name as StateName, State};
use crate::subtokenize::subtokenize;
use crate::tokenizer::Tokenizer;
use crate::util::location::Location;
use crate::util::normalize_identifier::normalize_identifier_up_to;
use alloc::{collections::BTreeSet, string::String, vec::Vec};
use core::cell::RefCell;

#[derive(Debug)]
pub struct ParseState<'a> {
    pub location: Option<Location>,
    pub options: &'a ParseOptions,
    pub bytes: &'a [u8],
    pub definitions: Definitions,
    pub gfm_footnote_definitions: Definitions,
    pub record: Option<RefCell<Record>>,
}

#[derive(Debug, Default)]
pub struct Definitions {
    known: BTreeSet<String>,
    longest: usize,
}

impl Definitions {
    fn append(&mut self, identifiers: Vec<String>) {
        for identifier in identifiers {
            self.longest = self.longest.max(identifier.len());
            self.known.insert(identifier);
        }
    }

    pub fn contains(&self, prefix: &str, value: &[u8]) -> bool {
        !self.known.is_empty()
            && normalize_identifier_up_to(value, self.longest * MOST_TIMES_SHORTER).is_some_and(
                |identifier| self.known.contains(&(String::from(prefix) + &identifier)),
            )
    }
}

const MOST_TIMES_SHORTER: usize = 4;

pub fn record(value: &str, options: &ParseOptions) -> Result<Record, message::Message> {
    let (events, state) = parse_into(value, options, Some(RefCell::default()))?;
    let record = state.record.map(RefCell::into_inner).unwrap_or_default();
    Ok(Record { events, ..record })
}

pub fn parse<'a>(
    value: &'a str,
    options: &'a ParseOptions,
) -> Result<(Vec<Event>, ParseState<'a>), message::Message> {
    parse_into(value, options, None)
}

fn parse_into<'a>(
    value: &'a str,
    options: &'a ParseOptions,
    record: Option<RefCell<Record>>,
) -> Result<(Vec<Event>, ParseState<'a>), message::Message> {
    let bytes = value.as_bytes();

    let mut parse_state = ParseState {
        options,
        bytes,
        location: if options.mdx_esm_parse.is_some() || options.mdx_expression_parse.is_some() {
            Some(Location::new(bytes))
        } else {
            None
        },
        definitions: Definitions::default(),
        gfm_footnote_definitions: Definitions::default(),
        record,
    };

    let start = Point {
        line: 1,
        column: 1,
        index: 0,
        vs: 0,
    };
    let mut tokenizer = Tokenizer::new(start, &parse_state);

    let state = tokenizer.push(
        (0, 0),
        (parse_state.bytes.len(), 0),
        State::Next(StateName::DocumentStart),
    );
    let mut result = tokenizer.flush(state, true)?;
    let mut events = tokenizer.events;

    loop {
        let fn_defs = &mut parse_state.gfm_footnote_definitions;
        let defs = &mut parse_state.definitions;
        fn_defs.append(result.gfm_footnote_definitions);
        defs.append(result.definitions);

        if result.done {
            return Ok((events, parse_state));
        }

        result = subtokenize(&mut events, &parse_state, None)?;
    }
}
