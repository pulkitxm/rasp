//! On-demand comment processing architecture for the formatter.
//!
//! This module implements a fundamentally different approach to comment handling compared to
//! traditional formatters like Prettier. Instead of pre-processing and attaching comments to
//! AST nodes, we process comments on-demand during formatting using a cursor-based system.
//!
//! ## Core Architecture: On-Demand vs Pre-processes
//!
//! ### Why Not Pre-processes (like Prettier)?
//! Prettier's approach pre-processes all comments and attaches them to AST nodes before formatting:
//!
//! **Performance Issues:**
//! - **HashMap overhead**: Inserting comments into hash maps significantly hurts performance
//! - **AST visitor cost**: Requires an additional full AST traversal to process comments
//! - **Memory allocation**: Every node potentially stores comment arrays
//!
//! **Association Complexity:**
//! - **Hard to associate comments with nodes**: Determining which node "owns" a comment requires intricate heuristics
//! - **Edge case handling**: Many special cases require complex pre-processing logic
//!
//! ### Our On-Demand Approach
//! We process comments lazily during formatting, associating them by source position:
//!
//! **Performance Benefits:**
//! - **No hash map overhead**: We directly use the parser's comment array, no additional data structures
//! - **Single AST pass**: No additional traversal needed for comment processing
//! - **Zero memory allocation**: No comment storage on AST nodes, just reference the parser's data
//! - **Lazy evaluation**: Only process comments that actually need formatting
//!
//! **Simpler Association:**
//! - **Source-position logic**: Comments found by source position, not ownership rules
//! - **Flexible categorization**: Comment roles determined dynamically during formatting
//!
//! ### Trade-offs of On-Demand
//! **Complexity Cost:**
//! - **More utility methods needed**: Requires many comment-checking utilities (as seen in this module)
//! - **Distributed logic**: Comment handling spread across formatter instead of centralized
//! - **Extra checking work**: Each node must query and check for relevant comments
//!
//! ## How We Print Comments
//!
//! ### Leading Comments
//! **When**: Before formatting an AST node
//! **How**: Query `comments_before(node.span.start)` to find all unprinted comments that end at or before the node
//! **Logic**: Print each comment with appropriate spacing, then mark as printed
//! ```javascript
//! // Leading comment 1
//! /* Leading comment 2 */
//! function example() {}
//! ```
//!
//! ### Trailing Comments
//! **When**: After formatting an AST node
//! **How**: Use complex logic in `get_trailing_comments()` to determine which comments belong to this node vs following nodes
//! **Logic**: Consider comment position, type, and context to avoid "stealing" comments from following nodes
//! ```javascript
//! const a = 1, // Trailing comment for 'a'
//!       b = 2; // This could be trailing for 'a' or 'b' - complex ownership logic needed
//! ```
//!
//! ### Dangling Comments
//! **When**: Inside container nodes (objects, arrays, blocks) that are empty or have no children to attach comments to
//! **How**: Query `comments_between()` to find comments within the container span when the container is empty
//! **Logic**: Format with appropriate indentation within the empty container
//! ```javascript
//! {
//!   // Dangling comment in empty object
//! }
//!
//! [
//!   // Dangling comment in empty array
//! ]
//! ```
//!
//! ## Avoiding Comment Re-printing
//!
//! ### The `printed_count` Cursor System
//! The key to avoiding duplicate comments is our cursor-based tracking:
//!
//! 1. **All comments are sorted by position** in the original array
//! 2. **`printed_count` acts as a cursor** dividing processed from unprocessed comments
//! 3. **Query methods only search unprinted comments** (`comments[printed_count..]`)
//! 4. **After printing, we advance the cursor** to mark comments as processed
//!
//! ```md
//! Comments: [A, B, C, D, E, F]
//!           └─processed─┘ └─unprocessed─┘
//!           printed_count = 3
//! ```
//!
//! ### Why This Works
//! - **Sequential processing**: Comments are always processed in source order
//! - **No double-processing**: Once printed, comments are never considered again
//! - **Efficient queries**: We only search the remaining unprocessed comments
//! - **Simple state management**: Single counter tracks entire system state
//!
//! ### When the Cursor Is the Wrong Oracle
//! The cursor answers "what is left to print", so its answer changes as printing proceeds.
//! A layout decision evaluated more than once for the same node
//! (grouped call arguments re-format the grouped function with its body reused from cache,
//! a `write` asked after the node's leading comments are printed, a re-entered `fmt`)
//! must instead ask the position-based queries (`all_comments_in_range` and friends),
//! which read ALL comments and depend only on the source.
//!
//! ## Lexical Byte Scans
//! Some queries scan the source bytes between comments for a token (`)`, `;`, a keyword's first byte),
//! skipping comment interiors by span (see [`gap_segments`]). They are lexical, not syntactic:
//! the scanned range must hold only trivia and tokens that cannot contain the byte
//! (punctuation, or a keyword scanned for its first byte, e.g. `e` for `else`),
//! such as an expression end up to the statement end.
//! A range covering code would false-match the byte inside a string literal or nested syntax.
//!
//! ## References
//! - [Prettier handles special comments](https://github.com/prettier/prettier/blob/7584432401a47a26943dd7a9ca9a8e032ead7285/src/language-js/comments/handle-comments.js)
//! - [Prettier pre-processes comments](https://github.com/prettier/prettier/blob/7584432401a47a26943dd7a9ca9a8e032ead7285/src/main/comments/attach.js)
use std::collections::BTreeSet;

use oxc_ast::Comment;
use oxc_formatter_core::{SourceText, spec::is_suppression_marker};
use oxc_span::{GetSpan, SourceType, Span};

use crate::source_text::{SourceTextExt as _, is_blank};

use super::trivia::{
    is_alignable_block_comment, is_jsdoc_comment, should_nestle_adjacent_comments,
};

/// Saved comment cursor state for [`Comments::snapshot`] / [`Comments::restore`].
#[derive(Clone, Copy)]
pub struct CommentSnapshot {
    printed_count: usize,
    last_handled_type_cast_comment: usize,
    type_cast_node_span: Span,
    suppressed_start: Option<u32>,
    view_limit: Option<usize>,
    skipped: Option<Span>,
    printed_ahead: Option<(usize, usize)>,
    has_printed_leading: bool,
    has_line_to_end: bool,
}

#[derive(Debug, Clone)]
pub struct Comments<'a> {
    source_text: SourceText<'a>,
    reads_type_casts: bool,
    inner: &'a [Comment],
    /// **Critical state field**: Tracks how many comments have been processed.
    ///
    /// This acts as a cursor dividing the comments array into two sections:
    /// - `comments[0..printed_count]`: Already formatted (must not be processed again)
    /// - `comments[printed_count..]`: Available for processing
    ///
    /// This field MUST be incremented each time a comment is formatted to maintain
    /// system integrity. All comment query methods rely on this for correctness.
    printed_count: usize,
    /// The index of the type cast comment that has been printed already.
    /// Used to prevent duplicate processing of special TypeScript type cast comments.
    last_handled_type_cast_comment: usize,
    type_cast_node_span: Span,
    /// The first comment that printed in front of code that stands before it in the source.
    moved_to_front: Option<Span>,
    /// See [`Self::mark_call_parenthesis`].
    call_parenthesis: Option<u32>,
    /// See [`Self::mark_suppressed`].
    suppressed_start: Option<u32>,
    /// The end of a flattened binary expression, see [`Self::mark_flattened`]
    flattened_end: Option<u32>,
    semicolon_in_place: Option<u32>,
    /// See [`Self::mark_empty_line_behind`].
    empty_line_behind: u32,
    /// Optional limit for the unprinted_comments view.
    ///
    /// When set, [`Self::unprinted_comments()`] will only return comments up to this index,
    /// effectively hiding comments beyond this point from the formatter.
    view_limit: Option<usize>,
    /// The first comment that the cursor passed without printing it: another one printed in its place.
    skipped: Option<Span>,
    /// Did the comment printed last lead a node? Then a line break ends it already.
    has_printed_leading: bool,
    /// Whether a line comment behind the current code still waits for the end of its line.
    has_line_to_end: bool,
    has_type_casts: bool,
    argument_openers: BTreeSet<u32>,
    /// The starts of the comments behind a type cast comment they are nestled to
    starts_behind_nestled_type: Vec<u32>,
    /// Whether any comment is a suppression comment, see [`Self::is_suppression_comment`].
    has_suppressions: bool,
    /// Whether the nodes being printed are specifiers, see [`Self::comments_around_separator`].
    in_specifiers: bool,
    /// Indices of comments that have printed in front of earlier ones, see [`Self::note_printed_ahead`].
    printed_ahead: Option<(usize, usize)>,
    /// Where the unprinted view ends, for [`Self::view_limit`] and [`Self::printed_ahead`].
    view_end: usize,
    /// See [`Self::comments_around_separator`]: where the node with the separator ends,
    /// and where the comments end that print behind it.
    moved_ends: Option<(u32, u32)>,
}

// Construction and the printed cursor / view state
impl<'a> Comments<'a> {
    /// The empty line behind the node that ends at `end` is printed in front of the comments that end the node,
    /// so it does not print behind them once more.
    pub fn mark_empty_line_behind(&mut self, end: u32) {
        self.empty_line_behind = end;
    }

    /// Where to stop looking for an empty line behind `comment`, which leads the node at `node_start`.
    pub fn empty_line_limit(&self, comment: &Comment, node_start: u32) -> u32 {
        if comment.span.end <= self.empty_line_behind {
            node_start.min(self.empty_line_behind)
        } else {
            node_start
        }
    }

    pub fn new(
        source_text: SourceText<'a>,
        source_type: SourceType,
        comments: &'a [Comment],
    ) -> Self {
        let mut result = Comments {
            source_text,
            reads_type_casts: !source_type.is_typescript(),
            inner: comments,
            printed_count: 0,
            last_handled_type_cast_comment: 0,
            moved_to_front: None,
            call_parenthesis: None,
            type_cast_node_span: Span::default(),
            suppressed_start: None,
            flattened_end: None,
            semicolon_in_place: None,
            empty_line_behind: 0,
            view_limit: None,
            in_specifiers: false,
            skipped: None,
            has_printed_leading: false,
            has_line_to_end: false,
            has_type_casts: false,
            argument_openers: BTreeSet::new(),
            starts_behind_nestled_type: Vec::new(),
            has_suppressions: comments.iter().any(|comment| {
                is_suppression_marker(source_text.text_for(&comment.content_span()))
            }),
            moved_ends: None,
            printed_ahead: None,
            view_end: comments.len(),
        };
        result.has_type_casts = comments.iter().any(|comment| {
            let next = source_text.next_non_whitespace_byte(comment.span.end);
            matches!(next, Some(b'(' | b'/')) && result.is_type_cast_comment(comment)
        });
        for pair in comments.windows(2) {
            if should_nestle_adjacent_comments(&pair[0], &pair[1], source_text)
                && result.is_type_cast_comment(&pair[0])
            {
                result.starts_behind_nestled_type.push(pair[1].span.start);
            }
        }
        result
    }

    /// The first comment that can make the parentheses behind it a type cast.
    pub(crate) fn first_type_cast(&self) -> Option<Span> {
        self.inner
            .iter()
            .find(|comment| self.is_type_cast_comment_followed_by_paren(comment))
            .map(|comment| comment.span)
    }

    /// Is a type cast in the parentheses of the call that ends at `call_end`?
    pub(crate) fn has_type_cast_in_arguments(&self, callee_end: u32, call_end: u32) -> bool {
        self.has_type_casts
            && self
                .all_comments_in_range(self.position_after_character(callee_end, b'('), call_end)
                .any(|comment| self.is_type_cast_comment_followed_by_paren(comment))
    }

    /// Can any node be the target of a type cast? Most files have none, which spares each node the look at its comments.
    #[inline]
    pub(crate) fn has_type_casts(&self) -> bool {
        self.has_type_casts
    }

    /// Returns comments that have not been printed yet.
    #[inline]
    pub fn unprinted_comments(&self) -> &'a [Comment] {
        &self.inner[self.printed_count..self.view_end]
    }

    /// Returns comments that have already been printed.
    #[inline]
    pub fn printed_comments(&self) -> &'a [Comment] {
        &self.inner[..self.printed_count]
    }

    #[inline]
    pub fn first_unprinted_span(&self) -> Option<Span> {
        self.unprinted_comments().first().map(|c| c.span)
    }

    pub fn comments_before_keyword(&self, end: u32, character: u8) -> &'a [Comment] {
        let before_semicolon = self.comments_before(end);
        if before_semicolon
            .iter()
            .any(|comment| self.is_suppression_comment(comment) || self.has_type_cast_tag(comment))
        {
            return &[];
        }
        self.comments_before(self.position_after_character(end, character) - 1)
    }

    /// **Critical method**: Advances the printed cursor by one.
    ///
    /// This MUST be called after formatting each comment to maintain system integrity.
    /// Failure to call this method will result in:
    /// - Comments being processed multiple times
    /// - Incorrect comment categorization in subsequent queries
    /// - Malformed formatter output
    ///
    /// This is automatically called by the trivia formatting functions, but must be
    /// called manually if comments are formatted through other means.
    #[inline]
    pub fn increment_printed_count(&mut self, comment: &Comment) {
        let next = self.inner.get(self.printed_count).map(|next| next.span);
        debug_assert_eq!(
            next,
            Some(comment.span),
            "the claimed comment must be the first unprinted one"
        );
        if next != Some(comment.span) {
            self.skipped = self.skipped.or(next).or(Some(comment.span));
        }
        self.advance_by(1);
        self.has_printed_leading = false;
        self.has_line_to_end |= comment.is_line();
    }

    pub fn has_line_to_end(&self) -> bool {
        self.has_line_to_end
    }

    /// Notes a line break in the output. Only the breaks between the entries of a list do:
    /// a line comment that already ended costs an unneeded boundary, not a wrong one.
    pub fn end_line(&mut self) {
        self.has_line_to_end = false;
    }

    #[inline]
    fn advance_by(&mut self, count: usize) {
        self.printed_count += count;
        if self.printed_count >= self.view_end {
            self.pass_printed_ahead();
        }
    }

    #[cold]
    fn pass_printed_ahead(&mut self) {
        if let Some((_, end)) =
            self.printed_ahead.take_if(|(first, _)| self.printed_count >= *first)
        {
            self.printed_count = self.printed_count.max(end);
            self.view_limit = self.view_limit.map(|limit| limit.max(self.printed_count));
            self.update_view_end();
        }
    }

    fn update_view_end(&mut self) {
        let end = self.view_limit.unwrap_or(self.inner.len());
        self.view_end = self.printed_ahead.map_or(end, |(first, _)| end.min(first));
    }

    /// Notes that the comments behind the first `count` unprinted ones, up to `last`, have printed in front of them.
    /// Until those have printed too, none behind them is in view.
    pub fn note_printed_ahead(&mut self, count: usize, last: &Comment) {
        let first = self.printed_count + count;
        let end = self.inner.partition_point(|comment| comment.span.end <= last.span.end);
        self.printed_ahead = Some((first, end));
        self.update_view_end();
    }

    /// The first comment that can bring a line break to where it ends a statement or a member:
    /// one of several lines with code in front of it on its first line, or any behind `static`.
    /// Behind `{`, `,` and `;` a line break changes nothing, wherever the comment goes.
    /// A comment that moved to the front can also end up behind a `return`.
    pub(crate) fn comment_that_can_split_code(&self) -> Option<Span> {
        if self.moved_to_front.is_some() {
            return self.moved_to_front;
        }
        let mut end = 0;
        let mut is_behind_code = false;
        let mut is_behind_static = false;
        for comment in self.inner {
            let gap = self.source_text.bytes_range(end, comment.span.start).trim_ascii_end();
            if !gap.is_empty() {
                is_behind_static = gap.ends_with(b"static");
            }
            if comment.preceded_by_newline() {
                is_behind_code = false;
            } else if let Some(last) = gap.last() {
                is_behind_code = !matches!(last, b'{' | b',' | b';');
            }
            if is_behind_static || is_behind_code && comment.is_multiline_block() {
                return Some(comment.span);
            }
            end = comment.span.end;
        }
        None
    }

    /// [`Self::increment_printed_count`] for a comment in front of its node.
    pub(crate) fn increment_printed_leading_count(&mut self, comment: &Comment) {
        let has_line_to_end = self.has_line_to_end && comment.is_block();
        self.increment_printed_count(comment);
        self.has_printed_leading = true;
        self.has_line_to_end = has_line_to_end;
    }

    /// The first comment that did not print, or not exactly once.
    pub(crate) fn first_lost(&self) -> Option<Span> {
        self.skipped.or_else(|| self.inner.get(self.printed_count).map(|comment| comment.span))
    }

    /// Advances the cursor past all comments ending before `pos`:
    /// comments a verbatim (suppressed) range already contains, or, before speculative formatting,
    /// comments outside the span of interest that would otherwise lead the speculatively formatted node.
    pub fn skip_comments_before(&mut self, pos: u32) {
        self.advance_by(self.comments_before_iter(pos).count());
    }

    /// Like [`Self::skip_comments_before`] for text that has printed as written, with the comments in it
    /// that the view hides: `a = /* prettier-ignore */ b => ({ c } /* d */);`
    pub fn skip_comments_in_verbatim_text(&mut self, end: u32) {
        let count =
            self.inner[self.printed_count..].partition_point(|comment| comment.span.end <= end);
        self.advance_by(count);
        self.restore_view_limit(self.view_limit);
    }

    /// Temporarily limits the unprinted comments view to only those before the given position.
    /// Returns the previous view limit to allow restoration.
    ///
    /// Check [`Self::has_trailing_suppression_comment`] BEFORE hiding a node's trailing comments,
    /// or the node loses its suppression.
    pub fn limit_comments_up_to(&mut self, end_pos: u32) -> Option<usize> {
        let original_limit = self.view_limit;
        let limit_index = self.printed_count
            + self.inner[self.printed_count..].partition_point(|c| c.span.start < end_pos);
        // Only update if we're actually limiting the view
        if limit_index < self.inner.len() {
            // A limit inside another one never shows what the outer one hides
            self.view_limit =
                Some(original_limit.map_or(limit_index, |limit| limit.min(limit_index)));
            self.update_view_end();
        }
        original_limit
    }

    /// Restores the view limit to a previously saved value.
    /// This is typically used after temporarily limiting the view with `limit_comments_up_to`.
    /// Verbatim text can hold comments past the saved limit, which is raised to them.
    #[inline]
    pub fn restore_view_limit(&mut self, limit: Option<usize>) {
        self.view_limit = limit.map(|limit| limit.max(self.printed_count));
        self.update_view_end();
    }

    /// Saves the current comment processing state for later restoration.
    ///
    /// Use with [`Comments::restore`] to safely perform speculative formatting
    /// without permanently advancing the comment cursor. This prevents comment
    /// deletion bugs when using `Formatter::intern` for `will_break` checks.
    ///
    /// NOTE: with [`Comments::restore`], only used by `speculate_will_break` for `is_complex_type_arguments` (`assignment_like.rs`).
    pub fn snapshot(&self) -> CommentSnapshot {
        CommentSnapshot {
            printed_count: self.printed_count,
            last_handled_type_cast_comment: self.last_handled_type_cast_comment,
            type_cast_node_span: self.type_cast_node_span,
            suppressed_start: self.suppressed_start,
            view_limit: self.view_limit,
            skipped: self.skipped,
            printed_ahead: self.printed_ahead,
            has_printed_leading: self.has_printed_leading,
            has_line_to_end: self.has_line_to_end,
        }
    }

    /// Restores comment processing state from a previous snapshot.
    ///
    /// This rolls back the comment cursor so that any comments consumed
    /// during speculative formatting are available again for real formatting.
    pub fn restore(&mut self, snapshot: CommentSnapshot) {
        self.printed_count = snapshot.printed_count;
        self.last_handled_type_cast_comment = snapshot.last_handled_type_cast_comment;
        self.type_cast_node_span = snapshot.type_cast_node_span;
        self.suppressed_start = snapshot.suppressed_start;
        self.view_limit = snapshot.view_limit;
        self.skipped = snapshot.skipped;
        self.printed_ahead = snapshot.printed_ahead;
        self.has_printed_leading = snapshot.has_printed_leading;
        self.has_line_to_end = snapshot.has_line_to_end;
        self.update_view_end();
    }
}

// Cursor-based queries: the unprinted view, for PRINTING.
// "Unprinted and before `pos`" means "this node's own leading comments" because printing follows source order.
impl<'a> Comments<'a> {
    /// Returns an iterator over comments that end before or at the given position.
    pub fn comments_before_iter(&self, pos: u32) -> impl Iterator<Item = &Comment> {
        self.unprinted_comments().iter().take_while(move |c| c.span.end <= pos)
    }

    /// Returns comments that end before or at the given position.
    pub fn comments_before(&self, pos: u32) -> &'a [Comment] {
        &self.unprinted_comments()[..self.comments_before_iter(pos).count()]
    }

    /// Returns the line comments that end before or at the given position.
    pub fn line_comments_before(&self, pos: u32) -> &'a [Comment] {
        self.comments_before_while(pos, Comment::is_line)
    }

    /// Returns comments that are on their own line and end before or at the given position,
    /// up to a type cast: it stays with its parentheses.
    pub fn own_line_comments_before(&self, pos: u32) -> &'a [Comment] {
        self.comments_before_while(pos, |comment| {
            comment.preceded_by_newline() && !self.is_type_cast_comment_followed_by_paren(comment)
        })
    }

    /// The leading run of [`Self::comments_before_iter`] satisfying `predicate`, as a slice.
    fn comments_before_while(
        &self,
        pos: u32,
        predicate: impl Fn(&Comment) -> bool,
    ) -> &'a [Comment] {
        let index = self.comments_before_iter(pos).take_while(|c| predicate(c)).count();
        &self.unprinted_comments()[..index]
    }

    /// Returns comments that end at or after the given position.
    #[inline]
    pub fn comments_after(&self, pos: u32) -> &'a [Comment] {
        let comments = self.unprinted_comments();
        &comments[comments.partition_point(|c| c.span.end < pos)..]
    }

    /// Returns comments between the given positions.
    /// Unlike [`Self::all_comments_in_range`], a comment ending exactly at `start` is included.
    pub fn comments_in_range(&self, start: u32, end: u32) -> &'a [Comment] {
        let comments = self.comments_after(start);
        let end_index = comments.iter().take_while(|c| c.span.end <= end).count();
        &comments[..end_index]
    }

    /// Returns end-of-line comments that are after the given position.
    pub fn end_of_line_comments_after(&self, pos: u32) -> &'a [Comment] {
        self.end_of_line_run(self.comments_after(pos), pos)
    }

    /// Returns comments that occur before the first instance of a specific character (a lexical byte scan, see the module doc).
    /// Not on [`gap_segments`]: the result is a comment count, and the gap after the last comment is not scanned.
    /// The comments that printed already are not scanned either: `// }` behind a type of a template literal holds no `}` of the code.
    pub(crate) fn comments_before_character(&self, mut start: u32, character: u8) -> &'a [Comment] {
        // The usual case, a callee in front of its `(`
        if self.source_text.as_bytes().get(start as usize) == Some(&character) {
            return &[];
        }
        let comments = self.comments_after(start);
        let Some(last) = comments.last() else {
            return comments;
        };

        for comment in self.all_comments_after(start) {
            if self.source_text.bytes_contain(start, comment.span.start, character) {
                let end = comments.partition_point(|c| c.span.start < comment.span.start);
                return &comments[..end];
            }
            if comment.span.start == last.span.start {
                break;
            }
            start = comment.span.end;
        }

        comments
    }

    /// All pending comments before the first `character` behind `start`, those before `start` included:
    /// a statement leaves the ones on their own lines before its `;` to what follows it.
    /// None if one of them belongs to the code that follows.
    pub(crate) fn pending_comments_before_character(
        &self,
        start: u32,
        character: u8,
    ) -> &'a [Comment] {
        if self.comments_before_iter(start).any(|comment| {
            self.is_suppression_comment(comment) || self.is_type_cast_comment(comment)
        }) {
            return &[];
        }
        self.comments_before(self.position_after_character(start, character) - 1)
    }

    /// The pending comments before `end`, split at the one token among them (a keyword such as `extends`),
    /// found from `end` backwards as the first gap holding anything but whitespace and the `(`s an expression's span leaves out
    /// (a lexical byte scan, see the module doc); `([], all)` when no gap holds it.
    pub(crate) fn split_at_token_before(&self, end: u32) -> (&'a [Comment], &'a [Comment]) {
        let comments = self.comments_before(end);
        let mut gap_end = end;
        for (index, comment) in comments.iter().enumerate().rev() {
            if !self
                .source_text
                .slice_range(comment.span.end, gap_end)
                .trim_matches(|c: char| c.is_whitespace() || c == '(')
                .is_empty()
            {
                return comments.split_at(index + 1);
            }
            gap_end = comment.span.start;
        }
        (&[], comments)
    }

    /// The comments in front of the first type of a heritage clause that trail the name (Prettier's `handleClassComments`):
    /// those before the keyword, and behind it the ones that end their line.
    /// Behind the keyword of a superclass it takes those on their own line too: `class A extends // c⏎ B` -> `class A // c⏎ extends B`.
    pub(crate) fn comments_trailing_name_before_heritage(
        &self,
        first_heritage: u32,
        is_superclass: bool,
    ) -> &'a [Comment] {
        let (before_keyword, after_keyword) = self.split_at_token_before(first_heritage);
        let count = after_keyword
            .iter()
            .take_while(|comment| {
                let trails_name = if is_superclass {
                    comment.preceded_by_newline() || comment.followed_by_newline()
                } else {
                    !comment.preceded_by_newline() && comment.followed_by_newline()
                };
                trails_name
                    && !self.has_type_cast_tag(comment)
                    && !self.is_suppression_comment(comment)
            })
            .count();
        &self.comments_before(first_heritage)[..before_keyword.len() + count]
    }

    /// Comments sitting between `pos` and a closing source paren (a lexical byte scan, see the module doc).
    /// `None` when there is no such comment or another token intervenes.
    pub(crate) fn comments_before_closing_paren(&self, pos: u32) -> Option<&'a [Comment]> {
        let comments = self.comments_after(pos);
        let first = comments.first()?;
        // Those in front of them can have printed already
        let start = self
            .all_comments_in_range(pos, first.span.start)
            .try_fold(pos, |end, comment| {
                self.source_text
                    .is_blank_between(end, comment.span.start, "")
                    .then_some(comment.span.end)
            })
            .unwrap_or(pos);
        self.comment_run_before_closing_paren(comments, start)
    }

    /// The pending comments behind `pos` with only closing parentheses between them.
    pub(crate) fn comments_behind_parentheses(&self, pos: u32) -> &'a [Comment] {
        let comments = self.comments_after(pos);
        let mut end = pos;
        let count = comments
            .iter()
            .take_while(|comment| {
                let is_behind = self.source_text.is_blank_between(end, comment.span.start, ")");
                end = comment.span.end;
                is_behind
            })
            .count();
        &comments[..count]
    }

    pub(crate) fn closing_paren_after(&self, pos: u32, last: bool) -> Option<u32> {
        let source_end = u32::try_from(self.source_text.len()).ok()?;
        gap_segments(self.all_comments_after(pos), pos, source_end)
            .flat_map(|(from, to)| (from..to).zip(self.source_text.bytes_range(from, to)))
            .filter(|(_, byte)| !byte.is_ascii_whitespace())
            .take_while(|(_, byte)| **byte == b')')
            .map(|(start, _)| start)
            .take(if last { usize::MAX } else { 1 })
            .last()
    }

    /// Gets trailing comments for a node based on its context.
    /// Returns comments that should be printed as trailing comments for `preceding_node`.
    ///
    /// `following_span_start` is the start position of the following sibling node, or 0 if none.
    pub fn get_trailing_comments(
        &self,
        enclosing_span: Span,
        preceding_span: Span,
        following_span_start: u32,
    ) -> &'a [Comment] {
        let comments = self.unprinted_comments();
        if comments.is_empty() {
            return &[];
        }

        let source_text = self.source_text;

        // All of the comments before this node are printed already.
        debug_assert!(
            comments.first().is_none_or(|comment| comment.span.end > preceding_span.start)
        );

        if following_span_start == 0 {
            // Find dangling comments at the end of the enclosing node
            let comments = self.comments_before(enclosing_span.end);

            // When the enclosing statement ends at the very position the preceding node does
            // (a single-statement body sharing its distant `;`),
            // ```js
            // if (1) foo
            // // c
            // ;
            // ```
            // every comment here sits inside the preceding node,
            // and own-line and line comments the preceding statement deferred must escape the enclosing statement
            // to stay own-line for a later pass (the next statement's leading comments),
            // like Prettier whose statement `locEnd` excludes the trailing `;`.
            // When the enclosing node continues past the preceding one (e.g. a block's last statement),
            // the loop below keeps them inside as trailing comments instead.
            if enclosing_span.end == preceding_span.end {
                for (idx, comment) in comments.iter().enumerate() {
                    if !comment.preceded_by_newline() && !comment.is_line() {
                        continue;
                    }
                    // Everything from here to the terminator must be trivia:
                    // a run of own-line comments separated by whitespace, then the `;`.
                    let mut pos = comment.span.end;
                    let mut deferrable = true;
                    for next in &comments[idx + 1..] {
                        if !next.preceded_by_newline()
                            || !holds_only_space(source_text, pos, next.span.start, b"")
                        {
                            deferrable = false;
                            break;
                        }
                        pos = next.span.end;
                    }
                    if deferrable
                        && holds_only_space(source_text, pos, preceding_span.end, b";")
                        && source_text.bytes_contain(pos, preceding_span.end, b';')
                    {
                        return &comments[..idx];
                    }
                }
                return comments;
            }

            let mut start = preceding_span.end;
            for (idx, comment) in comments.iter().enumerate() {
                // Comments inside the preceding node, which should be printed without checking
                if start > comment.span.start {
                    continue;
                }

                if !holds_only_space(source_text, start, comment.span.start, b"),;") {
                    return &comments[..idx];
                }

                start = comment.span.end;
            }

            return comments;
        }

        let mut comment_index = 0;
        // The comments up to the last one that ends its line trail the preceding node.
        let mut trailing_count = 0;
        // The following node starts at or after the enclosing end (spans are half-open),
        // so every comment inside the enclosing node is trailing.
        let following_is_outside = following_span_start >= enclosing_span.end;
        let mut gap_end = following_span_start;

        while let Some(comment) = comments.get(comment_index) {
            // Stop if the comment:
            // 1. is over the following node
            // 2. is after the enclosing node, which means the comment should be printed in the parent node.
            if comment.span.end > following_span_start || comment.span.end > enclosing_span.end {
                break;
            }

            if following_is_outside {
                // Inside the enclosing node by the check above, so continue checking the next comment.
            } else if self.is_type_cast_comment(comment) {
                // `A || /* @type {Number} */ (B)`:
                //      ^^^^^^^^^^^^^^^^^^^^^^^^
                // Type cast comments should always be treated as leading comment to the following node,
                // with the comments of several lines that Prettier joins with them: `*//**`
                let is_joined =
                    |comment: &Comment| is_alignable_block_comment(comment, source_text);
                let mut first = comment_index;
                while let Some(previous) = comments[trailing_count..first].last()
                    && previous.span.end == comments[first].span.start
                    && is_joined(previous)
                    && is_joined(&comments[first])
                {
                    first -= 1;
                }
                // Joined with `/*⏎ *//**⏎ * @type`, it starts like any other comment
                if is_jsdoc_comment(&comments[first]) {
                    comment_index = first;
                    break;
                }
                if comment.followed_by_newline() {
                    trailing_count = comment_index + 1;
                }
            } else if comment.preceded_by_newline() {
                // Own-line comments should be treated as leading comments to the following node
                break;
            } else if trailing_count > 0
                && [b']', b'>'].into_iter().any(|bracket| {
                    // `<T // c⏎>// d⏎a`: a type assertion
                    (bracket == b']'
                        || source_text
                            .bytes_range(enclosing_span.start, enclosing_span.end)
                            .starts_with(b"<"))
                        && source_text.bytes_contain(
                            comments[comment_index - 1].span.end,
                            comment.span.start,
                            bracket,
                        )
                })
            {
                // `[K in U // c⏎]: // d⏎[]`: inside the brackets, `// d` moves out again in the next run
                break;
            } else if comment.followed_by_newline() {
                // End-of-line comments are always trailing comments to the preceding node.
                trailing_count = comment_index + 1;
            }

            comment_index += 1;
        }

        // Find the first comment (from the end) that has non-whitespace/non-paren content after it
        for (idx, comment) in
            comments[..comment_index].iter().enumerate().skip(trailing_count).rev()
        {
            if holds_only_space(source_text, comment.span.end, gap_end, b"(") {
                gap_end = comment.span.start;
            } else {
                // If there is a non-whitespace character, we stop here
                trailing_count = idx + 1;
                break;
            }
        }

        self.without_comments_that_end_a_type(&comments[..trailing_count], preceding_span.end)
    }

    /// `[`, `is` and `extends` cannot follow a line break in a type,
    /// so a comment of several lines behind one of them does not move in front of it:
    /// ```ts
    /// type A = B[/* c
    ///  */ /** @type {D} */ "e"];
    /// ```
    fn without_comments_that_end_a_type(
        &self,
        comments: &'a [Comment],
        preceding_end: u32,
    ) -> &'a [Comment] {
        if !comments.iter().any(Comment::is_multiline_block) {
            return comments;
        }
        let mut end = preceding_end;
        for (index, comment) in comments.iter().enumerate() {
            let gap =
                self.source_text.bytes_range(end, end.max(comment.span.start)).trim_ascii_end();
            if [&b"extends"[..], b"is", b"["].iter().any(|token| gap.ends_with(token))
                && !(gap.ends_with(b"is") && self.follows_asserts(preceding_end))
                && comments[index..].iter().any(Comment::is_multiline_block)
            {
                return &comments[..index];
            }
            end = comment.span.end;
        }
        comments
    }

    fn follows_asserts(&self, name_end: u32) -> bool {
        let before = self.source_text.bytes_range(0, name_end);
        let name_start = before.iter().rposition(u8::is_ascii_whitespace).unwrap_or(0);
        before[..name_start].trim_ascii_end().ends_with(b"asserts")
    }

    /// The comments on their own lines in front of the `;` or `,` behind a node, and those that end the line of it:
    /// ```js
    /// a()
    /// // own line
    /// ; // end of line
    /// b;
    /// ```
    /// The separator moves up to the node, and Prettier takes the second kind with it, but not between specifiers.
    #[inline]
    pub fn comments_around_separator(
        &self,
        enclosing_span: Span,
        following_span_start: u32,
    ) -> Option<(&'a [Comment], &'a [Comment])> {
        if self.unprinted_comments().first()?.span.start >= following_span_start {
            return None;
        }
        self.find_comments_around_separator(enclosing_span, following_span_start)
    }

    fn find_comments_around_separator(
        &self,
        enclosing_span: Span,
        following_span_start: u32,
    ) -> Option<(&'a [Comment], &'a [Comment])> {
        let comments = self.unprinted_comments();
        let first = comments.first()?;
        if !first.preceded_by_newline()
            || following_span_start >= enclosing_span.end
            // Most comments stand in front of code
            || self
                .source_text
                .next_non_whitespace_byte(first.span.end)
                .is_some_and(|byte| byte.is_ascii() && !matches!(byte, b'/' | b';' | b','))
        {
            return None;
        }
        let gap = |index: usize| {
            let end = comments.get(index + 1)?.span.start;
            Some(self.source_text.slice_range(comments[index].span.end, end).trim_matches(is_blank))
        };
        let mut last = 0;
        while gap(last)?.is_empty() {
            last += 1;
        }
        if !matches!(gap(last)?, ";" | ",") {
            return None;
        }
        let (own_line, rest) = comments.split_at(last + 1);
        // Between specifiers, comments that end their line trail the one in front of them
        if self.in_specifiers && own_line.iter().any(Comment::followed_by_newline) {
            return None;
        }
        let mut count = 0;
        loop {
            let comment = rest.get(count)?;
            if comment.preceded_by_newline()
                || comment.span.end > following_span_start
                || self.is_type_cast_comment(comment)
                || self.is_suppression_comment(comment)
            {
                return None;
            }
            count += 1;
            if comment.followed_by_newline() {
                // The last one leads the next node, which none of the others is in front of
                let leads_next = !own_line[last].followed_by_newline();
                let has_more =
                    rest.get(count).is_some_and(|it| it.span.start < following_span_start);
                return (!(leads_next && has_more)).then(|| (own_line, &rest[..count]));
            }
            if !gap(last + count)?.is_empty() {
                return None;
            }
        }
    }

    /// Notes that the comments up to `comments_end` have printed behind the node that ends at `node_end`.
    pub fn set_moved_ends(&mut self, node_end: u32, comments_end: u32) {
        self.moved_ends = Some((node_end, comments_end));
    }

    /// Where the comments end that have printed behind the node that ends at `node_end`.
    pub fn moved_comments_end(&self, node_end: u32) -> Option<u32> {
        self.moved_ends.filter(|(end, _)| *end == node_end).map(|(_, end)| end)
    }

    /// Whether no comment belongs to the only specifier of an import or export as a whole.
    /// One between its words belongs to one of them, unless a line break is next to it.
    pub fn keeps_single_specifier_on_line(
        &self,
        start: u32,
        specifier: Span,
        source_start: Option<u32>,
    ) -> bool {
        self.comments_before_character(start, b'}').iter().all(|comment| {
            specifier.contains_inclusive(comment.span)
                && !comment.preceded_by_newline()
                && !comment.followed_by_newline()
        }) && source_start.is_none_or(|source_start| {
            self.comments_behind_last_specifier(specifier.end, source_start).is_empty()
        })
    }

    /// The comments from `start` to the module source of an import or export that trail its last specifier:
    /// all up to the last one that ends its line or has a token behind it (Prettier's `handleImportSpecifierComments`).
    pub(crate) fn comments_behind_last_specifier(
        &self,
        start: u32,
        source_start: u32,
    ) -> &'a [Comment] {
        let comments = self.comments_before(source_start);
        let comments = &comments[comments.partition_point(|comment| comment.span.start < start)..];
        let mut gap_end = source_start;
        for (index, comment) in comments.iter().enumerate().rev() {
            let ends_its_line_or_has_a_token_behind = comment.followed_by_newline()
                || !comment.preceded_by_newline()
                    && !self.source_text.is_blank_between(comment.span.end, gap_end, "");
            if ends_its_line_or_has_a_token_behind && !self.has_type_cast_tag(comment) {
                return &comments[..=index];
            }
            gap_end = comment.span.start;
        }
        &[]
    }

    pub fn has_semicolon_in_place_between(&self, start: u32, end: u32) -> bool {
        self.semicolon_in_place.is_some_and(|semicolon| (start..end).contains(&semicolon))
    }

    /// The first pending comments of the property at `span` that end their line, outside its key and value.
    /// They lead the property (Prettier's `handlePropertyComments`, which also takes those behind another comment):
    /// ```js
    /// a = {
    ///   b: // c
    ///     1,
    /// };
    /// ```
    pub(crate) fn comments_leading_property(
        &self,
        span: Span,
        key: Span,
        value: Span,
    ) -> &'a [Comment] {
        let comments = self.comments_before(span.end);
        let candidates = self
            .runs(comments)
            .take_while(|run| {
                run.last().is_some_and(Comment::followed_by_newline)
                    || (run[0].span.start > key.end
                        && self.source_text.bytes_contain(key.end, run[0].span.start, b':'))
            })
            .flatten()
            .take_while(|comment| {
                !key.contains_inclusive(comment.span)
                    && !value.contains_inclusive(comment.span)
                    && !comment.preceded_by_newline()
                    && !self.is_type_cast_comment(comment)
                    && !self.is_suppression_comment(comment)
                    && !comment.is_pure()
                    && !comment.is_no_side_effects()
            })
            .count();
        let count = comments[..candidates]
            .iter()
            .rposition(Comment::followed_by_newline)
            .map_or(0, |last| last + 1);
        &comments[..count]
    }

    /// Is the comment printed last a line comment behind its node, with only closing punctuation between it and `position`?
    pub(crate) fn is_behind_printed_line_comment(&self, position: u32) -> bool {
        !self.has_printed_leading
            && self.printed_comments().last().is_some_and(|comment| {
                comment.is_line()
                    && comment.span.end <= position
                    && !self.has_semicolon_in_place_between(comment.span.end, position)
                    && self.source_text.is_blank_between(comment.span.end, position, ";,")
            })
    }

    /// End of the content including its source parentheses:
    /// the position after the last `)` between `content_end` and `node_end` (`)` bytes inside comments don't count),
    /// or `content_end` itself when the content is not parenthesized.
    ///
    /// Comments before this position sit inside the parentheses and belong to the content;
    /// only comments after it may move behind the semicolon (a lexical byte scan, see the module doc).
    pub(crate) fn end_including_source_parens(&self, content_end: u32, node_end: u32) -> u32 {
        #[expect(clippy::cast_possible_truncation)] // Offsets fit in `u32`, source length does
        let position_after_last_close_paren = |from: u32, to: u32| {
            let offset = self.source_text.bytes_range(from, to).iter().rposition(|&b| b == b')')?;
            Some(from + offset as u32 + 1)
        };

        gap_segments(self.comments_in_range(content_end, node_end), content_end, node_end)
            .filter_map(|(from, to)| position_after_last_close_paren(from, to))
            .last()
            .unwrap_or(content_end)
    }

    /// Checks if there are any comments between the given positions.
    pub fn has_comment_in_range(&self, start: u32, end: u32) -> bool {
        let comments = self.unprinted_comments();
        comments
            .get(comments.partition_point(|comment| comment.span.end <= start))
            .is_some_and(|comment| comment.span.end <= end)
    }

    /// Checks if there are any comments within the given span.
    #[inline]
    pub fn has_comment_in_span(&self, span: Span) -> bool {
        self.has_comment_in_range(span.start, span.end)
    }

    /// Checks if there are any comments before the given position.
    #[inline]
    pub fn has_comment_before(&self, start: u32) -> bool {
        self.comments_before_iter(start).next().is_some()
    }

    /// Checks if there are any leading own-line comments before the given position.
    pub fn has_leading_own_line_comment(&self, start: u32) -> bool {
        self.comments_before_iter(start).any(Comment::followed_by_newline)
    }

    /// The last printed comment when it is a line comment starting after `pos`:
    /// a pending `line_suffix` the printer flushes past an operator.
    /// ```ts
    /// const a // c
    /// = 1
    ///
    /// (foo // c
    /// ) as T
    /// ```
    /// For layout decisions that run after the left side printed, where cursor-based queries no longer see it.
    pub fn printed_line_comment_after(&self, pos: u32) -> Option<&'a Comment> {
        self.printed_comments()
            .last()
            .filter(|comment| comment.is_line() && comment.span.start >= pos)
    }

    /// Whether `byte` is the next code behind the line comment: `type A // c⏎ = B | C`
    pub fn is_line_comment_in_front_of(&self, comment: &Comment, byte: u8) -> bool {
        comment.is_line() && self.source_text.next_non_whitespace_byte_is(comment.span.end, byte)
    }

    /// Whether any comment that starts behind `pos` and has printed is a line comment.
    pub fn has_printed_line_comment_after(&self, pos: u32) -> bool {
        self.printed_comments()
            .iter()
            .rev()
            .take_while(|comment| comment.span.start >= pos)
            .any(Comment::is_line)
    }

    /// Index into [`Self::unprinted_comments`] of the first cast comment
    /// ([`Self::is_type_cast_comment_followed_by_paren`]) before the given span.
    /// Cursor-based on purpose: printing peels nested casts one per pass (see `utils/typecast.rs`).
    pub fn get_type_cast_comment_index(&self, span: Span) -> Option<usize> {
        self.comments_before_iter(span.start)
            .position(|comment| self.is_type_cast_comment_followed_by_paren(comment))
    }

    pub fn has_end_of_line_comment_after(&self, pos: u32) -> bool {
        !self.end_of_line_comments_after(pos).is_empty()
    }

    /// Checks if the node has a suppression comment:
    /// an unprinted one before it, or one that its parent prints ([`Self::mark_suppressed`]).
    pub fn is_suppressed(&self, start: u32) -> bool {
        self.has_suppressions
            && (self.suppressed_start == Some(start)
                || self
                    .comments_before_iter(start)
                    .any(|comment| self.is_suppression_comment(comment)))
    }

    /// Whether a suppression comment stands in front of the node at `start`, printed or not.
    pub fn has_suppression_in_front(&self, start: u32) -> bool {
        let mut position = start;
        self.has_suppressions
            && self
                .all_comments_before(start)
                .iter()
                .rev()
                .take_while(|comment| {
                    let gap_end = std::mem::replace(&mut position, comment.span.start);
                    self.source_text.is_blank_between(comment.span.end, gap_end, "(")
                })
                .any(|comment| self.is_suppression_comment(comment))
    }

    /// Suppresses the node at `start` whichever comments are visible; returns the previous mark.
    ///
    /// ```ts
    /// type A = // oxfmt-ignore
    ///   B  <C>;
    /// ```
    /// Here the comment prints behind the operator, which it keeps its line with, and still targets the right-hand side.
    /// `AssignmentLike` leaves the mark set, as no ancestor shares the start of a right-hand side,
    /// and so does the left side of `as`, as its ancestors have been asked already.
    pub fn mark_suppressed(&mut self, start: Option<u32>) -> Option<u32> {
        std::mem::replace(&mut self.suppressed_start, start)
    }

    /// A suppression comment behind a flattened binary expression has no effect, as in Prettier:
    /// it trails the whole expression, which no longer prints as one: `a && b /* prettier-ignore */ && c`
    pub fn mark_flattened(&mut self, end: u32) {
        if self.has_suppressions {
            self.flattened_end = Some(end);
        }
    }

    pub fn mark_semicolon_in_place(&mut self, start: u32) {
        self.semicolon_in_place = Some(start);
    }

    /// Checks if there is a trailing suppression comment on the same line.
    ///
    /// This supports patterns like:
    /// `statement(); // prettier-ignore`
    /// `statement(); /* prettier-ignore */`
    /// `value, // prettier-ignore`
    /// `call(value /* prettier-ignore */)`
    ///
    /// Asked by position: whether code is ignored does not depend on the comments that are printed or hidden.
    #[inline]
    pub fn has_trailing_suppression_comment(&self, pos: u32) -> bool {
        // Asked once per node: gate on the (cache-hot) source bytes before searching the comment array.
        self.has_suppressions
            && self.flattened_end != Some(pos)
            && self.may_start_comment_behind(pos)
            && self.is_suppressed_by_run(
                &self.inner[self.inner.partition_point(|comment| comment.span.end < pos)..],
                pos,
            )
    }

    fn is_suppressed_by_run(&self, comments: &'a [Comment], pos: u32) -> bool {
        let is_suppression = |comment: &Comment| self.is_suppression_comment(comment);
        self.end_of_line_run(comments, pos).iter().any(is_suppression)
            || self.run_in_front_of_token(comments, pos).iter().any(is_suppression)
    }

    /// The comments right behind the node that ends at `pos`, when a token follows them that no other node starts with:
    /// they trail the node. In front of a node they lead it.
    /// Over more than one line, only the end of the enclosing node is sure to follow the last one in it.
    fn run_in_front_of_token(&self, comments: &'a [Comment], pos: u32) -> &'a [Comment] {
        let mut end = pos;
        let mut count = 0;
        let mut spans_lines = false;
        let mut is_behind_comma = false;
        for comment in comments {
            let gap = self.source_text.bytes_range(end, comment.span.start);
            if !gap.iter().all(|byte| byte.is_ascii_whitespace() || *byte == b',') {
                break;
            }
            is_behind_comma |= gap.contains(&b',');
            spans_lines |= comment.is_line() || gap.contains(&b'\n');
            end = comment.span.end;
            count += 1;
        }
        if count == 0 {
            return &[];
        }
        let is_followed_by_token = match self.source_text.next_non_whitespace_byte(end) {
            Some(b')' | b']' | b'}' | b'>') => true,
            None | Some(b';') => !is_behind_comma,
            Some(byte) => {
                !spans_lines && !is_behind_comma && self.continues_expression(pos, end, byte)
            }
        };
        if is_followed_by_token { &comments[..count] } else { &[] }
    }

    /// Whether the code that starts with `byte` behind `end` goes on with the expression or type that ends at `pos`.
    fn continues_expression(&self, pos: u32, end: u32, byte: u8) -> bool {
        const KEYWORDS: [&str; 8] =
            ["in", "instanceof", "as", "satisfies", "extends", "implements", "while", "finally"];
        match byte {
            b',' | b':' | b'?' | b'=' | b'.' | b'&' | b'|' | b'^' | b'%' | b'*' => true,
            // Behind a statement they can start the next one
            b'(' | b'[' | b'+' | b'-' | b'/' | b'!' => {
                self.source_text.as_bytes()[pos as usize - 1] != b';'
            }
            // Not in front of type arguments
            b'<' => {
                let rest = self.source_text[end as usize..].trim_start().as_bytes();
                matches!(rest.get(1), Some(b'<' | b'=' | b' '))
            }
            _ => {
                let rest = self.source_text[end as usize..].trim_start();
                KEYWORDS.iter().any(|keyword| {
                    rest.strip_prefix(keyword).is_some_and(|rest| {
                        !rest.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$'))
                    })
                })
            }
        }
    }

    /// [`Self::has_trailing_suppression_comment`] behind the node at `span` or behind parentheses around it:
    /// `(a, b) // prettier-ignore`
    #[inline]
    pub fn has_suppression_comment_behind(&self, span: Span) -> bool {
        self.has_suppressions && self.is_suppressed_from_behind(span)
    }

    fn is_suppressed_from_behind(&self, mut span: Span) -> bool {
        loop {
            if self.has_trailing_suppression_comment(span.end) {
                return true;
            }
            let Some(parens) = self.grouping_parens(span) else { return false };
            span = parens;
        }
    }

    /// The parentheses right around `span` that only group it, not those of arguments, parameters or a statement head.
    fn grouping_parens(&self, span: Span) -> Option<Span> {
        let bytes = self.source_text.as_bytes();
        let close = self.start_of_code_behind(span.end);
        if bytes.get(close as usize) != Some(&b')')
            || bytes[self.start_of_code_behind(close + 1) as usize..].starts_with(b"=>")
        {
            return None;
        }
        let open = self.end_of_code_before(span.start).checked_sub(1)?;
        if bytes[open as usize] != b'(' {
            return None;
        }
        let before = self.source_text.slice_range(0, self.end_of_code_before(open));
        let word = before
            .rsplit(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$' | '#')))
            .next()
            .unwrap_or_default();
        let is_grouping = if word.is_empty() {
            !before.ends_with([')', ']', '>', '`', '"', '\''])
        } else {
            !before.strip_suffix(word).is_some_and(|before| before.ends_with('.'))
                && matches!(
                    word,
                    "return"
                        | "throw"
                        | "yield"
                        | "await"
                        | "typeof"
                        | "void"
                        | "delete"
                        | "new"
                        | "in"
                        | "of"
                        | "instanceof"
                        | "extends"
                        | "case"
                        | "default"
                        | "else"
                        | "do"
                        | "as"
                        | "satisfies"
                        | "keyof"
                        | "is"
                )
        };
        (is_grouping || before.ends_with("=>")).then_some(Span::new(open, close + 1))
    }

    /// Where the code behind `pos` starts, without blanks and comments.
    pub fn start_of_code_behind(&self, pos: u32) -> u32 {
        let mut start = pos as usize;
        loop {
            let rest = &self.source_text[start..];
            start += rest.len() - rest.trim_start().len();
            #[expect(clippy::cast_possible_truncation)] // Offsets fit in `u32`, source length does
            let position = start as u32;
            match self.first_comment_after(position) {
                Some(comment) if comment.span.start == position => {
                    start = comment.span.end as usize;
                }
                _ => return position,
            }
        }
    }

    /// Where the code in front of `pos` ends, without blanks and comments.
    #[expect(clippy::cast_possible_truncation)] // Offsets fit in `u32`, source length does
    fn end_of_code_before(&self, pos: u32) -> u32 {
        let mut end = pos;
        loop {
            end = self.source_text.slice_range(0, end).trim_end().len() as u32;
            match self.all_comments_before(end).last() {
                Some(comment) if comment.span.end == end => end = comment.span.start,
                _ => return end,
            }
        }
    }

    /// Whether the bytes behind `pos` can be those of a comment: `//`, `/*`, `<!--` or `-->`.
    #[inline]
    fn may_start_comment_behind(&self, pos: u32) -> bool {
        matches!(
            self.source_text.next_byte_skipping(pos, |byte| {
                is_end_of_line_gap_byte(byte) || byte.is_ascii_whitespace()
            }),
            Some(b'/' | b'<' | b'-')
        )
    }

    /// Whether no comment is for the generated `fmt` of the node at `span` to print or to act on,
    /// so that it can skip all of its comment queries:
    /// - every unprinted comment ends after the node and after its parent (`enclosing_span`)
    ///   - none leads it, none is in it
    ///   - its trailing pass only claims comments that end in the parent ([`Self::get_trailing_comments`])
    /// - nothing suppresses it ([`Self::is_span_suppressed`])
    ///   - no unprinted comment ends before it, so only the parent's mark is left of [`Self::is_suppressed`]
    /// - if it `can_be_cast_target`, no printed type cast comment makes it one ([`Self::printed_type_cast_comment_before`])
    ///
    /// Every comment the node's `write` prints is after these, so its trailing pass would still find none.
    /// Debug builds assert that the skipped queries agree (the type cast one in the generated `fmt`).
    #[inline]
    pub fn is_quiet(
        &self,
        span: Span,
        enclosing_span: impl Fn() -> Span,
        following_span_start: u32,
        can_be_cast_target: bool,
    ) -> bool {
        let quiet = self
            .unprinted_comments()
            .first()
            .is_none_or(|next| next.span.end > span.end && next.span.end > enclosing_span().end)
            && !self.has_suppression_comment_behind(span)
            && self.suppressed_start != Some(span.start)
            && !(can_be_cast_target && self.printed_type_cast_comment_before(span.start).is_some());
        debug_assert!(
            !quiet
                || (self.comments_before(span.start).is_empty()
                    && self
                        .get_trailing_comments(enclosing_span(), span, following_span_start)
                        .is_empty()
                    && !self.is_span_suppressed(span)),
            "a quiet node at {span:?} has comments to format"
        );
        quiet
    }

    /// The last printed comment, if it is a type cast comment followed by `(` before `start`
    /// that no cast target has handled yet (see `classify_type_cast`).
    pub fn printed_type_cast_comment_before(&self, start: u32) -> Option<&'a Comment> {
        if self.is_handled_type_cast_comment() {
            return None;
        }
        self.printed_comments().last().filter(|comment| {
            comment.span.end <= start && self.is_type_cast_comment_followed_by_paren(comment)
        })
    }

    /// Whether a leading comment or one trailing the node's end suppresses it
    /// (`A = 1, // prettier-ignore`); the check every generated `fmt` runs.
    #[inline]
    pub fn is_span_suppressed(&self, span: Span) -> bool {
        self.is_suppressed(span.start) || self.has_suppression_comment_behind(span)
    }

    /// Whether an ignore comment that has printed marked the node at `start` ([`Self::mark_suppressed`]).
    pub fn is_marked_suppressed(&self, start: u32) -> bool {
        self.suppressed_start == Some(start)
    }

    pub fn has_suppressions(&self) -> bool {
        self.has_suppressions
    }

    /// The end of the printed comments behind `pos`, which a node printed behind its terminator: `a; /* b */`
    pub fn end_of_printed_comments_behind(&self, pos: u32) -> u32 {
        self.printed_comments().last().map_or(pos, |last| last.span.end.max(pos))
    }

    /// Whether one of the `comments` is a suppression comment.
    #[inline]
    pub fn has_suppression_in(&self, comments: &[Comment]) -> bool {
        self.has_suppressions && comments.iter().any(|comment| self.is_suppression_comment(comment))
    }

    /// [`Self::is_span_suppressed`] for a union: one in front of it on a line of its own suppresses its first member.
    pub fn is_union_suppressed(&self, span: Span) -> bool {
        self.has_suppressions
            && (self.suppressed_start == Some(span.start)
                || self.comments_before_iter(span.start).any(|comment| {
                    self.is_suppression_comment(comment) && !comment.preceded_by_newline()
                })
                || self.has_suppression_comment_behind(span))
    }

    /// [`Self::is_span_suppressed`], plus the shape a formatter-owned terminator adds: a trailing comment after the content
    /// when the source `;` sits on a later line (`foo() // prettier-ignore` + `;[].sort()`, the `semi: false` style).
    /// `content_end` is asked only for that shape (the span's last comment is a suppression comment).
    pub fn is_node_suppressed(
        &self,
        span: Span,
        content_end: impl FnOnce() -> Option<u32>,
    ) -> bool {
        // The common case, every statement pays this check
        if !self.has_suppressions {
            return false;
        }
        if self.is_span_suppressed(span) {
            return true;
        }
        let Some(last) = self.all_comments_before(span.end).last() else { return false };
        last.span.start >= span.start
            && self.is_suppression_comment(last)
            && content_end().is_some_and(|end| self.has_trailing_suppression_comment(end))
    }

    /// Whether the range holds a `;` or a `)` outside comments (`foo /* ; */` doesn't count).
    /// Why a `)` counts as a statement terminator: see `trailing_comments_to_move_behind_semicolon`
    /// (a lexical byte scan, see the module doc).
    pub(crate) fn has_semicolon_or_closing_paren_in_range(&self, start: u32, end: u32) -> bool {
        gap_segments(self.comments_in_range(start, end), start, end).any(|(from, to)| {
            self.source_text.bytes_range(from, to).iter().any(|&b| matches!(b, b';' | b')'))
        })
    }
}

// Position-based queries: ALL comments (printed and hidden ones included), for LAYOUT DECISIONS.
impl<'a> Comments<'a> {
    /// Position-based variant of [`Self::comments_in_range`] (contained in `[start, end]`).
    pub fn all_comments_in_range(&self, start: u32, end: u32) -> std::slice::Iter<'a, Comment> {
        let first = self.inner.partition_point(|comment| comment.span.start < start);
        let behind = &self.inner[first..];
        behind[..behind.iter().take_while(|comment| comment.span.end <= end).count()].iter()
    }

    /// Whether a comment behind `pos` ends its line in front of a closing parenthesis: `(a // c⏎)`
    pub fn has_comment_ending_line_in_parentheses(&self, pos: u32) -> bool {
        let run = self.comment_run_before_closing_paren(self.all_comments_after(pos), pos);
        run.and_then(|run| run.iter().find(|comment| comment.followed_by_newline()))
            .is_some_and(|comment| !comment.preceded_by_newline())
    }

    /// Whether a comment stands between the `(` behind `start` and the `)` that ends at `end`.
    pub fn has_comment_in_empty_parentheses(&self, start: u32, end: u32) -> bool {
        self.all_comments_in_range(start, end).as_slice().last().is_some_and(|last| {
            let open = self.position_after_character(start, b'(');
            open <= last.span.start
        })
    }

    /// Position-based variant of [`Self::comments_before`].
    pub fn all_comments_before(&self, pos: u32) -> &'a [Comment] {
        &self.inner[..self.inner.partition_point(|comment| comment.span.end <= pos)]
    }

    /// Position-based variant of [`Self::comments_after`].
    fn all_comments_after(&self, pos: u32) -> &'a [Comment] {
        &self.inner[self.inner.partition_point(|comment| comment.span.end <= pos)..]
    }

    /// The first comment that starts at or after `pos`.
    pub(crate) fn first_comment_after(&self, pos: u32) -> Option<&'a Comment> {
        self.inner.get(self.inner.partition_point(|comment| comment.span.start < pos))
    }

    /// Position-based variant of [`Self::has_comment_in_range`].
    pub fn has_any_comment_in_range(&self, start: u32, end: u32) -> bool {
        self.all_comments_in_range(start, end).next().is_some()
    }

    /// Whether a comment stands in front of the `=>` between two positions.
    pub fn has_comment_before_arrow(&self, start: u32, end: u32) -> bool {
        self.all_comments_in_range(start, end)
            .any(|comment| self.source_text.next_non_whitespace_byte_is(comment.span.end, b'='))
    }

    /// Position-based analog of [`Self::has_leading_own_line_comment`], over a range.
    pub fn has_own_line_comment_in_range(&self, start: u32, end: u32) -> bool {
        self.all_comments_in_range(start, end).any(Comment::followed_by_newline)
    }

    /// Whether the first non-whitespace byte after `pos` outside comments is `)`.
    pub(crate) fn is_followed_by_closing_paren(&self, pos: u32) -> bool {
        // Only a comment can hide the `)`, so anything but the start of one answers without touching the comments;
        // an operator that looks like it is settled by the comment spans below (no adjacent comment: `false`)
        match self.source_text.next_non_whitespace_byte(pos) {
            Some(b')') => return true,
            Some(b'/' | b'<' | b'-') => {}
            _ => return false,
        }
        self.comment_run_before_closing_paren(self.all_comments_after(pos), pos).is_some()
    }

    /// Position just past the first instance of `character` at or after `start`
    /// (a lexical byte scan, see the module doc);
    /// `character` must occur in the scanned range (guaranteed by grammar at the call sites).
    pub(crate) fn position_after_character(&self, start: u32, character: u8) -> u32 {
        let source_end = u32::try_from(self.source_text.as_str().len()).unwrap();
        for (from, to) in gap_segments(self.all_comments_after(start), start, source_end) {
            if let Some(offset) =
                self.source_text.bytes_range(from, to).iter().position(|&byte| byte == character)
            {
                return from + u32::try_from(offset).unwrap() + 1;
            }
        }
        unreachable!("the caller guarantees the character occurs outside a comment")
    }
}

// Classification of a single comment (no cursor involved)
impl Comments<'_> {
    /// Checks if a comment is a suppression comment (`oxfmt-ignore`).
    ///
    /// `prettier-ignore` is also supported for compatibility.
    pub fn is_suppression_comment(&self, comment: &Comment) -> bool {
        self.has_suppressions
            && is_suppression_marker(self.source_text.text_for(&comment.content_span()))
    }

    pub fn is_next_line_directive(&self, comment: &Comment) -> bool {
        let text = self.source_text.text_for(&comment.content_span());
        let text = text.trim_start_matches(['/', '*']).trim_start();
        [
            "@ts-ignore",
            "@ts-expect-error",
            "eslint-disable-next-line",
            "oxlint-disable-next-line",
            "biome-ignore",
            "deno-lint-ignore",
        ]
        .iter()
        .filter_map(|directive| text.strip_prefix(directive))
        .any(|rest| !rest.starts_with(|c: char| c == '-' || c.is_alphanumeric()))
    }

    pub fn next_line_directive_before(&self, start: u32, next_start: u32) -> Option<u32> {
        self.comments_in_range(start, next_start)
            .iter()
            .find(|comment| comment.is_line() && self.is_next_line_directive(comment))
            .map(|comment| comment.span.start)
    }

    /// Checks if a comment is a type cast comment containing `@type` or `@satisfies`.
    pub fn is_type_cast_comment(&self, comment: &Comment) -> bool {
        self.reads_type_casts && self.has_type_cast_tag(comment)
    }

    pub fn has_type_cast_tag(&self, comment: &Comment) -> bool {
        const TYPE_PATTERN: &[u8] = b"@type";
        const SATISFIES_PATTERN: &[u8] = b"@satisfies";

        /// Checks if a pattern matches at the given position.
        fn matches_pattern_at(bytes: &[u8], pos: usize, pattern: &[u8]) -> bool {
            bytes[pos..].starts_with(pattern)
                && bytes
                    .get(pos + pattern.len())
                    .is_some_and(|&byte| !byte.is_ascii_alphanumeric() && byte != b'_')
        }

        if self.starts_behind_nestled_type.binary_search(&comment.span.start).is_ok() {
            return true;
        }
        if !is_jsdoc_comment(comment) {
            return false;
        }

        let text = self.source_text.text_for(&comment.span);
        text.match_indices('@').any(|(i, _)| {
            matches_pattern_at(text.as_bytes(), i, TYPE_PATTERN)
                || matches_pattern_at(text.as_bytes(), i, SATISFIES_PATTERN)
        })
    }

    /// Checks if a comment forms the type cast pattern:
    /// a type cast comment immediately followed by an opening parenthesis.
    pub fn is_type_cast_comment_followed_by_paren(&self, comment: &Comment) -> bool {
        self.has_type_casts
            && comment.is_block()
            && self.source_text.next_non_whitespace_byte_is(comment.span.end, b'(')
            && self.is_type_cast_comment(comment)
            && !self.argument_openers.contains(&comment.span.start)
            && !self.follows_word_that_takes_parens(comment.span.start)
            && !self.call_parenthesis.is_some_and(|parenthesis| {
                comment.span.end <= parenthesis
                    && self.source_text.is_blank_between(comment.span.end, parenthesis, "")
            })
    }

    pub fn mark_argument_opener(&mut self, from: u32, to: u32) -> Option<u32> {
        if !self.has_type_casts {
            return None;
        }
        let mut cursor = from;
        let comment = self
            .all_comments_after(from)
            .iter()
            .take_while(|comment| {
                let same_gap = comment.span.end <= to
                    && !self.source_text.bytes_contain(cursor, comment.span.start, b'(');
                cursor = comment.span.end;
                same_gap
            })
            .last()
            .filter(|comment| self.is_type_cast_comment(comment))?;
        let inside =
            self.source_text[comment.span.end as usize..].trim_start().strip_prefix('(')?;
        if !inside.trim_start().starts_with('(') {
            self.argument_openers.insert(comment.span.start);
        }
        Some(comment.span.end)
    }

    /// Whether the code at `pos` starts with a type cast, in parentheses or not:
    /// `/** @type {T} */ (a).b`, `((/** @type {T} */ (a)).b)`
    pub fn starts_with_type_cast(&self, pos: u32) -> bool {
        if !self.has_type_casts || self.source_text.as_bytes().get(pos as usize) != Some(&b'(') {
            return false;
        }
        let next = self.inner.partition_point(|comment| comment.span.start < pos);
        let in_front = self.inner[..next]
            .last()
            .filter(|comment| self.source_text.is_blank_between(comment.span.end, pos, ""));
        if in_front.is_some_and(|comment| self.is_type_cast_comment_followed_by_paren(comment)) {
            return true;
        }
        let mut end = pos;
        self.inner[next..]
            .iter()
            .take_while(|comment| {
                let is_at_start = self.source_text.is_blank_between(end, comment.span.start, "(");
                end = comment.span.end;
                is_at_start
            })
            .any(|comment| self.is_type_cast_comment_followed_by_paren(comment))
    }

    /// See [`Self::comments_around_separator`].
    pub fn set_in_specifiers(&mut self, in_specifiers: bool) {
        self.in_specifiers = in_specifiers;
    }

    pub fn note_moved_to_front(&mut self, comment: &Comment) {
        self.moved_to_front = self.moved_to_front.or(Some(comment.span));
    }

    /// Notes that a type comment in front of the `(` of a call is no type cast: `f(a) /** @type {T} */ (b)`.
    /// The text alone does not tell, as `if (a) /** @type {T} */ (b).c = d` looks the same.
    pub fn mark_call_parenthesis(&mut self, callee_end: u32) {
        if self.has_type_casts {
            let parenthesis = self.position_after_character(callee_end, b'(') - 1;
            let is_behind_type_comment = self
                .all_comments_in_range(callee_end, parenthesis)
                .any(|comment| self.is_type_cast_comment(comment));
            if is_behind_type_comment {
                self.call_parenthesis = Some(parenthesis);
            }
        }
    }

    /// Whether the `(` behind a comment at `pos` belongs to the word in front of it
    /// (`if /* c */ (a)`, `f /* c */ (a)`) and so opens no expression.
    fn follows_word_that_takes_parens(&self, pos: u32) -> bool {
        // Not over a line break, where a semicolon can be missing: `let a⏎ /* c */ (b).c = d`
        let trimmed = |end| self.source_text.slice_range(0, end).trim_end_matches([' ', '\t']);
        let mut before = trimmed(pos);
        if before
            .ends_with(|c: char| c.is_ascii() && !c.is_ascii_alphanumeric() && !"_$/".contains(c))
        {
            return false;
        }
        for comment in self.all_comments_before(pos).iter().rev() {
            if comment.span.end as usize != before.len() {
                break;
            }
            before = trimmed(comment.span.start);
        }
        let word_start = before
            .rfind(|c: char| !oxc_syntax::identifier::is_identifier_part(c))
            .map_or(0, |at| at + before[at..].chars().next().map_or(1, char::len_utf8));
        let word = &before[word_start..];
        let in_front = &before[..word_start];
        let is_member = in_front.ends_with('.') && !in_front.ends_with("...");
        !word.is_empty()
            && (is_member
                || !matches!(
                    word,
                    "await"
                        | "case"
                        | "default"
                        | "delete"
                        | "do"
                        | "else"
                        | "extends"
                        | "in"
                        | "instanceof"
                        | "new"
                        | "of"
                        | "return"
                        | "throw"
                        | "typeof"
                        | "void"
                        | "yield"
                ))
    }
}

// Type cast printing state (cursor-based), see `utils/typecast.rs`
impl Comments<'_> {
    /// Marks the given span as a type cast node.
    pub fn mark_as_type_cast_node(&mut self, node: &impl GetSpan) {
        self.type_cast_node_span = node.span();
        self.last_handled_type_cast_comment = self.printed_count;
    }

    /// Checks if the most recently printed type cast comment has been handled.
    pub fn is_handled_type_cast_comment(&self) -> bool {
        self.printed_count == self.last_handled_type_cast_comment
    }

    /// Checks if the node is the one currently being formatted as a cast target
    /// (the read side of [`Comments::mark_as_type_cast_node`];
    /// not the source-based classification, see `classify_type_cast`).
    #[inline]
    pub fn is_marked_as_type_cast_node(&self, node: &impl GetSpan) -> bool {
        self.type_cast_node_span == node.span()
    }
}

// View-neutral scans over a comment slice the caller picked (cursor-based or position-based)
impl<'a> Comments<'a> {
    /// The non-empty run of comments after `pos` ([`Self::comment_run_after`])
    /// when the next non-whitespace byte after it is `)`.
    fn comment_run_before_closing_paren(
        &self,
        comments: &'a [Comment],
        pos: u32,
    ) -> Option<&'a [Comment]> {
        let run = self.comment_run_after(comments, pos);
        let end = run.last()?.span.end;
        self.source_text.next_non_whitespace_byte_is(end, b')').then_some(run)
    }

    /// The comments after `pos` still on its line, up to the one ending it (a prefix of `comments`, or empty)
    fn end_of_line_run(&self, comments: &'a [Comment], mut pos: u32) -> &'a [Comment] {
        for (index, comment) in comments.iter().enumerate() {
            if self.source_text.all_bytes_match(pos, comment.span.start, is_end_of_line_gap_byte) {
                if comment.is_line() || comment.followed_by_newline() {
                    return &comments[..=index];
                }
                pos = comment.span.end;
            } else {
                break;
            }
        }
        &[]
    }

    /// Splits `comments` where code or a line break stands between two of them.
    pub(crate) fn runs(&self, comments: &'a [Comment]) -> impl Iterator<Item = &'a [Comment]> {
        comments.chunk_by(|comment, next| {
            !comment.followed_by_newline()
                && self.source_text.is_blank_between(comment.span.end, next.span.start, "")
        })
    }

    /// The run of comments after `pos` separated only by whitespace (a prefix of `comments`).
    fn comment_run_after(&self, comments: &'a [Comment], pos: u32) -> &'a [Comment] {
        let mut cursor = pos;
        let mut count = 0;
        for comment in comments {
            if comment.span.start < cursor
                || !holds_only_space(self.source_text, cursor, comment.span.start, b"")
            {
                break;
            }
            count += 1;
            cursor = comment.span.end;
        }
        &comments[..count]
    }
}

fn holds_only_space(source: SourceText<'_>, start: u32, end: u32, others: &[u8]) -> bool {
    let is_expected = |byte: u8| is_space(byte) || others.contains(&byte);
    match source.bytes_range(start, end).iter().find(|&&byte| !is_expected(byte)) {
        None => true,
        Some(byte) if byte.is_ascii() => false,
        Some(_) => source.slice_range(start, end).chars().all(|c| {
            u8::try_from(c).is_ok_and(|byte| byte.is_ascii() && is_expected(byte))
                || c.is_whitespace() && c != '\u{85}'
                || c == '\u{feff}'
        }),
    }
}

fn is_space(byte: u8) -> bool {
    byte.is_ascii_whitespace() || byte == b'\x0b'
}

/// The bytes that may sit between a node's end and a comment still on its line
/// (`a = // c`, `key: // c`, `x, // c`).
fn is_end_of_line_gap_byte(byte: u8) -> bool {
    matches!(byte, b'\t' | b' ' | b'=' | b':' | b',')
}

/// Byte segments between `start` and `bound` lying outside the given comment spans:
/// one `(gap_start, gap_end)` pair per gap, ending with the tail segment up to `bound`.
/// The caller picks the view (cursor-based or position-based).
pub fn gap_segments<'c>(
    comments: impl IntoIterator<Item = &'c Comment> + 'c,
    start: u32,
    bound: u32,
) -> impl Iterator<Item = (u32, u32)> + 'c {
    let mut pos = start;
    comments
        .into_iter()
        .map(|comment| comment.span)
        .chain(std::iter::once(Span::empty(bound)))
        .filter_map(move |span| {
            // A comment ending exactly at `pos` lies before the range
            if span.start < pos {
                return None;
            }
            let segment = (pos, span.start);
            pos = span.end;
            Some(segment)
        })
}
