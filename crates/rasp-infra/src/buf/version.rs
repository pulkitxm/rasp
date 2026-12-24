/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stability {
    Stable,
    Unstable,
}

fn number(text: &str) -> Option<i32> {
    text.parse::<i32>().ok().filter(|number| *number >= 1)
}

fn major(text: &str) -> Option<()> {
    match text.split_once('p') {
        Some((major, patch)) => number(major).and(number(patch)),
        None => number(text),
    }
    .map(|_| ())
}

pub(super) fn stability(package: &str) -> Option<Stability> {
    let (_, component) = package.rsplit_once('.')?;
    let version = component.strip_prefix('v').filter(|v| !v.is_empty())?;
    if let Some((major, _)) = version.split_once("test") {
        return number(major).map(|_| Stability::Unstable);
    }
    let level = match (version.contains("alpha"), version.contains("beta")) {
        (true, true) => return None,
        (true, false) => "alpha",
        (false, true) => "beta",
        (false, false) => return number(version).map(|_| Stability::Stable),
    };
    let (before, minor) = version.split_once(level)?;
    if !minor.is_empty() {
        number(minor)?;
    }
    major(before).map(|()| Stability::Unstable)
}
