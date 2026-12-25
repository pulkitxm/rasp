/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::borrow::Cow;
use std::ops::Range;

const INDENT: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum When {
    Always,
    Flat,
    Broken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gap {
    None,
    Space,
    Newline,
    Softline,
    Blankline,
    Inline,
    Preserve,
    PreserveTight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Space(usize),
    Break(usize),
    Group,
    Indent,
}

#[derive(Debug)]
struct Tag<'a> {
    kind: Kind,
    when: When,
    broken: bool,
    end: usize,
    text: Cow<'a, str>,
}

#[derive(Debug, Default)]
pub(super) struct Doc<'a> {
    tags: Vec<Tag<'a>>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Open(usize);

struct Writer {
    out: String,
    spaces: usize,
    breaks: usize,
    depth: usize,
}

impl When {
    fn applies(self, broken: bool) -> bool {
        match self {
            Self::Always => true,
            Self::Flat => !broken,
            Self::Broken => broken,
        }
    }
}

impl<'a> Doc<'a> {
    fn push(&mut self, kind: Kind, when: When, text: Cow<'a, str>) {
        let broken = matches!(kind, Kind::Break(_)) || text.contains('\n');
        self.tags.push(Tag {
            kind,
            when,
            broken,
            end: self.tags.len() + 1,
            text,
        });
    }

    pub(super) fn space(&mut self, when: When) {
        self.push(Kind::Space(1), when, Cow::Borrowed(""));
    }

    pub(super) fn line(&mut self, count: usize, when: When) {
        self.push(Kind::Break(count), when, Cow::Borrowed(""));
    }

    pub(super) fn gap(&mut self, gap: Gap) {
        match gap {
            Gap::Space => self.space(When::Always),
            Gap::Newline => self.line(1, When::Always),
            Gap::Softline => {
                self.space(When::Flat);
                self.line(1, When::Broken);
            }
            Gap::Blankline => self.line(2, When::Always),
            Gap::None | Gap::Inline | Gap::Preserve | Gap::PreserveTight => {}
        }
    }

    pub(super) fn text(&mut self, text: impl Into<Cow<'a, str>>) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        if text.bytes().all(|byte| byte == b' ') {
            self.push(Kind::Space(text.len()), When::Always, Cow::Borrowed(""));
        } else {
            self.push(Kind::Text, When::Always, text);
        }
    }

    pub(super) fn open_group(&mut self) -> Open {
        self.push(Kind::Group, When::Always, Cow::Borrowed(""));
        Open(self.tags.len())
    }

    pub(super) fn open_indent(&mut self) -> Open {
        self.push(Kind::Indent, When::Always, Cow::Borrowed(""));
        Open(self.tags.len())
    }

    pub(super) fn close(&mut self, open: Open) {
        let end = self.tags.len();
        if let Some(tag) = self.tags.get_mut(open.0.saturating_sub(1)) {
            tag.end = end;
        }
    }

    fn break_groups(&mut self, range: Range<usize>, previous: &mut Option<Kind>) -> bool {
        let mut any = false;
        let mut index = range.start;
        while index < range.end {
            let Some(tag) = self.tags.get(index) else {
                break;
            };
            let (kind, flat, end) = (tag.kind, tag.when.applies(false), tag.end);
            let mut broken = tag.broken;
            if matches!(kind, Kind::Group | Kind::Indent) {
                broken = self.break_groups(index + 1..end, previous);
                if let Some(tag) = self.tags.get_mut(index) {
                    tag.broken = broken;
                }
            } else if previous.is_some_and(|previous| absorbs(previous, kind)) {
                index = end;
                continue;
            } else if flat {
                *previous = Some(kind);
            } else if previous.is_some_and(|previous| absorbs(kind, previous)) {
                *previous = None;
            }
            any = any || (flat && broken);
            index = end;
        }
        any
    }

    fn print(&self, range: Range<usize>, broken: bool, writer: &mut Writer) {
        let mut index = range.start;
        while let Some(tag) = self.tags.get(index).filter(|_| index < range.end) {
            let children = index + 1..tag.end;
            index = tag.end;
            if !tag.when.applies(broken) {
                continue;
            }
            match tag.kind {
                Kind::Text => writer.write(&tag.text),
                Kind::Space(count) => writer.spaces = writer.spaces.max(count),
                Kind::Break(count) => writer.breaks = writer.breaks.max(count),
                Kind::Group => self.print(children, tag.broken, writer),
                Kind::Indent => {
                    writer.depth += 1;
                    self.print(children, broken, writer);
                    writer.depth -= 1;
                }
            }
        }
    }

    pub(super) fn render(mut self, capacity: usize) -> String {
        self.break_groups(0..self.tags.len(), &mut None);
        let mut writer = Writer {
            out: String::with_capacity(capacity),
            spaces: 0,
            breaks: 0,
            depth: 0,
        };
        self.print(0..self.tags.len(), true, &mut writer);
        if !writer.out.ends_with('\n') {
            writer.out.push('\n');
        }
        writer.out
    }
}

fn absorbs(kept: Kind, other: Kind) -> bool {
    match (kept, other) {
        (Kind::Break(_), Kind::Space(_)) => true,
        (Kind::Space(kept), Kind::Space(other)) | (Kind::Break(kept), Kind::Break(other)) => {
            kept >= other
        }
        _ => false,
    }
}

impl Writer {
    fn write(&mut self, text: &str) {
        if self.breaks > 0 {
            self.out.extend(std::iter::repeat_n('\n', self.breaks));
            self.spaces = self.depth * INDENT;
        }
        self.out.extend(std::iter::repeat_n(' ', self.spaces));
        self.out.push_str(text);
        self.breaks = 0;
        self.spaces = 0;
    }
}
