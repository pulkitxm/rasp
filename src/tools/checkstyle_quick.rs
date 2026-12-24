use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

pub(super) const GOOGLE_CHECKS: &str = "/google_checks.xml";

const TEXT_BLOCK: &[u8] = b"\"\"\"";

pub(super) struct Quick {
    pub(super) config: PathBuf,
    _dir: tempfile::TempDir,
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static COMMENT_FILTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<module name="SuppressWithPlainTextCommentFilter">.*?</module>"#)
        .expect("valid filter pattern")
});

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static STARTS_AT_A_TEXT_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"name="offCommentFormat"\s+value='[^'|()\[]*"""(?:[^'|()?*{][^'|()]*)?'"#)
        .expect("valid text block pattern")
});

impl Quick {
    pub(super) fn from_jar(jar: &Path) -> Option<Self> {
        let mut jar = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
        let entry = jar.by_name(GOOGLE_CHECKS.trim_start_matches('/')).ok()?;
        let quick = without_text_block_filters(&std::io::read_to_string(entry).ok()?)?;
        let dir = tempfile::tempdir().ok()?;
        let config = dir.path().join("google_checks.xml");
        std::fs::write(&config, quick).ok()?;
        Some(Self { config, _dir: dir })
    }
}

fn without_text_block_filters(config: &str) -> Option<String> {
    let quick = COMMENT_FILTER.replace_all(config, |filter: &regex::Captures<'_>| {
        let filter = filter.get(0).map_or("", |text| text.as_str());
        if STARTS_AT_A_TEXT_BLOCK.is_match(filter) {
            String::new()
        } else {
            filter.to_owned()
        }
    });
    (quick != config).then(|| quick.into_owned())
}

pub(super) fn may_hold_a_text_block(path: &Path) -> bool {
    !std::fs::read(path).is_ok_and(|text| memchr::memmem::find(&text, TEXT_BLOCK).is_none())
}

#[cfg(test)]
mod tests {
    use super::without_text_block_filters;

    fn filter(off: &str) -> String {
        format!(
            "<module name=\"SuppressWithPlainTextCommentFilter\">\n  <property name=\"checkFormat\" value=\"A\"/>\n  <property name=\"offCommentFormat\" value='{off}'/>\n</module>"
        )
    }

    #[test]
    fn only_filters_that_need_a_text_block_are_left_out() {
        let needed = [r#"^.*"""\s*$"#, r#"^""".?"#].map(filter);
        let kept = ["CHECKSTYLE.OFF", r#"("""|x)"#, r#"a"""?"#].map(filter);
        let whole = [&kept[0], &needed[0], &needed[1], &kept[1], &kept[2]]
            .map(String::as_str)
            .concat();
        assert_eq!(without_text_block_filters(&whole), Some(kept.concat()));
        assert_eq!(without_text_block_filters(&kept.concat()), None);
    }
}
