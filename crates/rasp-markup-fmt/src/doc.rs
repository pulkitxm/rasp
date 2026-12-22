use crate::config::{LayoutOptions, LineBreak};
use std::borrow::Cow;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Debug)]
pub(crate) enum Doc<'a> {
    Nil,
    Alt(Box<Doc<'a>>, Box<Doc<'a>>),
    Nest(usize, Box<Doc<'a>>),
    Text(Cow<'a, str>),
    HardLine,
    EmptyLine,
    Line { space: bool },
    BreakParent,
    Group(Vec<Doc<'a>>),
    List(Vec<Doc<'a>>),
    Fill(Vec<Doc<'a>>),
}

impl<'a> Doc<'a> {
    pub(crate) fn text(s: impl Into<Cow<'a, str>>) -> Self {
        Self::Text(s.into())
    }

    pub(crate) fn char(c: char) -> Self {
        Self::Text(c.to_string().into())
    }

    pub(crate) const fn nil() -> Self {
        Self::Nil
    }

    pub(crate) const fn space() -> Self {
        Self::Text(Cow::Borrowed(" "))
    }

    pub(crate) const fn hard_line() -> Self {
        Self::HardLine
    }

    pub(crate) fn soft_line() -> Self {
        Self::Group(vec![Self::Line { space: true }])
    }

    pub(crate) const fn empty_line() -> Self {
        Self::EmptyLine
    }

    pub(crate) const fn list(docs: Vec<Self>) -> Self {
        Self::List(docs)
    }

    pub(crate) const fn line_or_space() -> Self {
        Self::Line { space: true }
    }

    pub(crate) const fn line_or_nil() -> Self {
        Self::Line { space: false }
    }

    pub(crate) fn flat_or_break(flat: Self, broken: Self) -> Self {
        Self::Alt(Box::new(flat), Box::new(broken))
    }

    pub(crate) fn group(self) -> Self {
        match self {
            Self::List(docs) => Self::Group(docs),
            Self::Group(..) => self,
            doc => Self::Group(vec![doc]),
        }
    }

    pub(crate) fn append(self, other: Self) -> Self {
        match (self, other) {
            (Self::Nil, doc) | (doc, Self::Nil) => doc,
            (Self::List(mut docs), Self::List(mut other)) => {
                docs.append(&mut other);
                Self::List(docs)
            }
            (Self::List(mut docs), other) => {
                docs.push(other);
                Self::List(docs)
            }
            (this, Self::List(mut docs)) => {
                docs.insert(0, this);
                Self::List(docs)
            }
            (this, other) => Self::List(vec![this, other]),
        }
    }

    pub(crate) fn concat(self, docs: impl Iterator<Item = Self>) -> Self {
        let mut list = match self {
            Self::List(list) => list,
            doc => vec![doc],
        };
        list.extend(docs);
        Self::List(list)
    }

    pub(crate) fn nest(self, size: usize) -> Self {
        Self::Nest(size, Box::new(self))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Flat,
    Break,
}

#[derive(Clone, Copy)]
enum Item<'d, 'a> {
    Doc(&'d Doc<'a>),
    Fill(&'d [Doc<'a>]),
}

#[derive(Clone, Copy)]
struct Action<'d, 'a> {
    indent: usize,
    mode: Mode,
    item: Item<'d, 'a>,
}

impl<'d, 'a> Action<'d, 'a> {
    const fn doc(self, doc: &'d Doc<'a>) -> Self {
        Self {
            item: Item::Doc(doc),
            ..self
        }
    }

    const fn mode(self, mode: Mode) -> Self {
        Self { mode, ..self }
    }

    fn docs(self, docs: &'d [Doc<'a>]) -> impl Iterator<Item = Self> {
        docs.iter().rev().map(move |doc| self.doc(doc))
    }
}

pub(crate) fn print(doc: &Doc<'_>, layout: &LayoutOptions) -> String {
    let mut printer = Printer {
        layout,
        column: 0,
        pending_space: false,
        pending_indent: 0,
        out: String::with_capacity(1024),
    };
    printer.print(doc);
    printer.out
}

struct Printer<'p> {
    layout: &'p LayoutOptions,
    column: usize,
    pending_space: bool,
    pending_indent: usize,
    out: String,
}

impl Printer<'_> {
    fn print<'d, 'a>(&mut self, doc: &'d Doc<'a>) {
        let mut actions = vec![Action {
            indent: 0,
            mode: Mode::Break,
            item: Item::Doc(doc),
        }];
        while let Some(action) = actions.pop() {
            let doc = match action.item {
                Item::Doc(doc) => doc,
                Item::Fill(parts) => {
                    self.push_fill(action, parts, &mut actions);
                    continue;
                }
            };
            match doc {
                Doc::Nil | Doc::BreakParent => {}
                Doc::Alt(flat, broken) => actions.push(action.doc(match action.mode {
                    Mode::Flat => flat,
                    Mode::Break => broken,
                })),
                Doc::Nest(size, doc) => actions.push(Action {
                    indent: action.indent + size,
                    ..action.doc(doc)
                }),
                Doc::Text(text) => self.push_text(text),
                Doc::EmptyLine => {
                    self.pending_space = false;
                    self.pending_indent = 0;
                    self.out.push_str(self.line_break());
                    self.column = 0;
                }
                Doc::Line { space } if action.mode == Mode::Flat => {
                    if *space {
                        self.pending_space = true;
                        self.column += 1;
                    }
                }
                Doc::HardLine | Doc::Line { .. } => self.push_line(action.indent),
                Doc::Group(docs) => {
                    let flat = action.mode(Mode::Flat);
                    let mode = if action.mode == Mode::Flat
                        || self
                            .column_after(flat.docs(docs).collect(), &actions, false)
                            .is_some()
                    {
                        Mode::Flat
                    } else {
                        Mode::Break
                    };
                    actions.extend(action.mode(mode).docs(docs));
                }
                Doc::List(docs) => actions.extend(action.docs(docs)),
                Doc::Fill(parts) => actions.push(Action {
                    item: Item::Fill(parts),
                    ..action
                }),
            }
        }
    }

    fn push_fill<'d, 'a>(
        &self,
        action: Action<'d, 'a>,
        parts: &'d [Doc<'a>],
        actions: &mut Vec<Action<'d, 'a>>,
    ) {
        let Some((content, rest)) = parts.split_first() else {
            return;
        };
        let fits = |docs: &'d [Doc<'a>]| {
            self.column_after(action.mode(Mode::Flat).docs(docs).collect(), &[], true)
                .is_some()
        };
        let mode = |fits| if fits { Mode::Flat } else { Mode::Break };
        let content_fits = fits(std::slice::from_ref(content));
        if let Some((separator, rest)) = rest.split_first() {
            let separator_fits = if rest.is_empty() {
                content_fits
            } else {
                parts.get(..3).is_some_and(fits)
            };
            actions.push(Action {
                item: Item::Fill(rest),
                ..action
            });
            actions.push(action.mode(mode(separator_fits)).doc(separator));
        }
        actions.push(action.mode(mode(content_fits)).doc(content));
    }

    fn push_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let indent = std::mem::take(&mut self.pending_indent);
        let spaces = if self.layout.use_tabs {
            let tabs = indent / self.layout.indent_width;
            self.out.extend(std::iter::repeat_n('\t', tabs));
            indent % self.layout.indent_width
        } else {
            indent
        };
        let spaces = spaces + usize::from(std::mem::take(&mut self.pending_space));
        self.out.extend(std::iter::repeat_n(' ', spaces));
        self.out.push_str(text);
        self.column += text.width();
    }

    fn push_line(&mut self, indent: usize) {
        self.pending_space = false;
        self.out.push_str(self.line_break());
        self.column = indent;
        self.pending_indent = indent;
    }

    const fn line_break(&self) -> &'static str {
        match self.layout.line_break {
            LineBreak::Lf => "\n",
            LineBreak::Crlf => "\r\n",
        }
    }

    fn column_after<'d, 'a>(
        &self,
        mut actions: Vec<Action<'d, 'a>>,
        rest: &[Action<'d, 'a>],
        hard_line_fits: bool,
    ) -> Option<usize> {
        let mut column = self.column;
        let mut pending_space = false;
        let mut rest = rest.iter().rev();
        while column <= self.layout.print_width
            && let Some(action) = actions.pop().or_else(|| rest.next().copied())
        {
            let flat = action.mode == Mode::Flat;
            match action.item {
                Item::Fill(parts) => actions.extend(action.docs(parts)),
                Item::Doc(doc) => match doc {
                    Doc::Nil => {}
                    Doc::Text(text) if text.is_empty() => {}
                    Doc::BreakParent => {
                        if flat {
                            return None;
                        }
                    }
                    Doc::Alt(flat_doc, broken) => {
                        actions.push(action.doc(if flat { flat_doc } else { broken }));
                    }
                    Doc::Nest(_, doc) => actions.push(action.doc(doc)),
                    Doc::Text(text) => {
                        column += usize::from(std::mem::take(&mut pending_space)) + text.width();
                    }
                    Doc::Line { space } if flat => pending_space |= *space,
                    Doc::Line { .. } => return Some(column),
                    Doc::HardLine | Doc::EmptyLine => {
                        return (!flat || hard_line_fits).then_some(column);
                    }
                    Doc::Group(docs) | Doc::List(docs) | Doc::Fill(docs) => {
                        actions.extend(action.docs(docs));
                    }
                },
            }
        }
        (column <= self.layout.print_width).then_some(column)
    }
}
