use std::borrow::Cow;

use oxc_formatter_core::string_width;

use crate::Embedded;

#[derive(Debug)]
pub(crate) enum Doc<'a> {
    Text(Cow<'a, str>),
    Line,
    Softline,
    Hardline,
    Literalline,
    List(Vec<Self>),
    Group { contents: Box<Self>, breaks: bool },
    Indent(Box<Self>),
    Dedent(Box<Self>),
    Fill(Vec<Cow<'a, str>>),
    IfBreak(Box<Self>, Box<Self>),
    Embedded(Embedded),
}

pub(crate) const EMPTY: Doc<'static> = Doc::Text(Cow::Borrowed(""));

impl<'a> From<&'a str> for Doc<'a> {
    fn from(text: &'a str) -> Self {
        Self::Text(Cow::Borrowed(text))
    }
}

impl From<String> for Doc<'_> {
    fn from(text: String) -> Self {
        Self::Text(Cow::Owned(text))
    }
}

impl From<Vec<Self>> for Doc<'_> {
    fn from(parts: Vec<Self>) -> Self {
        Self::List(parts)
    }
}

pub(crate) fn group<'a>(contents: impl Into<Doc<'a>>) -> Doc<'a> {
    let contents = contents.into();
    let breaks = contents.breaks();
    Doc::Group {
        contents: Box::new(contents),
        breaks,
    }
}

pub(crate) fn indent<'a>(contents: impl Into<Doc<'a>>) -> Doc<'a> {
    Doc::Indent(Box::new(contents.into()))
}

pub(crate) fn dedent(contents: Doc<'_>) -> Doc<'_> {
    Doc::Dedent(Box::new(contents))
}

pub(crate) fn if_break<'a>(broken: Doc<'a>, flat: Doc<'a>) -> Doc<'a> {
    Doc::IfBreak(Box::new(broken), Box::new(flat))
}

pub(crate) fn lines<'a>(text: &str, line: impl Fn() -> Doc<'a>) -> Doc<'a> {
    let mut parts = Vec::new();
    for (index, part) in text.split('\n').enumerate() {
        if index > 0 {
            parts.push(line());
        }
        parts.push(part.to_owned().into());
    }
    Doc::List(parts)
}

impl Doc<'_> {
    fn breaks(&self) -> bool {
        match self {
            Self::Hardline | Self::Literalline => true,
            Self::List(parts) => parts.iter().any(Self::breaks),
            Self::Group { breaks, .. } => *breaks,
            Self::Indent(contents) | Self::Dedent(contents) => contents.breaks(),
            Self::IfBreak(broken, flat) => broken.breaks() || flat.breaks(),
            Self::Embedded(embedded) => embedded.flat.is_none(),
            Self::Text(_) | Self::Line | Self::Softline | Self::Fill(_) => false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Layout {
    pub(crate) print_width: usize,
    pub(crate) indent_width: usize,
    pub(crate) use_tabs: bool,
}

#[derive(Clone, Copy, Debug)]
enum Piece<'d> {
    Doc(&'d Doc<'d>),
    List(&'d [Doc<'d>]),
    Fill(&'d [Cow<'d, str>]),
    Word(&'d str),
    Space,
}

#[derive(Clone, Copy, Debug)]
struct Command<'d> {
    level: usize,
    flat: bool,
    piece: Piece<'d>,
}

fn fits(next: Piece<'_>, rest: &[Command<'_>], left: Option<usize>, must_be_flat: bool) -> bool {
    let Some(mut left) = left else {
        return false;
    };
    let mut take = |text: &str, space: bool| {
        let used = string_width(text) + usize::from(space);
        let fits = used <= left;
        left = left.saturating_sub(used);
        fits
    };
    let mut rest = rest.iter().rev();
    let mut commands = vec![(true, next)];
    let mut has_space = false;
    loop {
        let Some((flat, piece)) = commands.pop() else {
            let Some(command) = rest.next() else {
                return true;
            };
            commands.push((command.flat, command.piece));
            continue;
        };
        let doc = match piece {
            Piece::List([first, others @ ..]) => {
                commands.push((flat, Piece::List(others)));
                first
            }
            Piece::List([]) | Piece::Fill([]) => continue,
            Piece::Fill([first, others @ ..]) => {
                if !others.is_empty() {
                    commands.push((flat, Piece::Fill(others)));
                    commands.push((flat, Piece::Space));
                }
                commands.push((flat, Piece::Word(first)));
                continue;
            }
            Piece::Word(text) => {
                if !text.is_empty() && !take(text, std::mem::take(&mut has_space)) {
                    return false;
                }
                continue;
            }
            Piece::Space => {
                if !flat {
                    return true;
                }
                has_space = true;
                continue;
            }
            Piece::Doc(doc) => doc,
        };
        match doc {
            Doc::Text(text) => commands.push((flat, Piece::Word(text))),
            Doc::Line => commands.push((flat, Piece::Space)),
            Doc::Softline if flat => {}
            Doc::Softline | Doc::Hardline | Doc::Literalline => return true,
            Doc::List(parts) => commands.push((flat, Piece::List(parts))),
            Doc::Fill(words) => commands.push((flat, Piece::Fill(words))),
            Doc::Group { contents, breaks } => {
                if must_be_flat && *breaks {
                    return false;
                }
                commands.push((flat && !breaks, Piece::Doc(contents)));
            }
            Doc::Indent(contents) | Doc::Dedent(contents) => {
                commands.push((flat, Piece::Doc(contents)));
            }
            Doc::IfBreak(broken, when_flat) => {
                commands.push((flat, Piece::Doc(if flat { when_flat } else { broken })));
            }
            Doc::Embedded(embedded) => {
                let text = match &embedded.flat {
                    Some(text) if flat => text,
                    _ => &embedded.broken,
                };
                let first = text.split('\n').next().unwrap_or_default();
                if !first.is_empty() && !take(first, std::mem::take(&mut has_space)) {
                    return false;
                }
                if first.len() < text.len() {
                    return true;
                }
            }
        }
    }
}

struct Output {
    text: String,
    column: usize,
    layout: Layout,
}

impl Output {
    fn write(&mut self, text: &str) {
        self.text.push_str(text);
        self.column += string_width(text);
    }

    const fn left(&self) -> Option<usize> {
        self.layout.print_width.checked_sub(self.column)
    }

    fn newline(&mut self, level: usize) {
        let kept = self.text.trim_end_matches([' ', '\t']).len();
        self.text.truncate(kept);
        self.text.push('\n');
        let width = level * self.layout.indent_width;
        if self.layout.use_tabs {
            self.text.extend(std::iter::repeat_n('\t', level));
        } else {
            self.text.extend(std::iter::repeat_n(' ', width));
        }
        self.column = width;
    }
}

pub(crate) fn print(doc: &Doc<'_>, layout: Layout) -> String {
    let mut out = Output {
        text: String::new(),
        column: 0,
        layout,
    };
    let mut remeasure = false;
    let mut commands = vec![Command {
        level: 0,
        flat: false,
        piece: Piece::Doc(doc),
    }];
    while let Some(command) = commands.pop() {
        let Command { level, flat, piece } = command;
        let with = |piece| Command { piece, ..command };
        let doc = match piece {
            Piece::List([]) | Piece::Fill([]) => continue,
            Piece::List([first, others @ ..]) => {
                commands.push(with(Piece::List(others)));
                first
            }
            Piece::Fill([first, others @ ..]) => {
                let Some(second) = others.first() else {
                    commands.push(with(Piece::Word(first)));
                    continue;
                };
                let left = out.left();
                let has_room = fits(Piece::Word(first), &[], left, true)
                    && (second.is_empty()
                        || left.is_some_and(|left| {
                            string_width(first) + 1 + string_width(second) <= left
                        }));
                commands.push(with(Piece::Fill(others)));
                commands.push(Command {
                    level,
                    flat: has_room,
                    piece: Piece::Space,
                });
                commands.push(with(Piece::Word(first)));
                continue;
            }
            Piece::Word(text) => {
                out.write(text);
                continue;
            }
            Piece::Space => {
                if flat {
                    out.write(" ");
                } else {
                    out.newline(level);
                }
                continue;
            }
            Piece::Doc(doc) => doc,
        };
        match doc {
            Doc::Text(text) => out.write(text),
            Doc::Line => commands.push(with(Piece::Space)),
            Doc::Softline if flat => {}
            Doc::Softline => out.newline(level),
            Doc::Hardline => {
                remeasure |= flat;
                out.newline(level);
            }
            Doc::Literalline => {
                remeasure |= flat;
                out.text.push('\n');
                out.column = 0;
            }
            Doc::List(parts) => commands.push(with(Piece::List(parts))),
            Doc::Fill(words) => commands.push(with(Piece::Fill(words))),
            Doc::Group { contents, breaks } => {
                let piece = Piece::Doc(contents);
                let is_flat = if flat && !remeasure {
                    !breaks
                } else {
                    remeasure = false;
                    !breaks && fits(piece, &commands, out.left(), false)
                };
                commands.push(Command {
                    level,
                    flat: is_flat,
                    piece,
                });
            }
            Doc::Indent(contents) => commands.push(Command {
                level: level + 1,
                flat,
                piece: Piece::Doc(contents),
            }),
            Doc::Dedent(contents) => commands.push(Command {
                level: level.saturating_sub(1),
                flat,
                piece: Piece::Doc(contents),
            }),
            Doc::IfBreak(broken, when_flat) => {
                commands.push(with(Piece::Doc(if flat { when_flat } else { broken })));
            }
            Doc::Embedded(embedded) => {
                let text = match &embedded.flat {
                    Some(text) if flat => text,
                    _ => &embedded.broken,
                };
                if let Some((before, last)) = text.rsplit_once('\n') {
                    out.text.push_str(before);
                    out.text.push('\n');
                    out.column = 0;
                    out.write(last);
                } else {
                    out.write(text);
                }
            }
        }
    }
    out.text
}
