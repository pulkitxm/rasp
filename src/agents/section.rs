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

For anything else that this project can do, such as its build or its tests, run `rasp run <name>`. It starts what the task needs first. `rasp tasks` lists the names.

To deploy, run `rasp deploy` and no other command, and only when you are asked to or the project's rules say so. `rasp deploy --list` shows what there is, `rasp deploy --dry-run` what would happen, and `rasp deploy --status` what is out. When it refuses, say why and do not work around it.

<!-- rasp:ci:end -->";

const ABOUT_TASKS: &str = "For anything else that this project can do, such as its build or its tests, run `rasp run <name>`. It starts what the task needs first. `rasp tasks` lists the names.

";

const ABOUT_DEPLOYMENTS: &str = "To deploy, run `rasp deploy` and no other command, and only when you are asked to or the project's rules say so. `rasp deploy --list` shows what there is, `rasp deploy --dry-run` what would happen, and `rasp deploy --status` what is out. When it refuses, say why and do not work around it.

";

fn older() -> [String; 2] {
    let before_tasks = TEXT.replace(ABOUT_TASKS, "");
    let before_deployments = before_tasks.replace(ABOUT_DEPLOYMENTS, "");
    [before_tasks, before_deployments]
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Removed {
    Nothing,
    Changed,
    Text(String),
}

pub(super) fn is_in(text: &str) -> bool {
    text.contains(START)
}

fn newer(text: &str) -> Option<String> {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let new = TEXT.replace('\n', newline);
    older()
        .map(|old| old.replace('\n', newline))
        .iter()
        .find(|old| text.contains(old.as_str()))
        .map(|old| text.replacen(old, &new, 1))
}

pub(super) fn add(text: &str) -> Option<String> {
    if is_in(text) {
        return newer(text);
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
    let is_ours = |ours: &str| {
        ours.strip_prefix(START)
            .and_then(|text| text.strip_suffix(END))
            .is_some_and(|ours| inside.split_whitespace().eq(ours.split_whitespace()))
    };
    if !is_ours(TEXT) && !older().iter().any(|old| is_ours(old)) {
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
    use super::{END, Removed, add, older, remove};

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
    fn a_section_from_before_is_replaced_or_removed() {
        for old in older() {
            for newline in ["\n", "\r\n"] {
                let old = format!("# Notes\n\n{old}\n").replace('\n', newline);
                let new = add(&old).unwrap();
                assert!(new.contains("`rasp deploy`"), "{new}");
                assert!(new.contains("`rasp run <name>`"), "{new}");
                assert_eq!(add(&new), None, "once");
                let removed = Removed::Text(format!("# Notes{newline}"));
                assert_eq!(remove(&old), removed, "old");
                assert_eq!(remove(&new), removed, "new");
                let changed = old.replace("before every commit", "now and then");
                assert_eq!(add(&changed), None, "a changed one is left alone");
            }
        }
    }

    #[test]
    fn the_first_section_had_no_word_about_tasks_and_deployments() {
        let [_, first] = older();
        assert!(
            first.ends_with(&format!("show the output.\n\n{END}")),
            "{first}"
        );
        assert!(
            !first.contains("rasp deploy") && !first.contains("rasp run"),
            "{first}"
        );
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
