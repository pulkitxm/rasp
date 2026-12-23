use super::{File, Violation};

pub(super) type Kind = (&'static str, u8);
pub(super) type Span = (u32, u32);

pub(super) fn report(
    file: &File<'_>,
    found: &mut Vec<Violation>,
    (rule, priority): Kind,
    (start, end): Span,
    message: impl Into<String>,
) {
    found.push(Violation {
        start: place(file, start),
        end: end_place(file, closed(file, end)),
        rule,
        priority,
        message: message.into(),
    });
}

fn closed(file: &File<'_>, end: u32) -> u32 {
    let is_closing = |at: u32| file.source.as_bytes().get(at as usize) == Some(&b'>');
    let ends_type = end.checked_sub(1).is_some_and(is_closing);
    let more = (end..end.saturating_add(2)).take_while(|at| ends_type && is_closing(*at));
    end + u32::try_from(more.count()).unwrap_or(0)
}

pub(super) fn place(file: &File<'_>, at: u32) -> (u32, u32) {
    column(file, file.line_index(at), at)
}

pub(super) fn end_place(file: &File<'_>, at: u32) -> (u32, u32) {
    let line = file.line_index(at);
    match line.checked_sub(1) {
        Some(previous) if file.line_start(line) == at as usize => column(file, previous, at),
        _ => column(file, line, at),
    }
}

fn column(file: &File<'_>, line: usize, at: u32) -> (u32, u32) {
    let start = file.line_start(line);
    let text = file.source.get(start..at as usize).unwrap_or_default();
    let units = if text.is_ascii() {
        text.len()
    } else {
        text.chars().map(char::len_utf16).sum()
    };
    let units = units - usize::from(text.ends_with("\r\n"));
    let number = |value: usize| u32::try_from(value + 1).unwrap_or(u32::MAX);
    (number(line), number(units))
}
