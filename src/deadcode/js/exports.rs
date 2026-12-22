use std::path::{Path, PathBuf};

use serde_json::{Map, Value as Json};

use super::super::glob::Patterns;
use super::{DEFAULT_EXTENSIONS, is_script, source_stems, value_strings};

fn deep(target: &str) -> String {
    let target = target.strip_prefix("./").unwrap_or(target);
    format!("/{target}")
        .replacen("/*", "/**/*", 1)
        .trim_start_matches('/')
        .to_owned()
}

fn sources(target: &str, out: Option<&str>) -> Vec<String> {
    let target = deep(target);
    let bare = target.ends_with("/*");
    let compiled = out.is_some_and(|out| {
        target
            .strip_prefix(out)
            .is_some_and(|rest| rest.starts_with('/'))
    });
    let stems = source_stems(&target)
        .into_iter()
        .filter(|stem| compiled || !stem.starts_with("**"))
        .map(|stem| {
            if bare {
                stem
            } else {
                format!("{stem}.{DEFAULT_EXTENSIONS}")
            }
        });
    std::iter::once(target.clone()).chain(stems).collect()
}

pub(super) fn wildcard_entries(
    files: &[(PathBuf, String)],
    target: &str,
    hidden: &[String],
    out: Option<&str>,
) -> Vec<PathBuf> {
    if target.trim_start_matches("./") == "*" {
        return Vec::new();
    }
    let hidden: Vec<String> = hidden
        .iter()
        .flat_map(|target| sources(target, out))
        .collect();
    let hidden = Patterns::new(&hidden);
    let matching = |pattern: &String| -> Vec<&(PathBuf, String)> {
        let set = Patterns::new(std::slice::from_ref(pattern));
        files
            .iter()
            .filter(|(path, rel)| is_script(path) && set.matches(rel))
            .collect()
    };
    sources(target, out)
        .iter()
        .map(matching)
        .find(|found| !found.is_empty())
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, rel)| !hidden.matches(rel))
        .map(|(path, _)| path.clone())
        .collect()
}

pub(super) fn hidden_targets(manifest: &Json) -> Vec<String> {
    let Some(exports) = manifest.get("exports").and_then(Json::as_object) else {
        return Vec::new();
    };
    exports
        .iter()
        .filter(|(subpath, target)| target.is_null() && subpath.starts_with("./"))
        .flat_map(|(subpath, _)| hidden_by(subpath, exports))
        .collect()
}

fn hidden_by(subpath: &str, exports: &Map<String, Json>) -> Vec<String> {
    exports
        .iter()
        .filter(|(key, target)| key.starts_with("./") && !target.is_null())
        .filter_map(|(key, target)| Some((captured(subpath, key)?, target)))
        .flat_map(|(part, target)| {
            let mut targets = Vec::new();
            value_strings(target, &mut targets);
            targets
                .into_iter()
                .filter(|target| target.contains('*'))
                .map(move |target| target.replace('*', &part))
        })
        .collect()
}

fn captured(subpath: &str, key: &str) -> Option<String> {
    let (prefix, suffix) = key.split_once('*')?;
    let Some((head, tail)) = subpath.split_once('*') else {
        return subpath
            .strip_prefix(prefix)?
            .strip_suffix(suffix)
            .filter(|part| !part.is_empty())
            .map(str::to_owned);
    };
    let part = head.strip_prefix(prefix)?;
    if part.is_empty() && subpath.len() <= key.len() {
        return None;
    }
    tail.strip_suffix(suffix).map_or_else(
        || suffix.ends_with(tail).then(|| format!("{part}*")),
        |rest| Some(format!("{part}*{rest}")),
    )
}

pub(super) fn compiled_folder(dir: &Path) -> Option<String> {
    let out = super::tsconfig::output(dir)?;
    let out = super::rel_path(dir, Path::new(&out));
    (!out.is_empty() && !out.starts_with('/')).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(names: &[&str], target: &str, hidden: &[&str], out: Option<&str>) -> Vec<String> {
        let files: Vec<_> = names
            .iter()
            .map(|name| (PathBuf::from(name), (*name).to_owned()))
            .collect();
        let hidden: Vec<String> = hidden.iter().map(|&name| name.to_owned()).collect();
        wildcard_entries(&files, target, &hidden, out)
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_published_folder_without_sources_does_not_name_the_whole_project() {
        let files = ["scripts/a.ts", "tools/b.ts"];
        assert!(found(&files, "./dist/*", &[], None).is_empty(), "no source");
        assert_eq!(found(&files, "./dist/*.js", &[], Some("dist")), files);
        assert_eq!(
            found(&["src/a.ts", "b.ts"], "./dist/*.js", &[], Some("dist")),
            ["src/a.ts"]
        );
    }

    #[test]
    fn null_targets_hide_files() {
        let manifest = serde_json::json!({"exports": {
            "./*": {"import": "./dist/*.js"},
            "./internal/*": null,
            "./secret": null,
        }});
        let hidden = hidden_targets(&manifest);
        assert_eq!(hidden, ["./dist/internal/*.js", "./dist/secret.js"]);
        let hidden: Vec<&str> = hidden.iter().map(String::as_str).collect();
        let files = ["src/a.ts", "src/internal/b.ts", "src/secret.ts"];
        assert_eq!(found(&files, "./dist/*.js", &hidden, None), ["src/a.ts"]);
    }
}
