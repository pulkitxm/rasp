use unicode_segmentation::UnicodeSegmentation;

use super::config::Indent;

pub fn character_count(text: &str) -> usize {
    if text.is_ascii() {
        text.len() - text.matches("\r\n").count()
    } else {
        text.graphemes(true).count()
    }
}

pub fn dropping_first_characters(text: &str, count: usize) -> &str {
    text.grapheme_indices(true)
        .nth(count)
        .map_or("", |(index, _)| &text[index..])
}

pub fn dropping_last_characters(text: &str, count: usize) -> &str {
    if count == 0 {
        return text;
    }
    text.grapheme_indices(true)
        .rev()
        .nth(count - 1)
        .map_or("", |(index, _)| &text[..index])
}

pub fn split_newline_characters(text: &str) -> impl Iterator<Item = &str> {
    let mut previous = ' ';
    text.split(move |c| {
        let is_newline = c == '\n' && previous != '\r';
        previous = c;
        is_newline
    })
}

pub fn write_indentation(indent: &[Indent], out: &mut String) {
    for unit in indent {
        write_indent(*unit, out);
    }
}

pub fn write_indent(indent: Indent, out: &mut String) {
    let character = match indent {
        Indent::Tabs(_) => '\t',
        Indent::Spaces(_) => ' ',
    };
    out.extend(std::iter::repeat_n(character, indent.count()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_grapheme_clusters() {
        assert_eq!(character_count("abc"), 3);
        assert_eq!(character_count("a\r\nb"), 3);
        assert_eq!(character_count("e\u{301}\u{65e5}"), 2);
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        assert_eq!(character_count(family), 1);
    }

    #[test]
    fn drops_whole_characters() {
        assert_eq!(dropping_first_characters("// a", 2), " a");
        assert_eq!(dropping_first_characters("//", 2), "");
        assert_eq!(dropping_first_characters("a\r\nb", 2), "b");
        assert_eq!(dropping_last_characters("a */", 2), "a ");
        assert_eq!(dropping_last_characters("*/", 2), "");
    }

    #[test]
    fn keeps_carriage_returns_with_their_line_feed() {
        let lines: Vec<_> = split_newline_characters("a\nb\r\nc\n").collect();
        assert_eq!(lines, ["a", "b\r\nc", ""]);
    }
}
