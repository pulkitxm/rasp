use crate::{FormatElement, format_element::LineMode};

use super::call_stack::PrintElementArgs;

/// Stores the queued line suffixes.
#[derive(Debug, Default)]
pub(super) struct LineSuffixes<'a> {
    suffixes: Vec<LineSuffixEntry<'a>>,
    /// Does the last pending suffix hold a line comment, which would swallow the next one on its line?
    holds_line_comment: bool,
}

impl<'a> LineSuffixes<'a> {
    /// Extends the line suffixes with `elements`, storing their call stack arguments with them.
    pub(super) fn extend<I>(&mut self, args: PrintElementArgs, elements: I)
    where
        I: IntoIterator<Item = &'a FormatElement<'a>>,
    {
        const HARD_BREAK: &FormatElement = &FormatElement::Line(LineMode::Hard);

        let start = self.suffixes.len();
        self.suffixes.extend(elements.into_iter().map(LineSuffixEntry::Suffix));
        if self.holds_line_comment && !starts_with_line_break(&self.suffixes[start..]) {
            self.suffixes.insert(start, LineSuffixEntry::Suffix(HARD_BREAK));
        }
        self.holds_line_comment = self.suffixes[start..].iter().any(|entry| match entry {
            LineSuffixEntry::Suffix(FormatElement::Text { text, .. }) => text.starts_with("//"),
            LineSuffixEntry::Suffix(FormatElement::LineCommentEnd) => true,
            _ => false,
        });
        self.suffixes.push(LineSuffixEntry::Args(args));
    }

    /// Takes all the pending line suffixes.
    pub(super) fn take_pending<'l>(
        &'l mut self,
    ) -> impl DoubleEndedIterator<Item = LineSuffixEntry<'a>> + 'l + ExactSizeIterator {
        self.holds_line_comment = false;
        self.suffixes.drain(..)
    }

    /// Returns `true` if there are any line suffixes and `false` otherwise.
    pub(super) fn has_pending(&self) -> bool {
        !self.suffixes.is_empty()
    }
}

fn starts_with_line_break(suffix: &[LineSuffixEntry<'_>]) -> bool {
    suffix
        .iter()
        .find_map(|entry| match entry {
            LineSuffixEntry::Suffix(FormatElement::Tag(_)) => None,
            LineSuffixEntry::Suffix(FormatElement::Line(mode)) => Some(mode.will_break()),
            _ => Some(false),
        })
        .unwrap_or(false)
}

#[derive(Debug, Copy, Clone)]
pub(super) enum LineSuffixEntry<'a> {
    /// A line suffix to print
    Suffix(&'a FormatElement<'a>),

    /// Potentially changed call arguments that should be used to format any following items.
    Args(PrintElementArgs),
}
