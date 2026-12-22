use super::tokens::{Fault, Kind, Mark, Stage, Style, Token, Tokens};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    StreamStart,
    ImplicitDocumentStart,
    DocumentStart,
    DocumentContent,
    DocumentEnd,
    BlockNode,
    BlockSequenceEntry { first: bool },
    IndentlessSequenceEntry,
    BlockMappingKey { first: bool },
    BlockMappingValue,
    FlowSequenceEntry { first: bool },
    FlowSequenceMappingKey,
    FlowSequenceMappingValue,
    FlowSequenceMappingEnd,
    FlowMappingKey { first: bool },
    FlowMappingValue { empty: bool },
    End,
}

#[derive(Debug, Default)]
pub(super) struct Properties {
    pub(super) anchor: Option<String>,
    pub(super) tag: String,
}

#[derive(Debug)]
pub(super) enum Data {
    StreamStart,
    StreamEnd,
    DocumentStart,
    DocumentEnd,
    Alias(String),
    Scalar(Properties, String, Style),
    SequenceStart(Properties),
    MappingStart(Properties),
    CollectionEnd,
}

#[derive(Debug)]
pub(super) struct Event {
    pub(super) start: Mark,
    pub(super) data: Data,
}

#[derive(Debug)]
pub(super) struct Events<'a> {
    tokens: Tokens<'a>,
    state: State,
    states: Vec<State>,
    marks: Vec<Mark>,
    tags: Vec<(String, String)>,
}

fn fault<T>(context: Mark, problem: &str, mark: Mark) -> Result<T, Fault> {
    Err(Fault {
        stage: Stage::Parser,
        problem: problem.to_owned(),
        context,
        mark,
    })
}

const fn empty_scalar(start: Mark) -> Event {
    let properties = Properties {
        anchor: None,
        tag: String::new(),
    };
    Event {
        start,
        data: Data::Scalar(properties, String::new(), Style::Plain),
    }
}

impl<'a> Events<'a> {
    pub(super) fn new(raw: &'a [u8]) -> Self {
        Self {
            tokens: Tokens::new(raw),
            state: State::StreamStart,
            states: Vec::new(),
            marks: Vec::new(),
            tags: Vec::new(),
        }
    }

    pub(super) fn next(&mut self) -> Result<Event, Fault> {
        match self.state {
            State::StreamStart => {
                let token = self.tokens.take()?;
                self.state = State::ImplicitDocumentStart;
                Ok(Event {
                    start: token.start,
                    data: Data::StreamStart,
                })
            }
            State::ImplicitDocumentStart => self.document_start(true),
            State::DocumentStart => self.document_start(false),
            State::DocumentContent => self.document_content(),
            State::DocumentEnd => self.document_end(),
            State::BlockNode => self.node(true, false),
            State::BlockSequenceEntry { first } => self.block_sequence_entry(first),
            State::IndentlessSequenceEntry => self.indentless_sequence_entry(),
            State::BlockMappingKey { first } => self.block_mapping_key(first),
            State::BlockMappingValue => self.block_mapping_value(),
            State::FlowSequenceEntry { first } => self.flow_sequence_entry(first),
            State::FlowSequenceMappingKey => self.flow_sequence_mapping_key(),
            State::FlowSequenceMappingValue => self.flow_sequence_mapping_value(),
            State::FlowSequenceMappingEnd => {
                let token = self.tokens.peek()?;
                self.state = State::FlowSequenceEntry { first: false };
                Ok(Event {
                    start: token.start,
                    data: Data::CollectionEnd,
                })
            }
            State::FlowMappingKey { first } => self.flow_mapping_key(first),
            State::FlowMappingValue { empty } => self.flow_mapping_value(empty),
            State::End => Ok(Event {
                start: Mark::default(),
                data: Data::StreamEnd,
            }),
        }
    }

    fn pop_state(&mut self) {
        self.state = self.states.pop().unwrap_or(State::End);
    }

    fn node_then(&mut self, next: State, block: bool, indentless: bool) -> Result<Event, Fault> {
        self.states.push(next);
        self.node(block, indentless)
    }

    fn end_collection(&mut self) -> Result<Event, Fault> {
        let token = self.tokens.take()?;
        self.pop_state();
        _ = self.marks.pop();
        Ok(Event {
            start: token.start,
            data: Data::CollectionEnd,
        })
    }

    fn open_collection(&mut self, first: bool) -> Result<(), Fault> {
        if first {
            let token = self.tokens.take()?;
            self.marks.push(token.start);
        }
        Ok(())
    }

    fn unexpected(&mut self, problem: &str, token: &Token) -> Result<Event, Fault> {
        fault(self.marks.pop().unwrap_or_default(), problem, token.start)
    }

    fn document_start(&mut self, implicit: bool) -> Result<Event, Fault> {
        let mut token = self.tokens.peek()?;
        while !implicit && token.kind == Kind::DocumentEnd {
            _ = self.tokens.take()?;
            token = self.tokens.peek()?;
        }
        let start = token.start;
        if token.kind == Kind::StreamEnd {
            _ = self.tokens.take()?;
            self.state = State::End;
            return Ok(Event {
                start,
                data: Data::StreamEnd,
            });
        }
        let explicit = matches!(
            token.kind,
            Kind::VersionDirective | Kind::TagDirective | Kind::DocumentStart
        );
        self.directives()?;
        if implicit && !explicit {
            self.state = State::BlockNode;
        } else {
            let token = self.tokens.peek()?;
            if token.kind != Kind::DocumentStart {
                return fault(
                    Mark::default(),
                    "did not find expected <document start>",
                    token.start,
                );
            }
            _ = self.tokens.take()?;
            self.state = State::DocumentContent;
        }
        self.states.push(State::DocumentEnd);
        Ok(Event {
            start,
            data: Data::DocumentStart,
        })
    }

    fn directives(&mut self) -> Result<(), Fault> {
        let mut has_version = false;
        loop {
            let token = self.tokens.peek()?;
            let problem = match token.kind {
                Kind::VersionDirective => {
                    let token = self.tokens.take()?;
                    if has_version {
                        "found duplicate %YAML directive"
                    } else if token.text == "1.1" {
                        has_version = true;
                        continue;
                    } else {
                        "found incompatible YAML document"
                    }
                }
                Kind::TagDirective => {
                    let token = self.tokens.take()?;
                    if self.add_tag(token.text, token.suffix) {
                        continue;
                    }
                    "found duplicate %TAG directive"
                }
                _ => break,
            };
            return fault(Mark::default(), problem, token.start);
        }
        _ = self.add_tag("!".to_owned(), "!".to_owned());
        _ = self.add_tag("!!".to_owned(), super::LONG_TAG_PREFIX.to_owned());
        Ok(())
    }

    fn add_tag(&mut self, handle: String, prefix: String) -> bool {
        let is_new = self.tags.iter().all(|(known, _)| *known != handle);
        if is_new {
            self.tags.push((handle, prefix));
        }
        is_new
    }

    fn document_content(&mut self) -> Result<Event, Fault> {
        let token = self.tokens.peek()?;
        if matches!(
            token.kind,
            Kind::VersionDirective
                | Kind::TagDirective
                | Kind::DocumentStart
                | Kind::DocumentEnd
                | Kind::StreamEnd
        ) {
            self.pop_state();
            return Ok(empty_scalar(token.start));
        }
        self.node(true, false)
    }

    fn document_end(&mut self) -> Result<Event, Fault> {
        let token = self.tokens.peek()?;
        if token.kind == Kind::DocumentEnd {
            _ = self.tokens.take()?;
        }
        self.tags.clear();
        self.state = State::DocumentStart;
        Ok(Event {
            start: token.start,
            data: Data::DocumentEnd,
        })
    }

    fn properties(&mut self) -> Result<(Mark, Option<String>, Option<Token>), Fault> {
        let start = self.tokens.peek()?.start;
        let mut anchor = None;
        let mut tag = None;
        for _ in 0..2 {
            match self.tokens.peek()?.kind {
                Kind::Anchor if anchor.is_none() => anchor = Some(self.tokens.take()?.text),
                Kind::Tag if tag.is_none() => tag = Some(self.tokens.take()?),
                _ => break,
            }
        }
        Ok((start, anchor, tag))
    }

    fn resolve_tag(&self, start: Mark, tag: Option<Token>) -> Result<String, Fault> {
        let Some(tag) = tag else {
            return Ok(String::new());
        };
        if tag.text.is_empty() {
            return Ok(tag.suffix);
        }
        let known = self.tags.iter().find(|(handle, _)| *handle == tag.text);
        match known {
            Some((_, prefix)) if !(prefix.is_empty() && tag.suffix.is_empty()) => {
                Ok(format!("{prefix}{}", tag.suffix))
            }
            _ => fault(start, "found undefined tag handle", tag.start),
        }
    }

    fn node(&mut self, block: bool, indentless: bool) -> Result<Event, Fault> {
        if self.tokens.peek()?.kind == Kind::Alias {
            let token = self.tokens.take()?;
            self.pop_state();
            return Ok(Event {
                start: token.start,
                data: Data::Alias(token.text),
            });
        }
        let (start, anchor, tag) = self.properties()?;
        let token = self.tokens.peek()?;
        let tag = self.resolve_tag(start, tag)?;
        let has_properties = anchor.is_some() || !tag.is_empty();
        let properties = Properties { anchor, tag };
        let data = match token.kind {
            Kind::BlockEntry if indentless => {
                self.state = State::IndentlessSequenceEntry;
                Data::SequenceStart(properties)
            }
            Kind::Scalar => {
                self.pop_state();
                let token = self.tokens.take()?;
                Data::Scalar(properties, token.text, token.style)
            }
            Kind::FlowSequenceStart => {
                self.state = State::FlowSequenceEntry { first: true };
                Data::SequenceStart(properties)
            }
            Kind::FlowMappingStart => {
                self.state = State::FlowMappingKey { first: true };
                Data::MappingStart(properties)
            }
            Kind::BlockSequenceStart if block => {
                self.state = State::BlockSequenceEntry { first: true };
                Data::SequenceStart(properties)
            }
            Kind::BlockMappingStart if block => {
                self.state = State::BlockMappingKey { first: true };
                Data::MappingStart(properties)
            }
            _ if has_properties => {
                self.pop_state();
                Data::Scalar(properties, String::new(), Style::Plain)
            }
            _ => return fault(start, "did not find expected node content", token.start),
        };
        Ok(Event { start, data })
    }

    fn block_sequence_entry(&mut self, first: bool) -> Result<Event, Fault> {
        self.open_collection(first)?;
        let token = self.tokens.peek()?;
        let next = State::BlockSequenceEntry { first: false };
        match token.kind {
            Kind::BlockEntry => {
                _ = self.tokens.take()?;
                let content = self.tokens.peek()?.kind;
                if !matches!(content, Kind::BlockEntry | Kind::BlockEnd) {
                    return self.node_then(next, true, false);
                }
                self.state = next;
                Ok(empty_scalar(token.end))
            }
            Kind::BlockEnd => self.end_collection(),
            _ => self.unexpected("did not find expected '-' indicator", &token),
        }
    }

    fn indentless_sequence_entry(&mut self) -> Result<Event, Fault> {
        let token = self.tokens.peek()?;
        if token.kind == Kind::BlockEntry {
            _ = self.tokens.take()?;
            let next = State::IndentlessSequenceEntry;
            let content = self.tokens.peek()?.kind;
            if !matches!(
                content,
                Kind::BlockEntry | Kind::Key | Kind::Value | Kind::BlockEnd
            ) {
                return self.node_then(next, true, false);
            }
            self.state = next;
            return Ok(empty_scalar(token.end));
        }
        self.pop_state();
        Ok(Event {
            start: token.start,
            data: Data::CollectionEnd,
        })
    }

    fn block_mapping_key(&mut self, first: bool) -> Result<Event, Fault> {
        self.open_collection(first)?;
        let token = self.tokens.peek()?;
        match token.kind {
            Kind::Key => {
                _ = self.tokens.take()?;
                self.block_mapping_item(State::BlockMappingValue, token.end)
            }
            Kind::BlockEnd => self.end_collection(),
            _ => self.unexpected("did not find expected key", &token),
        }
    }

    fn block_mapping_item(&mut self, next: State, mark: Mark) -> Result<Event, Fault> {
        let content = self.tokens.peek()?.kind;
        if !matches!(content, Kind::Key | Kind::Value | Kind::BlockEnd) {
            return self.node_then(next, true, true);
        }
        self.state = next;
        Ok(empty_scalar(mark))
    }

    fn block_mapping_value(&mut self) -> Result<Event, Fault> {
        let token = self.tokens.peek()?;
        let next = State::BlockMappingKey { first: false };
        if token.kind == Kind::Value {
            _ = self.tokens.take()?;
            return self.block_mapping_item(next, token.end);
        }
        self.state = next;
        Ok(empty_scalar(token.start))
    }

    fn flow_sequence_entry(&mut self, first: bool) -> Result<Event, Fault> {
        self.open_collection(first)?;
        let mut token = self.tokens.peek()?;
        if token.kind != Kind::FlowSequenceEnd && !first {
            if token.kind != Kind::FlowEntry {
                return self.unexpected("did not find expected ',' or ']'", &token);
            }
            _ = self.tokens.take()?;
            token = self.tokens.peek()?;
        }
        match token.kind {
            Kind::FlowSequenceEnd => self.end_collection(),
            Kind::Key => {
                _ = self.tokens.take()?;
                self.state = State::FlowSequenceMappingKey;
                Ok(Event {
                    start: token.start,
                    data: Data::MappingStart(Properties::default()),
                })
            }
            _ => self.node_then(State::FlowSequenceEntry { first: false }, false, false),
        }
    }

    fn flow_sequence_mapping_key(&mut self) -> Result<Event, Fault> {
        let token = self.tokens.peek()?;
        let next = State::FlowSequenceMappingValue;
        if !matches!(
            token.kind,
            Kind::Value | Kind::FlowEntry | Kind::FlowSequenceEnd
        ) {
            return self.node_then(next, false, false);
        }
        _ = self.tokens.take()?;
        self.state = next;
        Ok(empty_scalar(token.end))
    }

    fn flow_sequence_mapping_value(&mut self) -> Result<Event, Fault> {
        let token = self.tokens.peek()?;
        let next = State::FlowSequenceMappingEnd;
        if token.kind == Kind::Value {
            _ = self.tokens.take()?;
            let content = self.tokens.peek()?.kind;
            if !matches!(content, Kind::FlowEntry | Kind::FlowSequenceEnd) {
                return self.node_then(next, false, false);
            }
        }
        self.state = next;
        Ok(empty_scalar(token.start))
    }

    fn flow_mapping_key(&mut self, first: bool) -> Result<Event, Fault> {
        self.open_collection(first)?;
        let mut token = self.tokens.peek()?;
        if token.kind != Kind::FlowMappingEnd && !first {
            if token.kind != Kind::FlowEntry {
                return self.unexpected("did not find expected ',' or '}'", &token);
            }
            _ = self.tokens.take()?;
            token = self.tokens.peek()?;
        }
        match token.kind {
            Kind::FlowMappingEnd => self.end_collection(),
            Kind::Key => {
                _ = self.tokens.take()?;
                let next = State::FlowMappingValue { empty: false };
                let token = self.tokens.peek()?;
                if !matches!(
                    token.kind,
                    Kind::Value | Kind::FlowEntry | Kind::FlowMappingEnd
                ) {
                    return self.node_then(next, false, false);
                }
                self.state = next;
                Ok(empty_scalar(token.start))
            }
            _ => self.node_then(State::FlowMappingValue { empty: true }, false, false),
        }
    }

    fn flow_mapping_value(&mut self, empty: bool) -> Result<Event, Fault> {
        let mut token = self.tokens.peek()?;
        let next = State::FlowMappingKey { first: false };
        if !empty && token.kind == Kind::Value {
            _ = self.tokens.take()?;
            token = self.tokens.peek()?;
            if !matches!(token.kind, Kind::FlowEntry | Kind::FlowMappingEnd) {
                return self.node_then(next, false, false);
            }
        }
        self.state = next;
        Ok(empty_scalar(token.start))
    }
}
