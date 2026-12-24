#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Open(usize),
    Close(usize),
    Colons,
    Alert,
}

pub fn marker(line: &str, is_first: bool) -> Option<(Marker, &str)> {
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

pub fn holds_marker(block: &str) -> bool {
    block.lines().enumerate().any(|(index, line)| {
        marker(line.trim_start_matches([' ', '\t', '>']), index == 0).is_some()
    })
}
