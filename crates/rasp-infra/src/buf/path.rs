/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

pub(super) const ROOT: &str = ".";

pub(super) fn clean(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            ".." if absolute => {}
            part => parts.push(part),
        }
    }
    let joined = parts.join("/");
    if absolute {
        format!("/{joined}")
    } else if joined.is_empty() {
        ROOT.to_owned()
    } else {
        joined
    }
}

pub(super) fn normalize(path: &str) -> Result<String, String> {
    let cleaned = clean(path);
    if cleaned.starts_with('/') {
        return Err(format!("{path}: expected to be relative"));
    }
    if cleaned == ".." || cleaned.starts_with("../") {
        return Err(format!("{path}: is outside the context directory"));
    }
    Ok(cleaned)
}

pub(super) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or(ROOT, |(parent, _)| parent)
}

pub(super) fn base(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, base)| base)
}

pub(super) fn extension(path: &str) -> &str {
    let base = base(path);
    base.rfind('.')
        .and_then(|at| base.get(at..))
        .unwrap_or_default()
}

pub(super) fn join(left: &str, right: &str) -> String {
    if left == ROOT {
        return right.to_owned();
    }
    if right == ROOT {
        return left.to_owned();
    }
    format!("{left}/{right}")
}

pub(super) fn relative<'a>(parent: &str, path: &'a str) -> Option<&'a str> {
    if parent == ROOT {
        return Some(path);
    }
    let rest = path.strip_prefix(parent)?;
    if rest.is_empty() {
        return Some(ROOT);
    }
    rest.strip_prefix('/')
}

pub(super) fn contains(parent: &str, path: &str) -> bool {
    relative(parent, path).is_some()
}

pub(super) fn any_contains<'a>(parents: impl IntoIterator<Item = &'a String>, path: &str) -> bool {
    parents.into_iter().any(|parent| contains(parent, path))
}
