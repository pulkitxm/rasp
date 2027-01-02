use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value};

use super::write::{indent_of, json_string};

pub(crate) const ROOT_FILE: &str = "_root";
pub(crate) const ORDER_FILE: &str = ".rasp-split.json";
const ORDER_NAME: &str = ".rasp-split";

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum By {
    Prefix,
    Route,
}

pub(crate) type KeyPath = Vec<String>;

pub(crate) fn flatten(value: &Value) -> Vec<(KeyPath, Value)> {
    fn below(value: &Value, path: &mut KeyPath, out: &mut Vec<(KeyPath, Value)>) {
        match value {
            Value::Object(map) if !map.is_empty() => {
                for (key, item) in map {
                    path.push(key.clone());
                    below(item, path, out);
                    drop(path.pop());
                }
            }
            other if !path.is_empty() => out.push((path.clone(), other.clone())),
            _ => {}
        }
    }
    let mut out = Vec::new();
    below(value, &mut Vec::new(), &mut out);
    out
}

fn place(root: &mut Map<String, Value>, path: &[String], value: Value) -> bool {
    let Some((last, parents)) = path.split_last() else {
        return true;
    };
    let mut current = root;
    for part in parents {
        let slot = current
            .entry(part.clone())
            .or_insert_with(|| Value::Object(Map::new()));
        let Value::Object(next) = slot else {
            return false;
        };
        current = next;
    }
    current.insert(last.clone(), value).is_none()
}

pub(crate) fn read_json(path: &Path) -> Result<(Value, String)> {
    let text = crate::engine::read_text(path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let value: Value = serde_json::from_str(&text)
        .with_context(|| format!("{} is not valid JSON", path.display()))?;
    if !value.is_object() {
        bail!("{} must hold a JSON object", path.display());
    }
    Ok((value, indent_of(&text)))
}

fn pieces<'a>(name: &'a str, separator: &str) -> Vec<&'a str> {
    if separator.is_empty() {
        vec![name]
    } else {
        name.split(separator).collect()
    }
}

pub(crate) fn below_prefix(
    path: &[String],
    separator: &str,
    depth: usize,
) -> Option<(String, KeyPath)> {
    let mut names = Vec::new();
    let mut rest = Vec::new();
    for (at, part) in path.iter().enumerate() {
        let free = depth - names.len();
        if free == 0 {
            rest.extend_from_slice(path.get(at..)?);
            break;
        }
        let pieces = pieces(part, separator);
        let is_prose = |piece: &&str| piece.is_empty() || piece.contains(char::is_whitespace);
        if part.is_empty() || pieces.len() > 1 && pieces.iter().any(is_prose) {
            return None;
        }
        if let Some((first, more)) = pieces
            .split_at_checked(free)
            .filter(|(_, more)| !more.is_empty())
        {
            names.extend_from_slice(first);
            rest.push(more.join(separator));
            rest.extend_from_slice(path.get(at + 1..)?);
            break;
        }
        names.extend(pieces);
    }
    let last = names.last()?;
    let is_taken = [ROOT_FILE, ORDER_NAME]
        .iter()
        .any(|name| last.eq_ignore_ascii_case(name));
    (!rest.is_empty() && !is_taken).then(|| (names.join("/"), rest))
}

pub(crate) fn route_of(rel: &str) -> Option<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    let start = parts
        .iter()
        .position(|p| matches!(*p, "app" | "pages" | "routes"))?;
    let (_, dirs) = parts.get(start + 1..)?.split_last()?;
    let route: Vec<&str> = dirs
        .iter()
        .copied()
        .filter(|d| {
            (!d.starts_with('(') || !d.ends_with(')')) && !d.starts_with('_') && !d.starts_with('@')
        })
        .map(|d| {
            d.trim_start_matches('[')
                .trim_end_matches(']')
                .trim_start_matches("...")
        })
        .collect();
    Some(if route.is_empty() {
        "index".to_owned()
    } else {
        route.join("/")
    })
}

#[derive(Debug)]
pub(crate) struct SplitPlan {
    pub(crate) outputs: BTreeMap<PathBuf, Value>,
    pub(crate) counts: BTreeMap<String, usize>,
    order: Vec<Value>,
    pub(crate) dir: PathBuf,
}

pub(crate) fn plan(
    value: &Value,
    separator: &str,
    groups: &dyn Fn(&[String]) -> Option<(String, KeyPath)>,
    keep_prefix: bool,
    out_dir: &Path,
) -> Result<SplitPlan> {
    let flat = flatten(value);
    let mut buckets: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut stored_as: BTreeSet<(String, String)> = BTreeSet::new();
    let order = flat
        .iter()
        .map(|(path, _)| recorded(path, separator))
        .collect();
    if flat.is_empty() {
        drop(buckets.insert(ROOT_FILE.to_owned(), Map::new()));
    }
    for (path, item) in flat {
        let key = path.join(separator);
        let (name, below) = groups(&path).unwrap_or_else(|| (ROOT_FILE.to_owned(), path.clone()));
        if !names_a_file_below(&name) {
            bail!(
                "the key `{}` would be written to `{}.json`, which cannot be a file in {}; rename the key or split it by hand",
                key.escape_debug(),
                name.escape_debug(),
                out_dir.display()
            );
        }
        let same = names
            .entry(as_on_disk(&name))
            .or_insert_with(|| name.clone());
        if *same != name {
            bail!(
                "`{}.json` and `{}.json` are one file on this system; rename one of the keys or split them by hand",
                same.escape_debug(),
                name.escape_debug()
            );
        }
        let stored = if keep_prefix { path } else { below };
        let is_new = stored_as.insert((name.clone(), stored.join(separator)));
        if !place(buckets.entry(name.clone()).or_default(), &stored, item) || !is_new {
            bail!(
                "the key `{}` is there twice, once with its parts joined and once nested; rename one of them",
                key.escape_debug()
            );
        }
        *counts.entry(name).or_default() += 1;
    }
    let outputs = buckets
        .into_iter()
        .map(|(name, map)| (out_dir.join(format!("{name}.json")), Value::Object(map)))
        .collect();
    Ok(SplitPlan {
        outputs,
        counts,
        order,
        dir: out_dir.to_path_buf(),
    })
}

fn as_on_disk(name: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        name.to_lowercase()
    } else {
        name.to_owned()
    }
}

fn recorded(path: &[String], separator: &str) -> Value {
    let key = path.join(separator);
    if pieces(&key, separator).iter().eq(path) {
        Value::String(key)
    } else {
        Value::from(path)
    }
}

#[derive(Default)]
struct Order {
    paths: Vec<KeyPath>,
    found: HashMap<(String, String), usize>,
    is_flat: bool,
}

impl Order {
    fn read(dir: &Path, separator: &str, prefixed: bool) -> Self {
        let paths: Vec<KeyPath> = rasp_write::read_disk_to_string(dir.join(ORDER_FILE))
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|found| found.get("order")?.as_array().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|entry| match entry {
                Value::String(key) => Some(
                    pieces(&key, separator)
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                ),
                other => serde_json::from_value(other).ok(),
            })
            .collect();
        let mut found = HashMap::new();
        for (at, path) in paths.iter().enumerate() {
            let depths = path.iter().map(|part| pieces(part, separator).len());
            let depths = if prefixed { depths.sum() } else { 0 };
            let below = (1..depths)
                .filter_map(|depth| below_prefix(path, separator, depth))
                .map(|(name, rest)| (name, rest.join(separator)));
            for place in below.chain([(String::new(), path.join(separator))]) {
                let _: &mut usize = found.entry(place).or_insert(at);
            }
        }
        let is_flat = paths
            .iter()
            .any(|path| pieces(&path.concat(), separator).len() > 1)
            && paths.iter().all(|path| path.len() == 1);
        Self {
            paths,
            found,
            is_flat,
        }
    }

    fn place_of(&self, name: &str, path: KeyPath, separator: &str) -> (usize, KeyPath) {
        let stored = (name.to_owned(), path.join(separator));
        if let Some(at) = self.found.get(&stored)
            && let Some(path) = self.paths.get(*at)
        {
            return (*at, path.clone());
        }
        let mut full: KeyPath = name
            .split('/')
            .filter(|_| !name.is_empty())
            .map(str::to_owned)
            .collect();
        full.extend(path);
        if self.is_flat {
            full = vec![full.join(separator)];
        }
        (usize::MAX, full)
    }
}

fn names_a_file_below(name: &str) -> bool {
    let is_kept_apart = !cfg!(windows) || !name.contains(['\\', ':']);
    is_kept_apart
        && !name.contains('\0')
        && !name.starts_with('/')
        && name.split('/').all(|part| !matches!(part, "." | ".."))
}

pub(crate) fn merge(dir: &Path, separator: &str, prefixed: bool) -> Result<(Value, String)> {
    let mut walk = rasp_grep::ignore::WalkBuilder::new(dir);
    let (found, errors) = walk.standard_filters(false).found();
    let mut unread = errors
        .into_iter()
        .filter(|error| error.io_error().is_some());
    if let Some(error) = unread.next() {
        let error = crate::skipped::of_our_walk(error);
        return Err(error).with_context(|| format!("cannot list {}", dir.display()));
    }
    let mut files: Vec<PathBuf> = found
        .into_iter()
        .map(rasp_grep::ignore::DirEntry::into_path)
        .filter(|p| {
            p.is_file()
                && p.extension().is_some_and(|e| e == "json")
                && p.file_name().is_none_or(|n| n != ORDER_FILE)
        })
        .collect();
    files.sort();
    let order = Order::read(dir, separator, prefixed);
    let mut merged = Vec::new();
    if files.is_empty() {
        bail!("no JSON files under {}", dir.display());
    }
    let mut indent = None;
    for path in files {
        let rel = super::discover::normalize(path.strip_prefix(dir).unwrap_or(&path));
        let namespace = rel.strip_suffix(".json").unwrap_or(&rel);
        let is_whole =
            !prefixed || namespace == ROOT_FILE || namespace.ends_with(&format!("/{ROOT_FILE}"));
        let namespace = if is_whole { "" } else { namespace };
        let (value, file_indent) = read_json(&path)?;
        let _: &String = indent.get_or_insert(file_indent);
        for (key, item) in flatten(&value) {
            merged.push((order.place_of(namespace, key, separator), item));
        }
    }
    merged.sort_by_key(|((at, _), _)| *at);
    let mut root = Map::new();
    for ((_, path), item) in merged {
        if !place(&mut root, &path, item) {
            bail!(
                "`{}` is defined in more than one file under {}",
                path.join(separator),
                dir.display()
            );
        }
    }
    Ok((
        Value::Object(root),
        indent.unwrap_or_else(|| "  ".to_owned()),
    ))
}

pub(crate) fn refuse_to_overwrite(plan: &SplitPlan) -> Result<()> {
    if plan.dir.join(ORDER_FILE).exists() {
        return Ok(());
    }
    for (path, value) in &plan.outputs {
        let before = crate::write::text_before(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let Some(before) = before else {
            continue;
        };
        if serde_json::from_str::<Value>(&before).ok().as_ref() != Some(value) {
            bail!(
                "{} is there already and holds something else; name another folder with --out, or move the file away",
                path.display()
            );
        }
    }
    Ok(())
}

pub(crate) fn write_plan(plan: &SplitPlan, indent: &str) -> Result<()> {
    let order = (
        plan.dir.join(ORDER_FILE),
        serde_json::json!({ "order": plan.order }),
    );
    crate::keep::refuse_now(plan.outputs.keys().chain([&order.0]))?;
    let outputs = plan.outputs.iter().chain([(&order.0, &order.1)]);
    let texts = outputs
        .map(|(path, value)| {
            let before = crate::write::text_before(path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            Ok((path, before, json_string(value, indent)?))
        })
        .collect::<Result<Vec<_>>>()?;
    for (path, before, text) in texts {
        if let Some(parent) = path.parent() {
            rasp_write::stay_in_the_project(parent)?;
            std::fs::create_dir_all(parent)?;
        }
        crate::write::amend(path, before.as_deref(), &text)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::{below_prefix, plan, route_of};

    #[test]
    fn prefix_split_and_routes() {
        let value = json!({ "home": { "title": "T", "hero": { "cta": "Go" } }, "auth": { "login": "L" }, "ok": "OK" });
        let p = plan(
            &value,
            ".",
            &|path| below_prefix(path, ".", 1),
            false,
            Path::new("out"),
        )
        .unwrap();
        assert_eq!(
            p.outputs[Path::new("out/home.json")],
            json!({ "title": "T", "hero": { "cta": "Go" } }),
            "{p:?}"
        );
        assert_eq!(
            p.outputs[Path::new("out/_root.json")],
            json!({ "ok": "OK" }),
            "{p:?}"
        );
        assert_eq!(
            route_of("src/app/(marketing)/pricing/[plan]/page.tsx"),
            Some("pricing/plan".into()),
            "route"
        );
        assert_eq!(route_of("app/page.tsx"), Some("index".into()), "index");
        assert_eq!(route_of("src/components/Nav.tsx"), None, "component");
    }
}
