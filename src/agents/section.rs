const START: &str = "<!-- rasp:ci:start -->";
const END: &str = "<!-- rasp:ci:end -->";

const TEXT: &str = "<!-- rasp:ci:start -->

## Local CI

Run `rasp ci` before every commit, push and release. It runs this project's CI on this machine. Tasks that passed on the same files come from a cache, so a second run is quick.

When it fails:

1. Read the output of the failed task and fix the cause.
2. Run `rasp ci --job <task>` until that task passes.
3. Run `rasp ci` again before you go on.

Do not commit or push while it fails, do not skip it, and do not weaken a check to make it pass. If the failure has nothing to do with your change, say so and show the output.

<!-- rasp:ci:end -->";

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Removed {
    Nothing,
    Changed,
    Text(String),
}

pub(super) fn is_in(text: &str) -> bool {
    text.contains(START)
}

pub(super) fn add(text: &str) -> Option<String> {
    if is_in(text) {
        return None;
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let section = TEXT.replace('\n', newline);
    let is_empty = text.trim_start_matches('\u{feff}').trim().is_empty();
    Some(if is_empty {
        format!("{text}{section}{newline}")
    } else if text.ends_with('\n') {
        format!("{text}{newline}{section}{newline}")
    } else {
        format!("{text}{newline}{newline}{section}")
    })
}

pub(super) fn remove(text: &str) -> Removed {
    let Some((before, rest)) = text.split_once(START) else {
        return Removed::Nothing;
    };
    let Some((inside, after)) = rest.split_once(END) else {
        return Removed::Changed;
    };
    let ours = TEXT
        .strip_prefix(START)
        .and_then(|text| text.strip_suffix(END))
        .unwrap_or_default();
    if !inside.split_whitespace().eq(ours.split_whitespace()) {
        return Removed::Changed;
    }
    let less_a_line = |text| {
        str::strip_suffix(text, "\r\n")
            .or_else(|| text.strip_suffix('\n'))
            .unwrap_or(text)
    };
    let before = if after.is_empty() {
        less_a_line(less_a_line(before))
    } else {
        less_a_line(before)
    };
    let after = after
        .strip_prefix("\r\n")
        .or_else(|| after.strip_prefix('\n'))
        .unwrap_or(after);
    Removed::Text(format!("{before}{after}"))
}

#[cfg(test)]
mod tests {
    use super::{Removed, add, remove};

    #[test]
    fn a_section_leaves_no_trace() {
        for text in [
            "# Notes\n",
            "# Notes",
            "# Notes\r\n\r\ntext\r\n",
            "# Notes\r\ntext",
            "\u{feff}# Notes\n",
            "# Notes\n\n\n",
            "",
            "Prix d\u{e9}j\u{e0} vu \u{1f980}",
        ] {
            let added = add(text).unwrap();
            assert!(added.starts_with(text), "{text:?}");
            assert_eq!(add(&added), None, "{text:?} twice");
            assert_eq!(remove(&added), Removed::Text(text.to_owned()), "{text:?}");
            let stray = added.replace("\r\n", "").contains('\n');
            assert_eq!(stray, !text.contains("\r\n"), "{text:?} line endings");
        }
    }

    #[test]
    fn text_around_a_section_stays() {
        let added = add("# Notes\n").unwrap() + "\n## More\n";
        assert_eq!(
            remove(&added),
            Removed::Text("# Notes\n\n## More\n".to_owned())
        );
    }

    #[test]
    fn a_section_someone_changed_is_kept() {
        let added = add("# Notes\n").unwrap();
        let changed = added.replace(
            "Run `rasp ci` before",
            "Run `rasp ci --affected main` before",
        );
        assert_eq!(remove(&changed), Removed::Changed, "changed");
        let open = added.replace("<!-- rasp:ci:end -->", "");
        assert_eq!(remove(&open), Removed::Changed, "no end");
        assert_eq!(remove("# Notes\n"), Removed::Nothing, "none");
    }
}
