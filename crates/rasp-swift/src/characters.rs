use unicode_segmentation::UnicodeSegmentation;

const VIRAMAS: [char; 6] = [
    '\u{94d}', '\u{9cd}', '\u{acd}', '\u{b4d}', '\u{c4d}', '\u{d4d}',
];
const CONSONANT: char = '\u{915}';

pub fn characters(text: &str) -> impl DoubleEndedIterator<Item = &str> {
    text.graphemes(true)
        .flat_map(|cluster| split_conjuncts(cluster).into_iter())
}

fn split_conjuncts(cluster: &str) -> Vec<&str> {
    let mut parts = Vec::with_capacity(1);
    let mut rest = cluster;
    let mut start = 0;
    let mut follows_mark = false;
    let mut follows_consonant = false;
    let mut follows_virama = false;
    for (index, character) in cluster.char_indices() {
        let is_consonant =
            is_one_cluster(&[VIRAMAS[0], character]) && !is_one_cluster(&['a', character]);
        if is_consonant {
            if follows_mark
                && !(follows_consonant && follows_virama)
                && let Some((part, after)) = rest.split_at_checked(index - start)
            {
                parts.push(part);
                rest = after;
                start = index;
            }
            follows_consonant = true;
            follows_virama = false;
        } else {
            follows_consonant &= is_one_cluster(&[VIRAMAS[0], character, CONSONANT]);
            follows_virama |= VIRAMAS.contains(&character);
        }
        follows_mark = is_one_cluster(&['a', character]);
    }
    parts.push(rest);
    parts
}

fn is_one_cluster(characters: &[char]) -> bool {
    !characters
        .iter()
        .any(|character| *character < '\u{300}' && *character != 'a')
        && String::from_iter(characters).graphemes(true).count() == 1
}

pub fn split_first_character(text: &str) -> Option<(char, &str)> {
    let mut characters = text.chars();
    Some((characters.next()?, characters.as_str()))
}

pub fn character_count(text: &str) -> usize {
    if text.is_ascii() {
        let pairs = text.as_bytes().windows(2);
        text.len() - pairs.filter(|pair| pair == b"\r\n").count()
    } else {
        characters(text).count()
    }
}

pub fn dropping_first_characters(text: &str, count: usize) -> &str {
    let mut checked = text.bytes().take(count + 1);
    if checked.all(|byte| byte.is_ascii() && byte != b'\r') {
        return text.get(count..).unwrap_or_default();
    }
    text.get(characters(text).take(count).map(str::len).sum()..)
        .unwrap_or(text)
}

pub fn dropping_last_characters(text: &str, count: usize) -> &str {
    let dropped: usize = characters(text).rev().take(count).map(str::len).sum();
    text.get(..text.len() - dropped).unwrap_or(text)
}

pub fn split_newline_characters(text: &str) -> impl Iterator<Item = &str> {
    let mut previous = ' ';
    text.split(move |c| {
        let is_newline = c == '\n' && previous != '\r';
        previous = c;
        is_newline
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conjuncts_need_a_consonant_and_one_of_six_viramas() {
        for (text, lengths) in [
            ("\u{94d}\u{b15}", vec![1, 1]),
            ("\u{915}\u{94d}\u{937}", vec![3]),
            ("\u{915}\u{93c}\u{94d}\u{937}\u{94d}", vec![5]),
            ("\u{1780}\u{94d}\u{a95}", vec![3]),
            ("\u{1780}\u{1039}\u{1000}", vec![2, 1]),
            ("\u{94d}\u{1f3fb}\u{937}", vec![2, 1]),
            ("\u{915}\u{93e}\u{94d}\u{937}", vec![3, 1]),
            ("\u{1f468}\u{200d}\u{1f469}", vec![3]),
        ] {
            let found: Vec<_> = characters(text).map(|part| part.chars().count()).collect();
            assert_eq!(found, lengths, "{text:?}");
        }
    }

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
