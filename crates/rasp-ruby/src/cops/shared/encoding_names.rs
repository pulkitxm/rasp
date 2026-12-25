static ENCODINGS: &str = include_str!("encoding_names.txt");

#[must_use]
pub fn find_encoding(name: &str) -> Option<&'static str> {
    ENCODINGS.lines().find(|names| {
        names
            .split(' ')
            .any(|known| known.eq_ignore_ascii_case(name))
    })
}
