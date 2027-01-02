use std::sync::LazyLock;

use regex::Regex;

pub(crate) static UNUSED_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^_(?:_*|(?s:.)*[^_])$").unwrap());

#[cfg(test)]
mod tests {
    use ruff_linter::settings::DUMMY_VARIABLE_RGX;

    #[test]
    fn reads_every_name_like_the_default_pattern() {
        const PARTS: [&str; 7] = ["", "_", "__", "a", "B1", "ü", "名"];
        for first in PARTS {
            for second in PARTS {
                for third in PARTS {
                    for last in PARTS {
                        let name = [first, second, third, last].concat();
                        assert_eq!(
                            super::UNUSED_NAME.is_match(&name),
                            DUMMY_VARIABLE_RGX.is_match(&name),
                            "{name}"
                        );
                    }
                }
            }
        }
    }
}
