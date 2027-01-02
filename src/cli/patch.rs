use std::path::Path;

fn lines_of_hunk(line: &str) -> Option<(usize, usize)> {
    let (old, rest) = line.strip_prefix("@@ -")?.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let count = |range: &str| {
        range
            .split_once(',')
            .map_or(Some(1), |(_, count)| count.parse().ok())
    };
    Some((count(old)?, count(new)?))
}

pub(super) fn from_the_root(patch: &str, cwd: &Path, root: &Path) -> String {
    let (mut old, mut new) = (0_usize, 0_usize);
    let mut text = String::with_capacity(patch.len() + 64);
    for line in patch.split_inclusive('\n') {
        if old > 0 || new > 0 {
            let sign = line.as_bytes().first();
            old = old.saturating_sub(usize::from(!matches!(sign, Some(b'+' | b'\\'))));
            new = new.saturating_sub(usize::from(!matches!(sign, Some(b'-' | b'\\'))));
            text.push_str(line);
            continue;
        }
        if let Some(counts) = lines_of_hunk(line) {
            (old, new) = counts;
        }
        let side = [("--- ", "a/"), ("+++ ", "b/")]
            .into_iter()
            .find_map(|(sign, side)| Some((sign, side, line.strip_prefix(sign)?)));
        let Some((sign, side, name)) = side else {
            text.push_str(line);
            continue;
        };
        let (name, end) = name
            .strip_suffix('\n')
            .map_or((name, ""), |name| (name, "\n"));
        let name = crate::engine::relative(root, &cwd.join(name));
        text.extend([sign, side, &name, end]);
    }
    text
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::from_the_root;

    #[test]
    fn only_the_names_of_a_patch_get_a_side() {
        let patch = "--- a.py\n+++ a.py\n@@ -1,2 +1,2 @@\n--- old\n+++ new\n same\n\\ No newline at end of file\n\n--- b.py\n+++ b.py\n@@ -1 +1 @@\n-x\n+y\n";
        let expected = "--- a/app/a.py\n+++ b/app/a.py\n@@ -1,2 +1,2 @@\n--- old\n+++ new\n same\n\\ No newline at end of file\n\n--- a/app/b.py\n+++ b/app/b.py\n@@ -1 +1 @@\n-x\n+y\n";
        let root = Path::new("/project");
        assert_eq!(from_the_root(patch, &root.join("app"), root), expected);
    }
}
