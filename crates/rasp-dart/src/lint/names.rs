fn is_word(c: u8) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'?' | b'$')
}

pub(super) fn is_lower_camel_case(name: &str) -> bool {
    let bytes = name.as_bytes();
    if name == "_" || (bytes.len() == 1 && bytes[0].is_ascii_uppercase()) {
        return true;
    }
    let rest = name.trim_start_matches('_').as_bytes();
    let Some((&first, mut rest)) = rest.split_first() else {
        return false;
    };
    if !is_word(first) || first.is_ascii_digit() {
        return false;
    }
    loop {
        match rest {
            [] | [b'_'] => return true,
            [b'_', digit, after @ ..] if digit.is_ascii_digit() => rest = after,
            [c, after @ ..] if is_word(*c) || c.is_ascii_uppercase() => rest = after,
            _ => return false,
        }
    }
}

pub(super) fn is_upper_camel_case(name: &str) -> bool {
    let mut rest = name.trim_start_matches('_');
    loop {
        let after = rest.trim_start_matches('$');
        let tail = after.trim_start_matches('_');
        if after.len() == rest.len() || tail.len() == after.len() {
            break;
        }
        rest = tail;
    }
    let bytes = rest.as_bytes();
    bytes.split_first().is_some_and(|(first, rest)| {
        (first.is_ascii_uppercase() || matches!(first, b'$' | b'?'))
            && rest
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'$' | b'?'))
    })
}

pub(super) fn is_library_prefix(name: &str) -> bool {
    let name = name.strip_prefix('$').unwrap_or(name);
    let bytes = name.trim_start_matches('_').as_bytes();
    bytes.split_first().is_some_and(|(first, rest)| {
        first.is_ascii_lowercase()
            && rest
                .iter()
                .all(|&c| c == b'_' || c.is_ascii_lowercase() || c.is_ascii_digit())
    })
}

pub(super) fn is_just_underscores(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|c| c == b'_')
}

pub(super) fn is_file_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".dart").filter(|stem| !stem.is_empty()) else {
        return true;
    };
    let stem = stem.as_bytes();
    let has_inner_dot = stem.len() > 2 && stem[1..stem.len() - 1].contains(&b'.');
    has_inner_dot
        || (!stem[0].is_ascii_digit()
            && stem
                .iter()
                .all(|&c| c == b'_' || c.is_ascii_lowercase() || c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camel_case() {
        for name in [
            "a", "A", "_", "aB", "_aB", "a_1", "a1_2b", "a_", "$a", "x$", "fooBAR",
        ] {
            assert!(is_lower_camel_case(name), "{name}");
        }
        for name in ["AB", "Ab", "a_b", "__", "a__", "_1", "FOO", "a_B"] {
            assert!(!is_lower_camel_case(name), "{name}");
        }
        for name in ["A", "_A", "$A", "_$_A", "$_A", "ABc9", "$"] {
            assert!(is_upper_camel_case(name), "{name}");
        }
        for name in ["a", "_a", "A_b", "_", ""] {
            assert!(!is_upper_camel_case(name), "{name}");
        }
    }

    #[test]
    fn files_and_prefixes() {
        for name in ["a.dart", "a_1.dart", "a.G.dart", "x.txt", ".dart"] {
            assert!(is_file_name(name), "{name}");
        }
        for name in ["A.dart", "1a.dart", "a-b.dart"] {
            assert!(!is_file_name(name), "{name}");
        }
        assert!(is_library_prefix("$_a_b1"));
        assert!(!is_library_prefix("aB"));
        assert!(!is_library_prefix("_"));
    }
}
