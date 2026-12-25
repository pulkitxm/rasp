//! HTML5 named character references
//! (the CommonMark entity set: character-entities / the WHATWG list, semicolon-terminated forms only).
//! Sorted by name for binary search.

use std::cmp::Ordering;

const ENTITIES: &str = include_str!("entities.txt");

/// Replacement text for `&name;`, if `name` is a known entity.
pub fn lookup(name: &str) -> Option<String> {
    let mut left = ENTITIES;
    while !left.is_empty() {
        let middle = left.len() / 2;
        let start = left[..middle].rfind('\n').map_or(0, |at| at + 1);
        let end = left[start..].find('\n').map_or(left.len(), |at| start + at);
        let (known, codes) = left[start..end].split_once('=')?;
        match name.cmp(known) {
            Ordering::Equal => return codes.split(' ').map(character).collect(),
            Ordering::Less => left = &left[..start],
            Ordering::Greater => left = left.get(end + 1..)?,
        }
    }
    None
}

fn character(code: &str) -> Option<char> {
    char::from_u32(u32::from_str_radix(code, 16).ok()?)
}

#[cfg(test)]
mod tests {
    use super::{ENTITIES, lookup};

    #[test]
    fn every_entity_is_found() {
        let names = || ENTITIES.lines().filter_map(|line| Some(line.split_once('=')?.0));
        assert_eq!(names().count(), 2125);
        assert!(names().is_sorted());
        for name in names() {
            assert!(lookup(name).is_some_and(|text| !text.is_empty()), "{name}");
            assert_eq!(lookup(&format!("{name}0")), None, "{name}");
        }
        assert_eq!(lookup("NewLine").as_deref(), Some("\n"));
        assert_eq!(lookup("Tab").as_deref(), Some("\t"));
        assert_eq!(lookup("ngE").as_deref(), Some("\u{2267}\u{338}"));
        for unknown in ["", "A", "zzz", "amp "] {
            assert_eq!(lookup(unknown), None, "{unknown}");
        }
    }
}
