use std::borrow::Cow;
use std::fmt::Write as _;
use std::io::{IsTerminal, Write};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Style {
    pub(crate) color: bool,
}

impl Style {
    pub(crate) fn detect(stream_is_terminal: bool) -> Self {
        let forced =
            crate::variables::is_on("FORCE_COLOR") || crate::variables::is_on("CLICOLOR_FORCE");
        let disabled = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        Self {
            color: !disabled && (forced || stream_is_terminal && reads_codes()),
        }
    }

    pub(crate) fn stdout() -> Self {
        Self::detect(std::io::stdout().is_terminal())
    }

    pub(crate) fn paint(self, code: &str, text: &str) -> String {
        if self.color {
            format!("\u{1b}[{code}m{text}\u{1b}[0m")
        } else {
            text.to_owned()
        }
    }

    pub(crate) fn red(self, text: &str) -> String {
        self.paint("31", text)
    }
    pub(crate) fn green(self, text: &str) -> String {
        self.paint("32", text)
    }
    pub(crate) fn yellow(self, text: &str) -> String {
        self.paint("33", text)
    }
    pub(crate) fn passed(self, skipped: bool) -> String {
        if skipped {
            self.yellow("⊘")
        } else {
            self.green("✓")
        }
    }
    pub(crate) fn cyan(self, text: &str) -> String {
        self.paint("36", text)
    }
    pub(crate) fn dim(self, text: &str) -> String {
        self.paint("2", text)
    }
    pub(crate) fn dimmed(self, text: Cow<'_, str>) -> Cow<'_, str> {
        if self.color {
            Cow::Owned(self.dim(&text))
        } else {
            text
        }
    }
    pub(crate) fn bold(self, text: &str) -> String {
        self.paint("1", text)
    }
    pub(crate) fn underline(self, text: &str) -> String {
        self.paint("4", text)
    }
}

pub(crate) fn visible(text: &str) -> Cow<'_, str> {
    escaped(text, b'\t')
}

pub(crate) fn visible_lines(text: &str) -> Cow<'_, str> {
    escaped(text, b'\n')
}

const PAINTS: [&str; 8] = [
    "\u{1b}[0m",
    "\u{1b}[1m",
    "\u{1b}[2m",
    "\u{1b}[4m",
    "\u{1b}[31m",
    "\u{1b}[32m",
    "\u{1b}[33m",
    "\u{1b}[36m",
];

pub(crate) fn visible_but_painted(text: &str) -> String {
    visible_but(text, |code| {
        let paint = PAINTS.iter().find(|paint| code.starts_with(**paint));
        paint.map(|paint| paint.len())
    })
}

pub(crate) fn visible_but_colored(text: &str) -> String {
    visible_but(text, |code| {
        let numbers = code.strip_prefix("\u{1b}[")?;
        let end = numbers.find(|c: char| !c.is_ascii_digit() && c != ';')?;
        let is_color = numbers.get(end..)?.starts_with('m');
        is_color.then(|| code.len() - numbers.len() + end + 1)
    })
}

fn visible_but(text: &str, kept: impl Fn(&str) -> Option<usize>) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\u{1b}') {
        let (before, after) = rest.split_at(at);
        shown.push_str(&visible_lines(before));
        let code = kept(after);
        let (code_text, left) = after.split_at(code.unwrap_or(1));
        if code.is_some() {
            shown.push_str(code_text);
        } else {
            shown.push_str(&visible_lines(code_text));
        }
        rest = left;
    }
    shown.push_str(&visible_lines(rest));
    shown
}

fn paint_length(after: &str) -> Option<usize> {
    const LINK: &str = "\u{1b}]8;;";
    const END: &str = "\u{1b}\\";
    if let Some(link) = after.strip_prefix(LINK) {
        let address = link.get(..link.find(char::is_control)?)?;
        let is_known = address.is_empty()
            || ["https://", "http://"]
                .iter()
                .any(|start| address.starts_with(start));
        let is_whole = link.get(address.len()..)?.starts_with(END);
        return (is_known && is_whole).then_some(LINK.len() + address.len() + END.len());
    }
    let numbers = after.strip_prefix("\u{1b}[")?;
    let numbers = numbers.get(..numbers.find(|c: char| !c.is_ascii_digit() && c != ';')?)?;
    let end = "\u{1b}[".len() + numbers.len() + 1;
    let is_paint = after.get(..end)?.ends_with('m');
    let mut each = numbers.split(';');
    while let Some(number) = each.next() {
        match number.parse::<u8>().ok()? {
            38 if each.next() == Some("2") => _ = each.nth(2)?,
            0..=4 | 22..=24 | 30..=37 | 39 | 90..=97 => {}
            _ => return None,
        }
    }
    is_paint.then_some(end)
}

pub(crate) fn painted(text: &str) -> Cow<'_, str> {
    if has_plain_lines(text.as_bytes()) {
        return Cow::Borrowed(text);
    }
    let mut shown = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('\u{1b}') {
        let (before, after) = rest.split_at(at);
        shown.push_str(&visible_lines(before));
        let paint = paint_length(after);
        let (kept, left) = after.split_at(paint.unwrap_or(1));
        if paint.is_some() {
            shown.push_str(kept);
        } else {
            shown.push_str(&visible_lines(kept));
        }
        rest = left;
    }
    let rest = visible_lines(rest);
    if shown.is_empty() {
        return rest;
    }
    shown.push_str(&rest);
    Cow::Owned(shown)
}

pub(crate) fn painted_or_patch(text: &str) -> Cow<'_, str> {
    if text.starts_with("--- ") {
        exact_in_a_pipe(text)
    } else {
        painted(text)
    }
}

pub(crate) fn exact_in_a_pipe(text: &str) -> Cow<'_, str> {
    if std::io::stdout().is_terminal() {
        painted(text)
    } else {
        Cow::Borrowed(text)
    }
}

pub(crate) struct Painted<W>(pub(crate) W);

impl<W: Write> Write for Painted<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let text = String::from_utf8_lossy(bytes);
        self.0.write_all(painted(&text).as_bytes())?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

const fn marks(word: [u8; 8]) -> u64 {
    const EACH: u64 = u64::from_ne_bytes([1; 8]);
    let word = u64::from_ne_bytes(word);
    let is_delete_or_more = word | word.wrapping_add(EACH);
    let is_low = !word.wrapping_add(EACH * 0x60);
    (is_delete_or_more | is_low) & (EACH * 0x80)
}

fn is_plain(bytes: &[u8]) -> bool {
    let Some(last) = bytes.last_chunk() else {
        return bytes.iter().all(|byte| (b' '..0x7F).contains(byte));
    };
    let (words, _) = bytes.as_chunks();
    let all = words
        .iter()
        .fold(marks(*last), |all, word| all | marks(*word));
    all == 0
}

fn has_plain_lines(bytes: &[u8]) -> bool {
    let is_marked = |byte: &u8| (*byte < b' ' && *byte != b'\n') || *byte >= 0x7F;
    let (blocks, rest) = bytes.as_chunks::<64>();
    blocks
        .iter()
        .all(|block| !block.iter().fold(false, |any, byte| any | is_marked(byte)))
        && !rest.iter().any(is_marked)
}

fn escaped(text: &str, kept: u8) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    if is_plain(bytes) || kept == b'\n' && has_plain_lines(bytes) {
        return Cow::Borrowed(text);
    }
    let ends_a_line =
        |at: usize| kept == b'\n' && text.get(at..).is_some_and(|rest| rest.starts_with("\r\n"));
    let is_hidden = |(at, c): (usize, char)| {
        c.is_control() && c != '\t' && c != char::from(kept) && !(c == '\r' && ends_a_line(at))
    };
    if !text.char_indices().any(is_hidden) {
        return Cow::Borrowed(text);
    }
    let mut shown = String::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        if is_hidden((at, c)) {
            _ = write!(shown, "\\x{:02X}", u32::from(c));
        } else {
            shown.push(c);
        }
    }
    Cow::Owned(shown)
}

#[expect(
    clippy::integer_division,
    reason = "truncating to whole display units is intended"
)]
pub(crate) fn duration(d: std::time::Duration) -> String {
    let micros = d.as_micros();
    if micros < 1_000 {
        format!("{micros}µs")
    } else if micros < 1_000_000 {
        format!("{}ms", micros / 1_000)
    } else {
        let millis = d.as_millis();
        format!("{}.{:02}s", millis / 1_000, (millis % 1_000) / 10)
    }
}

#[expect(clippy::integer_division, reason = "rough capacity estimate")]
pub(crate) fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub(crate) fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("{n} {word}")
    } else {
        format!("{} {word}s", thousands(n))
    }
}

pub(crate) fn timing(style: Style, label: &str, elapsed: std::time::Duration) -> String {
    style.dim(&format!("{label} in")) + " " + &style.bold(&style.cyan(&duration(elapsed)))
}

pub(crate) fn reads_codes() -> bool {
    std::env::var_os("TERM").is_none_or(|terminal| terminal != "dumb")
}

pub(crate) fn in_ci() -> bool {
    crate::variables::is_on("CI") || crate::variables::is_on("GITHUB_ACTIONS")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{duration, thousands};

    #[test]
    fn the_line_ends_of_windows_are_no_hidden_characters() {
        for (text, shown) in [
            ("a\r\nb\r\n", "a\r\nb\r\n"),
            ("\r\n", "\r\n"),
            ("a\rb\r\n", "a\\x0Db\r\n"),
            ("a\r\r\n", "a\\x0D\r\n"),
            ("a\n\r", "a\n\\x0D"),
        ] {
            assert_eq!(super::visible_lines(text), shown, "{text:?}");
        }
        assert_eq!(super::visible("a\r\nb"), "a\\x0D\\x0Ab");
    }

    #[test]
    fn only_the_colors_of_a_tool_pass() {
        for (text, shown) in [
            (
                "\u{1b}[1m\u{1b}[94ma\u{1b}[0m\r\n",
                "\u{1b}[1m\u{1b}[94ma\u{1b}[0m\r\n",
            ),
            ("\u{1b}[38;5;9ma\u{1b}[2J", "\u{1b}[38;5;9ma\\x1B[2J"),
            ("\u{1b}]0;t\u{7}\u{1b}[", "\\x1B]0;t\\x07\\x1B["),
        ] {
            assert_eq!(super::visible_but_colored(text), shown, "{text:?}");
        }
    }

    #[test]
    fn every_control_character_is_shown_wherever_it_stands() {
        for c in (0..0x200).filter_map(char::from_u32) {
            for before in 0..9 {
                let text = format!("{}{c}é", "a".repeat(before));
                let is_shown = c.is_control() && c != '\t';
                assert_eq!(super::visible(&text).contains(c), !is_shown, "{text:?}");
                let is_shown = is_shown && c != '\n';
                assert_eq!(
                    super::visible_lines(&text).contains(c),
                    !is_shown,
                    "{text:?}"
                );
                let ascii = "a".repeat(before) + &c.to_string();
                assert_eq!(
                    super::visible(&ascii).contains(c),
                    !(c.is_control() && c != '\t')
                );
            }
        }
    }

    #[test]
    fn a_control_character_is_shown_beside_line_breaks_wherever_it_stands() {
        for c in (0..0x200).filter_map(char::from_u32) {
            for before in 0..17 {
                for breaks in ["\n", "\n\n", "\na\n"] {
                    let text = format!("{}{breaks}{c}{breaks}aaaaaaaa\n", "a".repeat(before));
                    let is_hidden = c.is_control() && c != '\t' && c != '\n';
                    let hidden = format!("\\x{:02X}", u32::from(c));
                    let is_line_end = c == '\r';
                    let shown = super::visible_lines(&text);
                    let is_shown = shown.contains(&hidden);
                    assert_eq!(is_shown, is_hidden && !is_line_end, "{text:?}");
                    assert_eq!(shown == text, !is_shown, "{text:?}");
                }
            }
        }
    }

    #[test]
    fn formats_numbers_and_durations() {
        assert_eq!(thousands(1_234_567), "1,234,567", "thousands");
        assert_eq!(thousands(12), "12", "small");
        assert_eq!(duration(Duration::from_micros(420)), "420µs", "micros");
        assert_eq!(duration(Duration::from_millis(38)), "38ms", "millis");
        assert_eq!(duration(Duration::from_millis(2310)), "2.31s", "seconds");
    }
}
