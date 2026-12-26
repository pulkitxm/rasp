use std::path::Path;

const VERSION_FILE: &str = ".swift-version";
const MANIFEST: &str = "Package.swift";
const TOOLS_VERSION: &str = "swift-tools-version";

pub fn is_at_least(path: &Path, version: (u32, u32)) -> bool {
    declared(path).is_some_and(|declared| declared >= version)
}

fn declared(path: &Path) -> Option<(u32, u32)> {
    let path = std::path::absolute(path).ok()?;
    let directory = path.ancestors().skip(1).find(|directory| {
        rasp_write::is_there(&directory.join(VERSION_FILE))
            || rasp_write::is_there(&directory.join(MANIFEST))
    })?;
    if let Some(text) = rasp_write::own_utf8(&directory.join(VERSION_FILE)) {
        return parsed(text.trim_start());
    }
    let manifest = rasp_write::own_utf8(&directory.join(MANIFEST))?;
    let first = manifest.trim_start_matches('\u{feff}').lines().next()?;
    let comment = first.strip_prefix("//")?.trim_start();
    let value = comment.strip_prefix(TOOLS_VERSION)?;
    parsed(value.trim_start().strip_prefix(':')?.trim_start())
}

fn parsed(text: &str) -> Option<(u32, u32)> {
    let digits = |text: &str| -> Option<u32> {
        let end = text
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(text.len());
        text.get(..end)?.parse().ok()
    };
    let major = digits(text)?;
    let minor = text
        .split_once('.')
        .and_then(|(_, rest)| digits(rest))
        .unwrap_or(0);
    Some((major, minor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_declaration_counts() {
        let root = tempfile::tempdir().expect("a folder");
        let nested = root.path().join("a/b");
        std::fs::create_dir_all(&nested).expect("folders");
        let file = nested.join("c.swift");
        assert!(!is_at_least(&file, (5, 0)));
        let write = |path: &Path, text: &str| std::fs::write(path, text).expect("a file");
        let manifest = root.path().join("Package.swift");
        write(
            &manifest,
            "// swift-tools-version:5.9\nimport PackageDescription\n",
        );
        assert!(is_at_least(&file, (5, 8)));
        assert!(!is_at_least(&file, (5, 10)));
        write(&manifest, "//swift-tools-version: 6\n");
        assert!(is_at_least(&file, (6, 0)));
        write(&nested.join(".swift-version"), "5.7.3\n");
        assert!(is_at_least(&file, (5, 7)));
        assert!(!is_at_least(&file, (5, 8)));
        write(&nested.join(".swift-version"), "latest\n");
        assert!(!is_at_least(&file, (5, 0)));
    }
}
