#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Piece<'a> {
    Word(&'a str),
    Text(&'a str),
    Sign(char),
}

pub(super) fn pieces(text: &str) -> Vec<Piece<'_>> {
    let is_word = |letter: char| letter.is_alphanumeric() || matches!(letter, '_' | '$');
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let length = if rest.starts_with("//") || first == '#' {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            rest.find("*/").map_or(rest.len(), |end| end + 2)
        } else if matches!(first, '"' | '\'' | '`') {
            let mut escaped = false;
            let end = rest.char_indices().skip(1).find(|(_, letter)| {
                let ends = *letter == first && !escaped;
                escaped = *letter == '\\' && !escaped;
                ends
            });
            let end = end.map_or(rest.len(), |(at, _)| at);
            let inside = rest.get(1..end).unwrap_or_default();
            if first != '`' || !inside.contains("${") {
                pieces.push(Piece::Text(inside));
            } else {
                pieces.push(Piece::Sign('`'));
            }
            (end + 1).min(rest.len())
        } else if is_word(first) {
            let end = rest.find(|letter| !is_word(letter)).unwrap_or(rest.len());
            pieces.push(Piece::Word(rest.get(..end).unwrap_or_default()));
            end
        } else {
            if !first.is_whitespace() {
                pieces.push(Piece::Sign(first));
            }
            first.len_utf8()
        };
        rest = rest.get(length..).unwrap_or_default();
    }
    pieces
}

pub(super) fn values<'a>(pieces: &[Piece<'a>], key: &str) -> Vec<&'a str> {
    pieces
        .windows(3)
        .filter_map(|three| match three {
            [
                Piece::Word(name) | Piece::Text(name),
                Piece::Sign(':' | '='),
                Piece::Text(value),
            ] if *name == key => Some(*value),
            _ => None,
        })
        .collect()
}

pub(super) fn lines(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|line| {
        let line = line.trim();
        if line.starts_with(['#', ';']) {
            return None;
        }
        let (key, value) = line.trim_start_matches("- ").split_once([':', '='])?;
        let value = value.split(" #").next().unwrap_or_default();
        Some((
            key.trim().trim_matches(['"', '\'']),
            value.trim().trim_matches(['"', '\'']),
        ))
    })
}
