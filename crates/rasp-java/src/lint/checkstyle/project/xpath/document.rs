use super::super::super::tree::{Kind, Ref};
use super::super::source::Source;
use crate::token::{Comment, TokenKind};

pub(super) const DOCUMENT: u32 = 0;

pub(crate) struct Document {
    items: Vec<Item>,
    starts: Vec<(u32, u32)>,
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
pub(crate) struct Item {
    pub kind: Option<Kind>,
    pub start: u32,
    pub end: u32,
    pub parent: Option<u32>,
    pub next: Option<u32>,
    pub previous: Option<u32>,
    pub last: u32,
    pub is_placed: bool,
    tail: Option<u32>,
}

impl Document {
    pub(crate) fn new(source: &Source<'_, '_>, has_comments: bool) -> Option<Self> {
        let file = source.file;
        let mut document = Self {
            items: Vec::new(),
            starts: Vec::new(),
        };
        _ = document.push(None, None, (0, 0));
        let comments = &file.lexed.comments;
        let comments = if has_comments {
            comments.as_slice()
        } else {
            &[]
        };
        let mut open: Vec<(Option<Ref>, u32)> = vec![(None, DOCUMENT)];
        let mut is_written = vec![false; comments.len()];
        let mut parent = DOCUMENT;
        for at in source.tree.walk() {
            let above = source.parent(at);
            while open.pop_if(|(node, _)| *node != above).is_some() {}
            parent = open.last()?.1;
            let (start, end) = (source.start(at), source.end(at));
            if start < end || source.kind(at) == Kind::StaticInit {
                let token = file.previous(start).map_or(0, |token| token.end);
                let first = comments.partition_point(|comment| comment.start < token);
                let last = comments.partition_point(|comment| comment.start < start);
                for comment in comments.get(first..last)? {
                    document.comment(source, parent, *comment);
                }
                is_written.get_mut(first..last)?.fill(true);
            }
            let item = document.push(Some(source.kind(at)), Some(parent), (start, end));
            open.push((Some(at), item));
        }
        let mut tokens = file.lexed.tokens.iter().rev();
        let token = tokens.find(|token| token.kind != TokenKind::Eof);
        let token = token.map_or(0, |token| token.end);
        let first = comments.partition_point(|comment| comment.start < token);
        for comment in comments.get(first..)? {
            document.comment(source, parent, *comment);
        }
        if is_written.iter().take(first).any(|is_written| !is_written) {
            return None;
        }
        document.close();
        Some(document)
    }

    fn push(&mut self, kind: Option<Kind>, parent: Option<u32>, (start, end): (u32, u32)) -> u32 {
        let at = u32::try_from(self.items.len()).unwrap_or(u32::MAX);
        let previous = parent.and_then(|parent| self.items[parent as usize].tail.replace(at));
        if let Some(previous) = previous {
            self.items[previous as usize].next = Some(at);
        }
        self.items.push(Item {
            kind,
            start,
            end,
            parent,
            next: None,
            previous,
            last: at + 1,
            is_placed: true,
            tail: None,
        });
        at
    }

    #[expect(
        clippy::rest_pat_in_fully_bound_structs,
        reason = "new fields should not break the pattern"
    )]
    fn comment(&mut self, source: &Source<'_, '_>, parent: u32, comment: Comment) {
        let Comment { start, end, .. } = comment;
        let text = source.file.text(start, end);
        if text.starts_with("//") {
            let rest = source.file.source.get(end as usize..).unwrap_or_default();
            let next = match rest.as_bytes() {
                [b'\r', b'\n', ..] => end + 2,
                [b'\n' | b'\r', ..] => end + 1,
                _ => end,
            };
            let line = self.push(Some(Kind::SingleLineComment), Some(parent), (start, end));
            let content = (start + 2, next);
            _ = self.push(Some(Kind::CommentContent), Some(line), content);
            return;
        }
        let block = self.push(Some(Kind::BlockCommentBegin), Some(parent), (start, end));
        let content = (start + 2, end - 2);
        _ = self.push(Some(Kind::CommentContent), Some(block), content);
        let is_line = !text.contains(['\n', '\r']);
        let close = end - 2 - u32::from(is_line);
        let close = self.push(Some(Kind::BlockCommentEnd), Some(block), (close, end));
        self.items[close as usize].is_placed = !is_line || text.is_ascii();
    }

    fn close(&mut self) {
        for at in (1..self.items.len()).rev() {
            let last = self.items[at].last;
            if let Some(parent) = self.items[at].parent {
                let parent = &mut self.items[parent as usize].last;
                *parent = last.max(*parent);
            }
        }
        let starts = self.ids().skip(1).map(|at| (self.item(at).start, at));
        self.starts = starts.collect();
        self.starts.sort_unstable();
    }

    pub(crate) const fn len(&self) -> usize {
        self.items.len()
    }

    pub(crate) fn ids(&self) -> impl DoubleEndedIterator<Item = u32> + use<> {
        0..u32::try_from(self.items.len()).unwrap_or(u32::MAX)
    }

    pub(crate) fn item(&self, at: u32) -> &Item {
        &self.items[at as usize]
    }

    pub(crate) fn starting(&self, start: u32) -> impl Iterator<Item = &Item> {
        let first = self.starts.partition_point(|(other, _)| *other < start);
        let same = self.starts.iter().skip(first);
        let same = same.take_while(move |(other, _)| *other == start);
        same.map(|(_, at)| self.item(*at))
    }

    pub(crate) fn children(&self, at: u32) -> impl Iterator<Item = u32> {
        let first = (self.item(at).last > at + 1).then_some(at + 1);
        std::iter::successors(first, |child| self.item(*child).next)
    }
}
