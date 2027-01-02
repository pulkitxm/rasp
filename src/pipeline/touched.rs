use std::path::{Component, Path, PathBuf};

use anyhow::Result;

use super::cache::{self, Reads};
use super::graph::Node;

fn real(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = plain.pop(),
            part => plain.push(part),
        }
    }
    let there = plain
        .ancestors()
        .find_map(|above| Some((above, dunce::canonicalize(above).ok()?)));
    let found = there.and_then(|(above, real)| Some(real.join(plain.strip_prefix(above).ok()?)));
    found.unwrap_or(plain)
}

fn name(start: &str, rest: &Path) -> String {
    let rest = rest.to_string_lossy();
    let rest = if cfg!(windows) {
        rest.replace('\\', "/")
    } else {
        rest.into_owned()
    };
    match (start, rest.as_str()) {
        (_, "") => start.to_owned(),
        ("", _) => rest,
        _ => format!("{}/{rest}", start.trim_end_matches('/')),
    }
}

pub(super) fn names_one_of(node: &Node, changed: &[PathBuf]) -> Result<bool> {
    let Some(inputs) = &node.spec.inputs else {
        return Ok(false);
    };
    let inputs = super::chosen(inputs);
    let (without, with): (Vec<String>, Vec<String>) =
        inputs.into_iter().partition(|input| input.starts_with('!'));
    for input in with {
        let pattern = cache::plain(&input);
        let start = if node.dir.join(&pattern).exists() {
            pattern.as_str()
        } else {
            cache::fixed_start(&pattern)
        };
        if start.is_empty() && node.package.is_some() {
            continue;
        }
        let folder = real(&node.dir.join(start));
        let names: Vec<String> = changed
            .iter()
            .filter_map(|file| dunce::simplified(file).strip_prefix(&folder).ok())
            .map(|rest| name(start, rest))
            .collect();
        if names.is_empty() {
            continue;
        }
        let chosen: Vec<String> = std::iter::once(input).chain(without.clone()).collect();
        let reads = Reads::new(&chosen, &node.spec.outputs, false)?;
        if names.iter().any(|name| reads.file(name)) {
            return Ok(true);
        }
    }
    Ok(false)
}
