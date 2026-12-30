use crate::Source;
use crate::found::Found;
use crate::tree::offset;

pub(super) fn syntax(source: &Source<'_>, found: &mut Found) {
    if let Some(error) = source.error.filter(|_| !source.is_unsupported()) {
        let at = offset(error.pos());
        found.add(
            1073,
            (at, at),
            "this command cannot be read, so the script was not checked further",
        );
        found.add(1072, (at, at), error.text());
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_script_that_cannot_be_read_is_reported() {
        assert_eq!(places(1072, "bash", "if true; then"), ["1:10-1:10"]);
        assert_eq!(
            places(1072, "bash", "# shellcheck disable=SC1072\nif true; then"),
            [""; 0]
        );
    }
}
