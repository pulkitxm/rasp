use super::Parser;
use super::tag::Tag;
use crate::token::Keyword;

const REMEMBERED_SCAN: usize = 64;

impl Parser<'_, '_> {
    pub(super) fn after_parens(&self, open: usize) -> Option<usize> {
        match self.tok(open).close {
            0 => None,
            close => Some(close as usize + 1),
        }
    }

    pub(super) fn skip_annotations(&self, from: usize) -> Option<usize> {
        let mut at = from;
        while self.tag_at(at) == Tag::At {
            if self.tag_at(at + 1) != Tag::Identifier {
                return None;
            }
            at += 2;
            while self.tag_at(at) == Tag::Dot && self.tag_at(at + 1) == Tag::Identifier {
                at += 2;
            }
            if self.tag_at(at) == Tag::LeftParen {
                at = self.after_parens(at)?;
            }
        }
        Some(at)
    }

    pub(super) fn skip_type_arguments(&self, open: usize) -> Option<usize> {
        if self.unclosed.borrow().binary_search(&open).is_ok() {
            return None;
        }
        match self.match_angles(open) {
            Ok(after) => Some(after),
            Err(stopped) => {
                if stopped > open + REMEMBERED_SCAN {
                    self.remember_unclosed(open..stopped);
                }
                None
            }
        }
    }

    fn remember_unclosed(&self, range: std::ops::Range<usize>) {
        let mut unclosed = self.unclosed.borrow_mut();
        unclosed.clear();
        let mut at = range.start;
        while at < range.end {
            let tag = self.tag_at(at);
            if tag == Tag::At {
                at = self.skip_annotations(at).unwrap_or(at + 1);
                continue;
            }
            if tag == Tag::LESS {
                unclosed.push(at);
            }
            let kept = unclosed.len().saturating_sub(tag.closing_angles());
            unclosed.truncate(kept);
            at += 1;
        }
    }

    fn match_angles(&self, open: usize) -> Result<usize, usize> {
        let mut at = open + 1;
        let mut depth = 1;
        loop {
            at = self.skip_annotations(at).ok_or(at)?;
            match self.tag_at(at) {
                Tag::Question => {
                    at += 1;
                    if matches!(self.tag_at(at), Tag::Key(Keyword::Extends | Keyword::Super)) {
                        at += 1;
                        continue;
                    }
                }
                Tag::Identifier => at += 1,
                tag if tag.is_primitive_or_void() => at += 1,
                _ => return Err(at),
            }
            loop {
                at = self.skip_dimensions(at).ok_or(at)?;
                match self.tag_at(at) {
                    Tag::LESS => {
                        depth += 1;
                        at += 1;
                        break;
                    }
                    Tag::Dot | Tag::Comma => {
                        at += 1;
                        break;
                    }
                    tag => {
                        let closing = tag.closing_angles();
                        if closing == 0 || closing > depth {
                            return Err(at);
                        }
                        depth -= closing;
                        at += 1;
                        if depth == 0 {
                            return Ok(at);
                        }
                    }
                }
            }
        }
    }

    pub(super) fn skip_dimensions(&self, from: usize) -> Option<usize> {
        let mut at = from;
        loop {
            let bracket = self.skip_annotations(at)?;
            if self.tag_at(bracket) != Tag::LeftBracket
                || self.tag_at(bracket + 1) != Tag::RightBracket
            {
                return Some(at);
            }
            at = bracket + 2;
        }
    }

    pub(super) fn skip_type_rest(&self, from: usize) -> Option<usize> {
        let mut at = from;
        loop {
            match self.tag_at(at) {
                Tag::LESS => at = self.skip_type_arguments(at)?,
                Tag::Dot => {
                    let name = self.skip_annotations(at + 1)?;
                    if self.tag_at(name) != Tag::Identifier {
                        return None;
                    }
                    at = name + 1;
                }
                _ => return self.skip_dimensions(at),
            }
        }
    }

    pub(super) fn skip_type(&self, from: usize) -> Option<usize> {
        let at = self.skip_annotations(from)?;
        match self.tag_at(at) {
            Tag::Identifier => self.skip_type_rest(at + 1),
            Tag::Key(Keyword::Void) => Some(at + 1),
            tag if tag.is_primitive() => self.skip_dimensions(at + 1),
            _ => None,
        }
    }

    pub(super) fn starts_lone_generic_array(&self, from: usize) -> bool {
        let Some(name) = self.skip_type(from) else {
            return false;
        };
        let Some(end) = self.skip_dimensions(name + 1) else {
            return false;
        };
        name > from
            && self.tag_at(name - 1).closing_angles() > 0
            && self.tag_at(name) == Tag::Identifier
            && end > name + 1
            && self.tag_at(end) == Tag::RightParen
    }

    pub(super) fn starts_variable(&self, from: usize) -> bool {
        self.skip_type(from)
            .is_some_and(|after| self.tag_at(after).is_name())
    }

    pub(super) fn starts_member_reference(&self, after_name: usize) -> bool {
        self.skip_type_rest(after_name)
            .is_some_and(|after| self.tag_at(after) == Tag::DoubleColon)
    }

    pub(super) fn skip_pattern(&self, from: usize) -> Option<usize> {
        let mut at = self.skip_annotations(from)?;
        while self.tag_at(at) == Tag::Key(Keyword::Final) {
            at = self.skip_annotations(at + 1)?;
        }
        let after = self.skip_type(at)?;
        match self.tag_at(after) {
            Tag::Identifier | Tag::Underscore => Some(after + 1),
            Tag::LeftParen => self.skip_nested_patterns(after),
            _ => None,
        }
    }

    fn skip_nested_patterns(&self, open: usize) -> Option<usize> {
        let end = self.after_parens(open)?;
        let mut at = open + 1;
        if at + 1 == end {
            return Some(end);
        }
        let mut pending = 0_u32;
        loop {
            if self.tag_at(at) == Tag::Underscore {
                at += 1;
            } else {
                at = self.skip_annotations(at)?;
                while self.tag_at(at) == Tag::Key(Keyword::Final) {
                    at = self.skip_annotations(at + 1)?;
                }
                at = self.skip_type(at)?;
                match self.tag_at(at) {
                    Tag::Identifier | Tag::Underscore => at += 1,
                    Tag::LeftParen if self.tag_at(at + 1) == Tag::RightParen => at += 2,
                    Tag::LeftParen => {
                        pending += 1;
                        at += 1;
                        continue;
                    }
                    _ => return None,
                }
            }
            while self.tag_at(at) == Tag::RightParen && pending > 0 {
                pending -= 1;
                at += 1;
            }
            match self.tag_at(at) {
                Tag::Comma => at += 1,
                Tag::RightParen => return Some(end),
                _ => return None,
            }
        }
    }
}
