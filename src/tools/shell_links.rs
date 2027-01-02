use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const LONGEST_PATH: usize = 4096;

const MOST_LINKS: usize = 1000;

pub(super) fn links_through(
    root: &Path,
    real_root: &Path,
    folders: &BTreeSet<String>,
    paths: &BTreeSet<String>,
) -> Option<BTreeSet<PathBuf>> {
    let mut links = BTreeSet::new();
    for path in paths {
        links.extend(looked_up(root, real_root, path, folders));
        if links.len() > MOST_LINKS {
            return None;
        }
    }
    Some(links)
}

fn looked_up(
    root: &Path,
    real_root: &Path,
    word: &str,
    folders: &BTreeSet<String>,
) -> Vec<PathBuf> {
    let mut links = Vec::new();
    if !word.contains(['.', '/']) {
        return links;
    }
    for end in ends(word).filter(|end| !end.contains(|c: char| ";&|<>(){}$*".contains(c))) {
        let end = end.trim_start_matches('/');
        let mut missing = Vec::new();
        let mut is_there = false;
        for folder in folders {
            let plain = settled(folder, end);
            if plain.is_empty() || plain == *folder {
                continue;
            }
            let path = root.join(folder).join(end);
            let Ok(real) = rasp_write::canonicalize(&path) else {
                missing.push(path);
                continue;
            };
            is_there |= !real.is_dir();
            rasp_write::note_read(&real);
            if real != real_root.join(plain) {
                links.push(path);
            }
        }
        if is_there {
            break;
        }
        links.append(&mut missing);
    }
    links
}

fn settled(own: &str, path: &str) -> String {
    let mut parts = Vec::new();
    for part in own.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." => _ = parts.pop(),
            part => parts.push(part),
        }
    }
    parts.join("/")
}

fn ends(word: &str) -> impl Iterator<Item = &str> {
    let starts = word.match_indices(['/', '=']).map(|(at, _)| at + 1);
    std::iter::once(0)
        .chain(starts)
        .filter_map(|at| word.get(at..))
        .filter(|end| !end.is_empty() && end.len() <= LONGEST_PATH)
}

pub(super) fn options_read_others(options: &str) -> bool {
    options.split_whitespace().any(|word| {
        word.strip_prefix("--").map_or_else(
            || word.starts_with('-') && word.contains(['x', 'P']),
            |long| {
                let name = long.split('=').next().unwrap_or(long);
                !name.is_empty()
                    && ["external-sources", "files-from", "rcfile", "source-path"]
                        .iter()
                        .any(|option| option.starts_with(name))
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::options_read_others;

    #[test]
    fn options_that_read_other_files_are_told_apart() {
        for options in [
            "-x",
            "-ax",
            "-e SC1091 --external-sources",
            "--ext",
            "--rcfile=a",
            "--rcfile a",
            "-P lib",
            "--files-from=list",
        ] {
            assert!(options_read_others(options), "{options}");
        }
        for options in [
            "",
            "-e SC2034",
            "--severity=error",
            "--format=gcc",
            "-s bash",
            "--",
        ] {
            assert!(!options_read_others(options), "{options}");
        }
    }
}
