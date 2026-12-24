#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Open(usize),
    Close(usize),
    Colons,
    Alert,
}

#[derive(Clone, Copy, Debug)]
pub struct Line<'s> {
    pub prefix: &'s str,
    pub marker: Option<(Marker, &'s str)>,
}

fn marker(line: &str, is_first: bool) -> Option<(Marker, &str)> {
    if let Some(rest) = line.strip_prefix("[!") {
        let (word, after) = rest.split_once(']')?;
        let is_alert = is_first
            && word.starts_with(|c: char| c.is_ascii_alphabetic())
            && !after.starts_with(['(', '[']);
        return is_alert.then_some((Marker::Alert, word));
    }
    let after = line.trim_start_matches(':');
    let size = line.len() - after.len();
    if size < 3 {
        return None;
    }
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_');
    let name = after.split(|c| !is_name(c)).next().unwrap_or_default();
    let kind = if after.trim().is_empty() {
        Marker::Close(size)
    } else if name.starts_with(char::is_alphabetic) {
        Marker::Open(size)
    } else {
        Marker::Colons
    };
    Some((kind, name))
}

pub fn lines(block: &str) -> impl Iterator<Item = Line<'_>> {
    block.lines().enumerate().map(|(index, line)| {
        let content = line.trim_start_matches([' ', '\t', '>']);
        Line {
            prefix: line.strip_suffix(content).unwrap_or_default(),
            marker: marker(content, index == 0),
        }
    })
}
