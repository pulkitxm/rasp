use std::iter;

use markdown::{Constructs, Event, Indent, Kind as Side, Name, ParseOptions, Record, Reference};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    AtxHeading,
    AtxHeadingSequence,
    Autolink,
    AutolinkDestination,
    BlockQuote,
    BlockQuotePrefix,
    CharacterEscapeValue,
    CodeFenced,
    CodeFencedFence,
    CodeFencedFenceInfo,
    CodeFencedFenceMeta,
    CodeFencedFenceSequence,
    CodeFlowValue,
    CodeIndented,
    CodeText,
    CodeTextData,
    CodeTextPadding,
    Data,
    Definition,
    DefinitionDestination,
    DefinitionDestinationRaw,
    DefinitionDestinationString,
    DefinitionLabelString,
    Emphasis,
    EmphasisSequence,
    EmphasisText,
    FootnoteCall,
    FootnoteDefinition,
    FootnoteDefinitionLabelString,
    HeadingText,
    HtmlFlow,
    HtmlFlowData,
    HtmlText,
    HtmlTextData,
    Image,
    Invisible,
    Label,
    LabelText,
    LineEnding,
    LineEndingBlank,
    LinePrefix,
    Link,
    ListItemIndent,
    ListItemMarker,
    ListItemPrefix,
    ListItemPrefixWhitespace,
    ListItemValue,
    ListOrdered,
    ListUnordered,
    LiteralAutolink,
    MathFlow,
    MathText,
    MathTextData,
    Other,
    Paragraph,
    Reference,
    ReferenceString,
    Resource,
    ResourceDestination,
    ResourceDestinationLiteral,
    ResourceDestinationRaw,
    ResourceDestinationString,
    ResourceTitle,
    ResourceTitleString,
    SetextHeading,
    SetextHeadingLine,
    Strong,
    StrongSequence,
    StrongText,
    Table,
    TableCell,
    TableCellDivider,
    TableContent,
    TableDelimiterRow,
    TableRow,
    ThematicBreak,
    UndefinedCollapsed,
    UndefinedFull,
    UndefinedReference,
    UndefinedShortcut,
    Whitespace,
}

pub(super) const HEADINGS: &[Kind] = &[Kind::AtxHeading, Kind::SetextHeading];
pub(super) const LISTS: &[Kind] = &[Kind::ListOrdered, Kind::ListUnordered];
pub(super) const ROWS: &[Kind] = &[Kind::TableDelimiterRow, Kind::TableRow];

#[derive(Debug, Clone, Copy)]
pub(super) struct Token {
    pub(super) kind: Kind,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) start_line: usize,
    pub(super) end_line: usize,
    pub(super) parent: Option<usize>,
    pub(super) in_html: bool,
    after: usize,
}

#[derive(Debug, Default)]
pub(super) struct Tree<'a> {
    text: &'a str,
    tokens: Vec<Token>,
}

impl<'a> Tree<'a> {
    pub(super) fn parse(text: &'a str, line_starts: &[usize]) -> Self {
        let mut options = ParseOptions {
            constructs: Constructs {
                gfm_autolink_literal: true,
                gfm_footnote_definition: true,
                gfm_label_start_footnote: true,
                gfm_table: true,
                math_flow: true,
                math_text: true,
                ..Constructs::default()
            },
            ..ParseOptions::default()
        };
        let whole = markdown::record(text, &options).unwrap_or_default();
        options.constructs.code_indented = false;
        options.constructs.html_flow = false;
        let mut tree = Self {
            text,
            tokens: Vec::with_capacity(whole.events.len() >> 1),
        };
        let place = Place {
            byte: 0,
            line: 0,
            html: None,
        };
        Builder::new(&mut tree, place, whole, line_starts, &options).run();
        tree
    }

    pub(super) fn get(&self, id: usize) -> Option<&Token> {
        self.tokens.get(id)
    }

    pub(super) fn text(&self, token: &Token) -> &'a str {
        self.text.get(token.start..token.end).unwrap_or_default()
    }

    pub(super) fn all(&self) -> impl Iterator<Item = (usize, &Token)> {
        self.tokens.iter().enumerate()
    }

    pub(super) fn of(&self, kinds: &[Kind]) -> impl Iterator<Item = (usize, &Token)> {
        self.with_html(kinds).filter(|(_, token)| !token.in_html)
    }

    pub(super) fn with_html(&self, kinds: &[Kind]) -> impl Iterator<Item = (usize, &Token)> {
        self.all().filter(|(_, token)| kinds.contains(&token.kind))
    }

    pub(super) fn top(&self) -> impl Iterator<Item = (usize, &Token)> {
        self.siblings(0, self.tokens.len())
    }

    pub(super) fn children(&self, id: usize) -> impl Iterator<Item = (usize, &Token)> {
        let after = self.get(id).map_or(id, |token| token.after);
        self.siblings(id.saturating_add(1), after)
    }

    fn siblings(&self, first: usize, after: usize) -> impl Iterator<Item = (usize, &Token)> {
        let at = move |id: usize| {
            (id < after)
                .then(|| self.get(id).map(|token| (id, token)))
                .flatten()
        };
        iter::successors(at(first), move |(_, token)| at(token.after))
    }

    pub(super) fn before(&self, id: usize) -> Option<(usize, &Token)> {
        let parent = self.get(id)?.parent;
        let last = id.checked_sub(1).filter(|last| Some(*last) != parent)?;
        let up = |id: &usize| self.get(*id)?.parent;
        iter::successors(Some(last), up)
            .filter_map(|id| Some((id, self.get(id)?)))
            .find(|(_, token)| token.parent == parent)
    }

    pub(super) fn following(&self, id: usize) -> impl Iterator<Item = (usize, &Token)> {
        let parent = self.get(id).and_then(|token| token.parent);
        let end = parent.map_or(self.tokens.len(), |parent| self.after(parent));
        self.siblings(self.after(id), end)
    }

    pub(super) fn below(&self, id: usize) -> impl Iterator<Item = (usize, &Token)> {
        let after = self.get(id).map_or(id, |token| token.after);
        let first = id.saturating_add(1);
        let below = self.tokens.get(first..after).unwrap_or_default();
        below
            .iter()
            .enumerate()
            .map(move |(at, token)| (at.saturating_add(first), token))
    }

    pub(super) fn after(&self, id: usize) -> usize {
        self.get(id).map_or(id, |token| token.after)
    }

    pub(super) fn path(&self, id: usize, kinds: &[&[Kind]]) -> Vec<(usize, &Token)> {
        let Some((first, rest)) = kinds.split_first() else {
            return self.get(id).map(|token| (id, token)).into_iter().collect();
        };
        self.children(id)
            .filter(|(_, token)| first.contains(&token.kind))
            .flat_map(|(child, _)| self.path(child, rest))
            .collect()
    }

    pub(super) fn first(&self, id: usize, kinds: &[&[Kind]]) -> Option<&'a str> {
        self.path(id, kinds)
            .first()
            .map(|(_, token)| self.text(token))
    }

    pub(super) fn above(&self, id: usize, kinds: &[Kind]) -> Option<(usize, &Token)> {
        let up = |id: usize| {
            let parent = self.get(id)?.parent?;
            Some((parent, self.get(parent)?))
        };
        iter::successors(up(id), |(id, _)| up(*id)).find(|(_, token)| kinds.contains(&token.kind))
    }
}

#[derive(Clone, Copy)]
struct Place {
    byte: usize,
    line: usize,
    html: Option<usize>,
}

struct Builder<'t, 'a, 'b> {
    tree: &'t mut Tree<'a>,
    place: Place,
    events: Vec<Event>,
    undefined: Vec<markdown::Undefined>,
    indents: Vec<Indent>,
    leftovers: Vec<(usize, usize)>,
    markers: Vec<(usize, usize)>,
    brackets: Vec<(usize, usize)>,
    bracket_end: usize,
    line_starts: &'b [usize],
    inside_html: &'b ParseOptions,
    open: Vec<Option<usize>>,
    hoisted: Option<(usize, usize)>,
    padding: Option<(usize, usize)>,
    prefix_end: usize,
    at: usize,
}

const MOVES_ITS_SPACE_OUT: &[Name] = &[
    Name::BlockQuote,
    Name::Definition,
    Name::GfmFootnoteDefinition,
    Name::GfmTable,
    Name::GfmTableBody,
    Name::GfmTableCell,
    Name::GfmTableHead,
    Name::GfmTableRow,
    Name::HeadingAtx,
    Name::HeadingSetext,
    Name::HeadingSetextText,
    Name::HeadingSetextUnderline,
    Name::ListItem,
    Name::ListOrdered,
    Name::ListUnordered,
    Name::Paragraph,
    Name::ThematicBreak,
];

impl<'t, 'a, 'b> Builder<'t, 'a, 'b> {
    fn new(
        tree: &'t mut Tree<'a>,
        place: Place,
        record: Record,
        line_starts: &'b [usize],
        inside_html: &'b ParseOptions,
    ) -> Self {
        let Record {
            events,
            undefined,
            indents,
            mut leftovers,
            mut markers,
            mut brackets,
        } = record;
        leftovers.sort_unstable();
        markers.sort_unstable();
        brackets.sort_unstable_by(|a, b| b.cmp(a));
        Self {
            tree,
            place,
            events,
            undefined,
            indents,
            leftovers,
            markers,
            brackets,
            bracket_end: 0,
            line_starts,
            inside_html,
            open: Vec::new(),
            hoisted: None,
            padding: None,
            prefix_end: 0,
            at: 0,
        }
    }

    fn run(mut self) {
        self.walk();
        for undefined in std::mem::take(&mut self.undefined) {
            self.undefined(&undefined);
        }
    }

    fn walk(&mut self) {
        while let Some(event) = self.events.get(self.at) {
            let (name, index, line) = (event.name.clone(), event.point.index, event.point.line);
            if event.kind == Side::Enter {
                self.enter(&name, index, line);
            } else {
                self.exit(&name, index, line);
            }
            self.at = self.at.saturating_add(1);
        }
    }

    fn enter(&mut self, name: &Name, index: usize, line: usize) {
        if self.hoisted.is_none_or(|(at, _)| self.at > at) {
            self.hoisted = self.space_to_move_out(name);
            if let Some((at, end)) = self.hoisted
                && at != self.at
            {
                self.push_whole(Kind::LinePrefix, index, end, line);
            }
        }
        let start = match self.hoisted {
            Some((at, _)) if at == self.at => return self.pass(),
            Some((_, end)) => end,
            None => index,
        };
        match name {
            Name::ListItem => self.open.push(None),
            Name::Data => self.data(),
            Name::CodeText | Name::MathText => self.raw_text(name, index, line),
            Name::SpaceOrTab => {
                let kind = self.space(index);
                self.open(kind, start, line);
            }
            Name::GfmAutolinkLiteralEmail
            | Name::GfmAutolinkLiteralMailto
            | Name::GfmAutolinkLiteralXmpp
                if self.is_in_brackets(index) =>
            {
                self.open(Kind::Data, start, line);
            }
            Name::GfmAutolinkLiteralMailto | Name::GfmAutolinkLiteralXmpp => {
                let text = self.slice(index, self.end_of(self.at));
                let scheme = text.find(':').map_or(0, |at| at.saturating_add(1));
                self.open(Kind::LiteralAutolink, start.saturating_add(scheme), line);
            }
            Name::HtmlFlow => self.html(index, line),
            _ if is_raw_piece(name) => self.raw_piece(name, index, line),
            _ => self.open(kind_of(name), start, line),
        }
    }

    fn exit(&mut self, name: &Name, index: usize, line: usize) {
        if matches!(
            name,
            Name::LineEnding
                | Name::BlankLineEnding
                | Name::BlockQuotePrefix
                | Name::ListItemPrefix
                | Name::GfmFootnoteDefinitionPrefix
        ) {
            self.prefix_end = index;
        }
        let is_link_without_text = matches!(name, Name::LabelLink | Name::LabelImage)
            && self.name_at(self.at.saturating_add(1)) == Some(&Name::LabelEnd);
        let (end, end_line) = match name {
            Name::CodeFenced => self.end_in_containers(index, line),
            _ => (index, line),
        };
        self.close(end, end_line);
        if is_link_without_text {
            self.push_whole(Kind::LabelText, index, index, line);
        }
    }

    fn end_in_containers(&self, index: usize, line: usize) -> (usize, usize) {
        let after = self.events.get(self.at.saturating_add(1)..);
        let exits = after.unwrap_or_default().iter();
        exits
            .take_while(|event| event.kind == Side::Exit)
            .map(|event| (event.point.index, event.point.line))
            .fold((index, line), std::cmp::min)
    }

    fn pass(&mut self) {
        self.at = self.at.saturating_add(1);
        self.prefix_end = self.index_at(self.at);
    }

    fn name_at(&self, at: usize) -> Option<&Name> {
        self.events.get(at).map(|event| &event.name)
    }

    fn index_at(&self, at: usize) -> usize {
        self.events.get(at).map_or(0, |event| event.point.index)
    }

    fn end_of(&self, at: usize) -> usize {
        self.index_at(at.saturating_add(1))
    }

    fn slice(&self, start: usize, end: usize) -> &'a str {
        let start = start.saturating_add(self.place.byte);
        let end = end.saturating_add(self.place.byte);
        self.tree.text.get(start..end).unwrap_or_default()
    }

    fn space_to_move_out(&self, name: &Name) -> Option<(usize, usize)> {
        if !MOVES_ITS_SPACE_OUT.contains(name) || *name == Name::GfmTableCell {
            return None;
        }
        let rest = self.events.get(self.at..)?;
        let inside = rest.iter().position(|event| {
            event.kind == Side::Exit || !MOVES_ITS_SPACE_OUT.contains(&event.name)
        })?;
        let event = rest.get(inside)?;
        let at = self.at.saturating_add(inside);
        (event.kind == Side::Enter && event.name == Name::SpaceOrTab).then(|| (at, self.end_of(at)))
    }

    fn space(&mut self, index: usize) -> Kind {
        let parent = self.open.iter().rev().flatten().next();
        let parent = parent.and_then(|id| self.tree.get(*id));
        match parent.map(|token| token.kind) {
            Some(Kind::BlockQuotePrefix) => return Kind::Invisible,
            Some(Kind::ListItemPrefix) => return Kind::ListItemPrefixWhitespace,
            Some(Kind::AtxHeading | Kind::TableCell | Kind::TableRow | Kind::TableDelimiterRow)
                if index != self.prefix_end =>
            {
                return Kind::Whitespace;
            }
            _ => {}
        }
        if index != self.prefix_end {
            return Kind::Other;
        }
        self.prefix_end = self.end_of(self.at);
        if self.is_indent(index) {
            Kind::ListItemIndent
        } else {
            Kind::LinePrefix
        }
    }

    fn is_in_brackets(&mut self, index: usize) -> bool {
        while let Some((_, end)) = self.brackets.pop_if(|(start, _)| *start < index) {
            self.bracket_end = self.bracket_end.max(end);
        }
        index < self.bracket_end
    }

    fn is_indent(&self, index: usize) -> bool {
        let column = |at: usize| self.events.get(at).map_or(0, |event| event.point.column);
        let width = column(self.at.saturating_add(1)).saturating_sub(column(self.at));
        let first = self.indents.partition_point(|indent| indent.index < index);
        self.indents
            .get(first..)
            .unwrap_or_default()
            .iter()
            .take_while(|indent| indent.index == index)
            .any(|indent| indent.columns == 0 || indent.columns == width)
    }

    fn data(&mut self) {
        let (start, end) = (self.index_at(self.at), self.end_of(self.at));
        let line = self.events.get(self.at).map_or(0, |event| event.point.line);
        let mut inside = between(&self.leftovers, start, end);
        if !self.is_in_a_span() {
            inside.extend(between(&self.markers, start, end));
            inside.sort_unstable();
        }
        let mut from = start;
        for (leftover, to) in inside {
            if leftover < from {
                continue;
            }
            if leftover > from {
                self.push_whole(Kind::Data, from, leftover, line);
            }
            self.push_whole(Kind::Data, leftover, to, line);
            from = to;
        }
        if from < end || start == end {
            self.push_whole(Kind::Data, from, end, line);
        }
        self.at = self.at.saturating_add(1);
    }

    fn is_in_a_span(&self) -> bool {
        let spans = [Kind::EmphasisText, Kind::LabelText, Kind::StrongText];
        self.open.iter().flatten().any(|id| {
            let token = self.tree.get(*id);
            token.is_some_and(|token| spans.contains(&token.kind))
        })
    }

    fn raw_text(&mut self, name: &Name, index: usize, line: usize) {
        self.open(kind_of(name), index, line);
        let first = self.at.saturating_add(3);
        let exit = self.exit_of(name);
        let pieces: Vec<usize> = (first..exit)
            .filter(|at| {
                let event = self.events.get(*at);
                event.is_some_and(|event| event.kind == Side::Enter && is_raw_piece(&event.name))
            })
            .collect();
        let text = |at: usize| self.slice(self.index_at(at), self.end_of(at));
        let is_space = |piece: Option<char>| matches!(piece, Some(' ' | '\n'));
        let holds_text = pieces
            .iter()
            .any(|at| text(*at).contains(|c| c != ' ' && c != '\n'));
        self.padding = match (pieces.first(), pieces.last()) {
            (Some(first), Some(last))
                if holds_text
                    && is_space(text(*first).chars().next())
                    && is_space(text(*last).chars().next_back()) =>
            {
                Some((*first, *last))
            }
            _ => None,
        };
    }

    fn raw_piece(&mut self, name: &Name, mut start: usize, line: usize) {
        let mut end = self.end_of(self.at);
        let (is_first, is_last) = self.padding.map_or((false, false), |(first, last)| {
            (self.at == first, self.at == last)
        });
        if is_first {
            self.push_whole(Kind::CodeTextPadding, start, start.saturating_add(1), line);
            start = start.saturating_add(1);
        }
        let has_end = is_last && start < end;
        end = end.saturating_sub(usize::from(has_end));
        if start < end {
            self.push_raw(kind_of(name), start, end, line);
        }
        if has_end {
            self.push_whole(Kind::CodeTextPadding, end, end.saturating_add(1), line);
        }
        if *name == Name::LineEnding {
            self.prefix_end = self.end_of(self.at);
        }
        self.at = self.at.saturating_add(1);
    }

    fn push_raw(&mut self, kind: Kind, start: usize, end: usize, line: usize) {
        let (from, to) = (
            start.saturating_add(self.place.byte),
            end.saturating_add(self.place.byte),
        );
        match self.tree.tokens.last_mut() {
            Some(last) if last.kind == kind && last.end == from && kind != Kind::LineEnding => {
                last.end = to;
            }
            _ => self.push_whole(kind, start, end, line),
        }
    }

    fn exit_of(&self, name: &Name) -> usize {
        self.events
            .get(self.at..)
            .unwrap_or_default()
            .iter()
            .position(|event| event.kind == Side::Exit && event.name == *name)
            .map_or(self.at, |at| at.saturating_add(self.at))
    }

    fn html(&mut self, index: usize, line: usize) {
        self.open(Kind::HtmlFlow, index, line);
        let exit = self.exit_of(&Name::HtmlFlow);
        let end = self.index_at(exit);
        if is_html_comment(self.slice(index, end)) {
            return;
        }
        let end_line = self.events.get(exit).map_or(line, |event| event.point.line);
        let line = line.saturating_add(self.place.line);
        let end_line = end_line.saturating_add(self.place.line);
        let first_byte = self.start_of(line);
        let end_byte = match self.line_starts.get(end_line) {
            Some(next) => next.saturating_sub(1),
            None => self.tree.text.len(),
        };
        let part = self.tree.text.get(first_byte..end_byte).unwrap_or_default();
        let record = markdown::record(part, self.inside_html).unwrap_or_default();
        let place = Place {
            byte: first_byte,
            line: line.saturating_sub(1),
            html: self.open.last().copied().flatten(),
        };
        let (starts, options) = (self.line_starts, self.inside_html);
        Builder::new(&mut *self.tree, place, record, starts, options).run();
        self.at = exit;
        let exit = self.events.get(exit);
        if let Some((end, line)) = exit.map(|event| (event.point.index, event.point.line)) {
            self.close(end, line);
        }
    }

    fn start_of(&self, line: usize) -> usize {
        let at = line.saturating_sub(1);
        self.line_starts.get(at).copied().unwrap_or_default()
    }

    fn open(&mut self, kind: Kind, start: usize, line: usize) {
        let parent = self.open.iter().rev().flatten().next().copied();
        let id = self.tree.tokens.len();
        let start = start.saturating_add(self.place.byte);
        let line = line.saturating_add(self.place.line);
        self.tree.tokens.push(Token {
            kind,
            start,
            end: start,
            start_line: line,
            end_line: line,
            parent: parent.or(self.place.html),
            in_html: self.place.html.is_some(),
            after: id.saturating_add(1),
        });
        self.open.push(Some(id));
    }

    fn close(&mut self, end: usize, line: usize) {
        let after = self.tree.tokens.len();
        if let Some(Some(id)) = self.open.pop()
            && let Some(token) = self.tree.tokens.get_mut(id)
        {
            token.end = end.saturating_add(self.place.byte).max(token.start);
            token.end_line = line.saturating_add(self.place.line);
            token.after = after;
            if matches!(token.kind, Kind::ListOrdered | Kind::ListUnordered) {
                self.end_list(id);
            }
        }
    }

    fn end_list(&mut self, id: usize) {
        if self
            .tree
            .get(id)
            .is_some_and(|list| list.end == self.tree.text.len())
        {
            return;
        }
        let inner = self
            .tree
            .children(id)
            .filter(|(_, child)| {
                !matches!(
                    child.kind,
                    Kind::LineEnding
                        | Kind::LineEndingBlank
                        | Kind::LinePrefix
                        | Kind::ListItemIndent
                        | Kind::Other
                )
            })
            .last()
            .map(|(_, child)| (child.end, child.end_line, child.after));
        let Some((end, end_line, after)) = inner else {
            return;
        };
        let Some(list) = self.tree.tokens.get_mut(id) else {
            return;
        };
        list.end = end;
        list.end_line = end_line;
        let after_list = std::mem::replace(&mut list.after, after);
        let parent = list.parent;
        let moved = self.tree.tokens.get_mut(after..after_list);
        for token in moved.into_iter().flatten() {
            if token.parent == Some(id) {
                token.parent = parent;
            }
        }
    }

    fn push_whole(&mut self, kind: Kind, start: usize, end: usize, line: usize) {
        self.open(kind, start, line);
        self.close(end, line);
    }

    fn undefined(&mut self, undefined: &markdown::Undefined) {
        let kind = match undefined.reference {
            Reference::Shortcut => Kind::UndefinedShortcut,
            Reference::Collapsed => Kind::UndefinedCollapsed,
            Reference::Full => Kind::UndefinedFull,
        };
        let (line, end_line) = (self.line_of(undefined.start), self.line_of(undefined.end));
        self.open(kind, undefined.start, line);
        self.open(Kind::UndefinedReference, undefined.start, line);
        if undefined.label_start < undefined.label_end {
            let (start, end) = (undefined.label_start, undefined.label_end);
            self.push_whole(Kind::Data, start, end, self.line_of(start));
        }
        for event in &undefined.inside {
            if event.kind == Side::Enter {
                let kind = match kind_of(&event.name) {
                    Kind::LiteralAutolink => Kind::Data,
                    kind => kind,
                };
                self.open(kind, event.point.index, event.point.line);
            } else {
                self.close(event.point.index, event.point.line);
            }
        }
        self.close(undefined.end, end_line);
        self.close(undefined.end, end_line);
    }

    fn line_of(&self, index: usize) -> usize {
        let byte = index.saturating_add(self.place.byte);
        self.line_starts
            .partition_point(|start| *start <= byte)
            .saturating_sub(self.place.line)
    }
}

fn between(places: &[(usize, usize)], start: usize, end: usize) -> Vec<(usize, usize)> {
    let first = places.partition_point(|(from, _)| *from < start);
    let places = places.get(first..).unwrap_or_default().iter().copied();
    places.take_while(|(_, to)| *to <= end).collect()
}

const fn is_raw_piece(name: &Name) -> bool {
    matches!(
        name,
        Name::CodeTextData | Name::MathTextData | Name::LineEnding
    )
}

pub(super) fn is_html_comment(text: &str) -> bool {
    text.strip_prefix("<!--")
        .and_then(|rest| rest.strip_suffix("-->"))
        .is_some_and(|inside| {
            !inside.starts_with('>') && !inside.starts_with("->") && !inside.ends_with('-')
        })
}

const fn kind_of(name: &Name) -> Kind {
    match name {
        Name::Autolink => Kind::Autolink,
        Name::AutolinkEmail | Name::AutolinkProtocol => Kind::AutolinkDestination,
        Name::BlankLineEnding => Kind::LineEndingBlank,
        Name::BlockQuote => Kind::BlockQuote,
        Name::BlockQuotePrefix => Kind::BlockQuotePrefix,
        Name::BlockQuoteMarker => Kind::Invisible,
        Name::CharacterEscapeValue => Kind::CharacterEscapeValue,
        Name::CodeFenced => Kind::CodeFenced,
        Name::CodeFencedFence => Kind::CodeFencedFence,
        Name::CodeFencedFenceInfo => Kind::CodeFencedFenceInfo,
        Name::CodeFencedFenceMeta => Kind::CodeFencedFenceMeta,
        Name::CodeFencedFenceSequence => Kind::CodeFencedFenceSequence,
        Name::CodeFlowChunk => Kind::CodeFlowValue,
        Name::CodeIndented => Kind::CodeIndented,
        Name::CodeText => Kind::CodeText,
        Name::CodeTextData => Kind::CodeTextData,
        Name::Data => Kind::Data,
        Name::Definition => Kind::Definition,
        Name::DefinitionDestination => Kind::DefinitionDestination,
        Name::DefinitionDestinationRaw => Kind::DefinitionDestinationRaw,
        Name::DefinitionDestinationString => Kind::DefinitionDestinationString,
        Name::DefinitionLabelString => Kind::DefinitionLabelString,
        Name::GfmAutolinkLiteralEmail
        | Name::GfmAutolinkLiteralProtocol
        | Name::GfmAutolinkLiteralWww => Kind::LiteralAutolink,
        Name::GfmFootnoteCall => Kind::FootnoteCall,
        Name::GfmFootnoteDefinition => Kind::FootnoteDefinition,
        Name::GfmFootnoteDefinitionLabelString => Kind::FootnoteDefinitionLabelString,
        Name::HeadingAtx => Kind::AtxHeading,
        Name::HeadingAtxSequence => Kind::AtxHeadingSequence,
        Name::HeadingAtxText | Name::HeadingSetextText => Kind::HeadingText,
        Name::HeadingSetext => Kind::SetextHeading,
        Name::HeadingSetextUnderline => Kind::SetextHeadingLine,
        Name::HtmlFlow => Kind::HtmlFlow,
        Name::HtmlFlowData => Kind::HtmlFlowData,
        Name::HtmlText => Kind::HtmlText,
        Name::HtmlTextData => Kind::HtmlTextData,
        Name::LineEnding => Kind::LineEnding,
        Name::ListOrdered => Kind::ListOrdered,
        Name::ListUnordered => Kind::ListUnordered,
        Name::ListItemMarker => Kind::ListItemMarker,
        Name::ListItemPrefix => Kind::ListItemPrefix,
        Name::ListItemValue => Kind::ListItemValue,
        Name::MathFlow => Kind::MathFlow,
        Name::Paragraph => Kind::Paragraph,
        Name::ThematicBreak => Kind::ThematicBreak,
        _ => kind_inside_text(name),
    }
}

const fn kind_inside_text(name: &Name) -> Kind {
    match name {
        Name::Emphasis => Kind::Emphasis,
        Name::EmphasisSequence => Kind::EmphasisSequence,
        Name::EmphasisText => Kind::EmphasisText,
        Name::Image => Kind::Image,
        Name::Label => Kind::Label,
        Name::LabelText => Kind::LabelText,
        Name::Link => Kind::Link,
        Name::MathText => Kind::MathText,
        Name::MathTextData => Kind::MathTextData,
        Name::Reference => Kind::Reference,
        Name::ReferenceString => Kind::ReferenceString,
        Name::Resource => Kind::Resource,
        Name::ResourceDestination => Kind::ResourceDestination,
        Name::ResourceDestinationLiteral => Kind::ResourceDestinationLiteral,
        Name::ResourceDestinationRaw => Kind::ResourceDestinationRaw,
        Name::ResourceDestinationString => Kind::ResourceDestinationString,
        Name::ResourceTitle => Kind::ResourceTitle,
        Name::ResourceTitleString => Kind::ResourceTitleString,
        Name::Strong => Kind::Strong,
        Name::StrongSequence => Kind::StrongSequence,
        Name::StrongText => Kind::StrongText,
        Name::GfmTable => Kind::Table,
        Name::GfmTableCell | Name::GfmTableDelimiterCell => Kind::TableCell,
        Name::GfmTableCellDivider => Kind::TableCellDivider,
        Name::GfmTableCellText | Name::GfmTableDelimiterFiller | Name::GfmTableDelimiterMarker => {
            Kind::TableContent
        }
        Name::GfmTableDelimiterRow => Kind::TableDelimiterRow,
        Name::GfmTableRow => Kind::TableRow,
        _ => Kind::Other,
    }
}
