use std::ops::Range;

use super::report::Edit;
use crate::code_content::{CodeContent, CodeToken, Kind, Reading, Strings, Unordered};
use crate::syntax::Raw;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Comments {
    InPlace,
    Respaced,
    Marks,
    Moving,
    Shuffled,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Policy {
    removes: &'static [&'static str],
    adds: &'static [&'static str],
    unordered: Unordered,
    comments: Comments,
}

const ANY: &str = "<any>";
const NAME: &str = "<name>";

const WHITESPACE: Policy = Policy {
    removes: &[],
    adds: &[],
    unordered: Unordered::Nothing,
    comments: Comments::InPlace,
};

const fn changes(removes: &'static [&'static str], adds: &'static [&'static str]) -> Policy {
    Policy {
        removes,
        adds,
        ..WHITESPACE
    }
}

const fn reorders_with(unordered: Unordered, comments: Comments) -> Policy {
    Policy {
        unordered,
        comments,
        ..WHITESPACE
    }
}

const fn rewrites_comments(comments: Comments) -> Policy {
    Policy {
        comments,
        ..WHITESPACE
    }
}

pub(super) fn policy(rule: &str) -> Policy {
    match rule {
        "async_without_await" => changes(&["async", "reasync"], &[]),
        "comma_inheritance" => changes(&["&"], &[","]),
        "comment_spacing" | "period_spacing" => rewrites_comments(Comments::Respaced),
        "mark" => rewrites_comments(Comments::Marks),
        "contrasted_opening_brace" | "opening_brace" | "statement_position" => {
            rewrites_comments(Comments::Moving)
        }
        "control_statement" => changes(&["(", ")"], &["(", ")"]),
        "direct_return" => Policy {
            comments: Comments::Moving,
            ..changes(&[ANY], &["return", "(", ")", "as", ANY])
        },
        "duplicate_imports" => changes(&[ANY], &[]),
        "empty_enum_arguments" => changes(&["(", ")", "_", ",", NAME, ":", "let", "var"], &[]),
        "empty_parentheses_with_trailing_closure" => changes(&["(", ")"], &[]),
        "explicit_init" => changes(&[".", "init"], &[]),
        "final_test_case" => changes(&["open", "class"], &["final", "public", "class"]),
        "implicit_optional_initialization" => changes(&["=", "nil"], &["=", "nil"]),
        "implicit_return" => changes(&["return"], &[]),
        "incompatible_concurrency_annotation" => changes(&[], &["@", "preconcurrency"]),
        "joined_default_parameter" => changes(&["separator", ":", "\""], &[]),
        "legacy_constant" => changes(&[NAME, "(", ")"], &[NAME, "."]),
        "legacy_constructor" => changes(&[NAME], &[NAME, ":"]),
        "legacy_swiftui_aspect_ratio" => changes(
            &[NAME, "(", ")", ":", ".", ","],
            &["scaledToFill", "scaledToFit", "(", ")"],
        ),
        "lower_acl_than_parent" => changes(&["public", "open", "package", "internal"], &["public"]),
        "legacy_cggeometry_functions" | "legacy_nsgeometry_functions" => changes(
            &[NAME, "(", ")", ",", "."],
            &[NAME, ".", "(", ")", ":", ",", "==", "!"],
        ),
        "modifier_order" => reorders_with(Unordered::Modifiers, Comments::Moving),
        "nimble_operator" => changes(
            &[
                ".", "to", "toNot", "notTo", "expect", "(", ")", ",", ":", NAME,
            ],
            &[
                "==", "!=", ">", ">=", "<", "<=", "===", "!==", "(", ")", "true", "false", "nil",
            ],
        ),
        "non_overridable_class_declaration" => {
            changes(&["class", "final"], &["static", "final", "class"])
        }
        "number_separator" => changes(&[NAME, ANY], &[ANY]),
        "optional_enum_case_matching" => changes(&["?", "(", ")"], &[]),
        "prefer_condition_list" => changes(&["&&", "(", ")"], &[",", "(", ")"]),
        "prefer_key_path" => changes(
            &["{", "}", "(", ")", "$0", ".", NAME, ":", "in"],
            &["\\", ".", "(", ")", NAME, ":"],
        ),
        "prefer_self_in_static_references" => changes(&[NAME, "<", ">", ",", "."], &["Self"]),
        "prefer_self_type_over_type_of_self" => changes(
            &["type", "(", "of", ":", "self", ")", "Swift", "."],
            &["Self"],
        ),
        "prefer_type_checking" => changes(&["as?", "as", "?", "!=", "nil"], &["is"]),
        "prefer_zero_over_explicit_init" => {
            changes(&["(", ")", ":", ",", NAME, ANY], &[".", "zero"])
        }
        "private_over_fileprivate" => changes(&["fileprivate"], &["private"]),
        "private_swiftui_state" => changes(
            &["fileprivate", "internal", "public", "(", "set", ")"],
            &["private"],
        ),
        "private_unit_test" => changes(&["private", "fileprivate"], &[]),
        "protocol_property_accessors_order" => {
            reorders_with(Unordered::Accessors, Comments::Moving)
        }
        "redundant_discardable_let" => changes(&["let"], &[]),
        "redundant_objc_attribute" => changes(&["@", "objc"], &[]),
        "redundant_self" => changes(&["self", ".", NAME], &[NAME]),
        "redundant_sendable" => changes(&["Sendable", ":", ",", "@", "unchecked"], &[]),
        "redundant_type_annotation" => changes(&[ANY], &[]),
        "redundant_void_return" => changes(&["->", "Void", "(", ")", "Swift", "."], &[]),
        "return_value_from_void_function" => changes(&["return"], &["return"]),
        "self_binding" => changes(&[NAME], &[NAME, "=", "self"]),
        "shorthand_optional_binding" => changes(&["=", "self", ".", NAME], &[]),
        "redundant_final" => changes(&["final"], &[]),
        "sorted_imports" => reorders_with(Unordered::Imports, Comments::Shuffled),
        "superfluous_else" => changes(&["else", "{", "}", ";"], &[]),
        "syntactic_sugar" => changes(
            &[
                "Optional",
                "Array",
                "Dictionary",
                "ImplicitlyUnwrappedOptional",
                "Swift",
                ".",
                "<",
                ">",
                ",",
                "(",
                ")",
            ],
            &["?", "!", "[", "]", ":", "(", ")"],
        ),
        "test_case_accessibility" => changes(&["fileprivate", "public", "internal"], &["private"]),
        "toggle_bool" => changes(&["=", "!", NAME, ".", "self"], &[".", "toggle", "(", ")"]),
        "trailing_comma" => changes(&[","], &[","]),
        "trailing_semicolon" => changes(&[";"], &[]),
        "unneeded_break_in_switch" => changes(&["break", ";"], &[]),
        "unneeded_escaping" => changes(&["@", "escaping"], &[]),
        "unneeded_override" | "unneeded_synthesized_initializer" => changes(&[ANY], &[]),
        "unneeded_parentheses_in_closure_argument" => changes(&["(", ")"], &[]),
        "unneeded_throws_rethrows" => changes(&["throws", "rethrows", "(", ")", NAME, "."], &[]),
        "untyped_error_in_catch" => changes(&["(", "let", "var", NAME, ")"], &[]),
        "unused_closure_parameter" => changes(&[NAME], &["_"]),
        "unused_control_flow_label" => changes(&[NAME, ":"], &[]),
        "unused_parameter" => changes(&[NAME], &["_"]),
        "void_return" => changes(&["(", ")"], &["Void"]),
        _ => WHITESPACE,
    }
}

impl Policy {
    pub(super) fn keeps_meaning(self, before: Raw<'_>, after: Raw<'_>, edits: &[Edit]) -> bool {
        let reading = Reading {
            strings: Strings::AsTokens,
            unordered: self.unordered,
        };
        let mut before = CodeContent::new(before, reading).tokens;
        let mut after = CodeContent::new(after, reading).tokens;
        if self.comments != Comments::InPlace {
            if !self.keeps_comments(&before, &after) {
                return false;
            }
            before.retain(|token| token.kind != Kind::Comment);
            after.retain(|token| token.kind != Kind::Comment);
        }
        if self.unordered != Unordered::Nothing {
            return before == after;
        }
        self.permits_changes(&before, &after, edits)
    }

    fn comment_text(self, tokens: &[CodeToken<'_>]) -> String {
        let mut lines: Vec<&str> = tokens
            .iter()
            .filter(|token| token.kind == Kind::Comment)
            .map(|token| token.text)
            .collect();
        if self.comments == Comments::Shuffled {
            lines.sort_unstable();
        }
        let characters = lines.into_iter().flat_map(str::chars);
        match self.comments {
            Comments::InPlace
            | Comments::Respaced
            | Comments::Marks
            | Comments::Moving
            | Comments::Shuffled => characters
                .filter(|character| !character.is_whitespace())
                .collect(),
        }
    }

    fn keeps_comments(self, before: &[CodeToken<'_>], after: &[CodeToken<'_>]) -> bool {
        if self.comments != Comments::Marks {
            return self.comment_text(before) == self.comment_text(after);
        }
        let letters = |tokens: &[CodeToken<'_>]| -> Vec<String> {
            tokens
                .iter()
                .filter(|token| token.kind == Kind::Comment)
                .map(|token| {
                    let letters = token.text.chars().filter(|c| c.is_alphanumeric());
                    letters.flat_map(char::to_lowercase).collect()
                })
                .collect()
        };
        let (before, after) = (letters(before), letters(after));
        before.len() == after.len()
            && before.iter().zip(&after).all(|(old, new)| {
                old == new
                    || old.strip_prefix("mark").is_some_and(|rest| {
                        let shorter = rest.chars().skip(1).collect::<String>();
                        new.strip_prefix("mark")
                            .is_some_and(|new| new == rest || new == shorter)
                    })
            })
    }

    fn permits_changes(
        self,
        before: &[CodeToken<'_>],
        after: &[CodeToken<'_>],
        edits: &[Edit],
    ) -> bool {
        let (mut read_before, mut read_after) = (0, 0);
        let mut follows_change = false;
        for (old, new) in changed_regions(before, after, edits) {
            let old = tokens_within(before, &old, read_before);
            let new = tokens_within(after, &new, read_after);
            let (Some(kept_before), Some(kept_after)) = (
                before.get(read_before..old.start),
                after.get(read_after..new.start),
            ) else {
                return false;
            };
            if !are_kept(kept_before, kept_after, follows_change) {
                return false;
            }
            read_before = old.end;
            read_after = new.end;
            let (Some(removed), Some(added)) = (before.get(old), after.get(new)) else {
                return false;
            };
            let Some(changed) = self.permits_hunk(removed, added) else {
                return false;
            };
            follows_change = changed;
        }
        match (before.get(read_before..), after.get(read_after..)) {
            (Some(kept_before), Some(kept_after)) => {
                are_kept(kept_before, kept_after, follows_change)
            }
            _ => false,
        }
    }

    fn permits_hunk(self, removed: &[CodeToken<'_>], added: &[CodeToken<'_>]) -> Option<bool> {
        if self.comment_text(removed) != self.comment_text(added) {
            return None;
        }
        let code = |tokens: &[CodeToken<'_>]| -> Vec<(String, Kind)> {
            tokens
                .iter()
                .filter(|token| token.kind != Kind::Comment)
                .map(|token| (token.text.to_owned(), token.kind))
                .collect()
        };
        let (removed, added) = difference(&code(removed), &code(added));
        let fits = |tokens: &[(String, Kind)], words: &[&str]| {
            tokens
                .iter()
                .all(|(text, kind)| is_one_of(text, *kind, words))
        };
        (fits(&removed, self.removes) && fits(&added, self.adds))
            .then_some(!removed.is_empty() || !added.is_empty())
    }
}

const LARGEST_COMPARED_AREA: usize = 4_000_000;

fn difference<T: PartialEq + Clone>(old: &[T], new: &[T]) -> (Vec<T>, Vec<T>) {
    if old.len().saturating_mul(new.len()) > LARGEST_COMPARED_AREA {
        return (old.to_vec(), new.to_vec());
    }
    let mut rows = vec![vec![0_u32; new.len() + 1]];
    for first in old.iter().rev() {
        let below = rows.last().map(Vec::as_slice).unwrap_or_default();
        let mut row = vec![0_u32; new.len() + 1];
        let mut right = 0;
        let diagonals = below.iter().skip(1).rev();
        let downs = below.iter().rev().skip(1);
        for (((slot, second), diagonal), down) in row
            .iter_mut()
            .rev()
            .skip(1)
            .zip(new.iter().rev())
            .zip(diagonals)
            .zip(downs)
        {
            right = if first == second {
                diagonal + 1
            } else {
                right.max(*down)
            };
            *slot = right;
        }
        rows.push(row);
    }
    let longest = |row: usize, column: usize| {
        rows.get(old.len() - row)
            .and_then(|row| row.get(column))
            .copied()
            .unwrap_or(0)
    };
    let (mut removed, mut added) = (Vec::new(), Vec::new());
    let (mut row, mut column) = (0, 0);
    loop {
        match (old.get(row), new.get(column)) {
            (Some(first), Some(second)) if first == second => {
                row += 1;
                column += 1;
            }
            (Some(first), Some(_)) if longest(row + 1, column) >= longest(row, column + 1) => {
                removed.push(first.clone());
                row += 1;
            }
            (Some(_) | None, Some(second)) => {
                added.push(second.clone());
                column += 1;
            }
            (Some(first), None) => {
                removed.push(first.clone());
                row += 1;
            }
            (None, None) => return (removed, added),
        }
    }
}

fn is_one_of(text: &str, kind: Kind, words: &[&str]) -> bool {
    if matches!(kind, Kind::String | Kind::Segment) {
        return false;
    }
    words.iter().any(|word| match *word {
        ANY => true,
        NAME => text
            .starts_with(|first: char| matches!(first, '_' | '`' | '$') || first.is_alphabetic()),
        word => word == text,
    })
}

fn are_kept(before: &[CodeToken<'_>], after: &[CodeToken<'_>], follows_change: bool) -> bool {
    let next = before.iter().position(|token| token.kind != Kind::Comment);
    before.len() == after.len()
        && before
            .iter()
            .zip(after)
            .enumerate()
            .all(|(index, (old, new))| {
                old.text == new.text
                    && old.kind == new.kind
                    && (old.starts_item == new.starts_item
                        || (Some(index) == next && follows_change))
            })
}

fn tokens_within(tokens: &[CodeToken<'_>], region: &Range<usize>, from: usize) -> Range<usize> {
    let start = tokens
        .partition_point(|token| token.start < region.start)
        .max(from);
    let count = tokens.get(start..).map_or(0, |rest| {
        rest.iter()
            .take_while(|token| token.end <= region.end)
            .count()
    });
    start..start + count
}

fn changed_regions(
    before: &[CodeToken<'_>],
    after: &[CodeToken<'_>],
    edits: &[Edit],
) -> Vec<(Range<usize>, Range<usize>)> {
    let mut regions: Vec<(Range<usize>, Range<usize>)> = Vec::with_capacity(edits.len());
    let (mut added, mut removed) = (0, 0);
    for edit in edits {
        let mut old = edit.start..edit.end;
        let start = (edit.start + added).saturating_sub(removed);
        let mut new = start..start + edit.text.len();
        added += edit.text.len();
        removed += edit.end - edit.start;
        loop {
            let (left, right) = overhang(before, &old);
            let (new_left, new_right) = overhang(after, &new);
            let (left, right) = (left.max(new_left), right.max(new_right));
            if let Some((previous_old, previous_new)) = regions.last()
                && previous_old.end > old.start.saturating_sub(left)
            {
                new = previous_new.start.min(new.start)..new.end;
                old = previous_old.start..old.end;
                _ = regions.pop();
                continue;
            }
            if left == 0 && right == 0 {
                break;
            }
            old = old.start.saturating_sub(left)..old.end + right;
            new = new.start.saturating_sub(left)..new.end + right;
        }
        regions.push((old, new));
    }
    regions
}

fn overhang(tokens: &[CodeToken<'_>], region: &Range<usize>) -> (usize, usize) {
    let first = tokens.partition_point(|token| token.end <= region.start);
    let overlapping = tokens
        .get(first..)
        .unwrap_or_default()
        .iter()
        .take_while(|token| token.start < region.end);
    let (mut left, mut right) = (0, 0);
    for token in overlapping {
        left = left.max(region.start.saturating_sub(token.start));
        right = right.max(token.end.saturating_sub(region.end));
    }
    (left, right)
}
