use std::path::Path;

use serde_json::Value as Json;

pub(super) type Globs = (Vec<String>, Vec<String>);

const EVERYTHING: [&str; 3] = ["**", "**/*", "./**"];
pub(super) const TAKEN_BACK: (&str, &str) = (
    "any of these settings",
    "one of the globs of `includes` takes files back in that an earlier one leaves out, which rasp.toml cannot say; write the settings into it by hand",
);

pub(super) const UNCLEAR: (&str, &str) = (
    "the globs of `includes`",
    "two lists of them have to match at once, so write into rasp.toml by hand which files are left",
);

pub(super) fn takes_back<'c>(places: impl Iterator<Item = &'c Json>) -> bool {
    places
        .filter_map(|place| place.get("includes")?.as_array())
        .any(|globs| {
            let globs: Vec<&str> = globs.iter().filter_map(Json::as_str).collect();
            globs.iter().enumerate().any(|(at, glob)| {
                let mut earlier = globs.iter().take(at).filter_map(|it| it.strip_prefix('!'));
                !glob.starts_with('!') && earlier.any(|left_out| may_meet(left_out, glob))
            })
        })
}

fn may_meet(one: &str, other: &str) -> bool {
    match (first_folder(one), first_folder(other)) {
        (Some(one), Some(other)) => one == other,
        _ => true,
    }
}

fn first_folder(glob: &str) -> Option<&str> {
    let bare = glob.trim_start_matches('!').trim_start_matches("./");
    let first = bare.split('/').next()?;
    (!first.contains(['*', '?', '[', '{'])).then_some(first)
}

#[derive(Debug)]
pub(super) struct Unclear;

pub(super) fn inside(outer: &Globs, inner: Globs) -> Result<Option<Globs>, Unclear> {
    let (mut files, mut exclude) = inner;
    if files.is_empty() {
        files.clone_from(&outer.0);
    } else if !outer.0.is_empty() {
        let mut both = Vec::new();
        for one in &files {
            for other in &outer.0 {
                let glob = meet(one, other)?;
                both.extend(glob.filter(|glob| !both.contains(glob)));
            }
        }
        if both.is_empty() {
            return Ok(None);
        }
        files = both;
    }
    for glob in &outer.1 {
        if !exclude.contains(glob) {
            exclude.push(glob.clone());
        }
    }
    Ok(Some((files, exclude)))
}

fn is_plain(part: &str) -> bool {
    !part.contains(['*', '?', '[', '{'])
}

fn meet(one: &str, other: &str) -> Result<Option<String>, Unclear> {
    let folder = |glob| str::strip_suffix(glob, "/**").filter(|folder| is_plain(folder));
    let top = |glob| str::strip_prefix(glob, "./").filter(|name| !name.contains('/'));
    let any = |glob| str::strip_prefix(glob, "**/");
    for (one, other) in [(one, other), (other, one)] {
        if one == other {
            return Ok(Some(one.to_owned()));
        }
        if let Some(folder) = folder(one) {
            if other.starts_with(&format!("{folder}/")) {
                return Ok(Some(other.to_owned()));
            }
            if top(other).is_some() {
                return Ok(None);
            }
            if let Some(rest) = any(other) {
                let (first, _) = rest.split_once('/').unwrap_or(("", rest));
                if is_plain(first) && folder.split('/').all(|part| part != first) {
                    return Ok(Some(format!("{folder}/{other}")));
                }
            }
        }
        if let (Some(name), Some(rest)) = (top(one), any(other))
            && name == rest
        {
            return Ok(Some(one.to_owned()));
        }
    }
    let ending = |glob| {
        let ending = top(glob).or_else(|| any(glob))?.strip_prefix('*')?;
        (is_plain(ending) && ending.starts_with('.')).then_some(ending)
    };
    let is_apart = match (ending(one), ending(other)) {
        (Some(one), Some(other)) => !one.ends_with(other) && !other.ends_with(one),
        _ => !may_meet(one, other),
    };
    if is_apart { Ok(None) } else { Err(Unclear) }
}

fn at_any_depth(glob: &str) -> Vec<String> {
    if glob.starts_with("**") {
        return vec![glob.to_owned()];
    }
    let glob = glob.trim_end_matches('/');
    let deep = glob
        .rsplit_once('/')
        .filter(|(folder, name)| name.starts_with("*.") && !folder.ends_with("**"))
        .map_or_else(
            || format!("**/{glob}"),
            |(folder, name)| format!("**/{folder}/**/{name}"),
        );
    let name = glob.rsplit('/').next().unwrap_or(glob);
    if name.contains('*') {
        return vec![deep];
    }
    let inside = format!("{deep}/**");
    vec![deep, inside]
}

pub(super) fn of_biome<'c>(places: impl Iterator<Item = &'c Json>) -> Globs {
    let mut files = Vec::new();
    let mut exclude = Vec::new();
    for place in places {
        for (key, is_out) in [("includes", false), ("include", false), ("ignore", true)] {
            let listed = place.get(key).and_then(Json::as_array);
            let globs = listed.into_iter().flatten().filter_map(Json::as_str);
            let globs: Vec<&str> = globs.collect();
            let is_everything = globs.iter().any(|glob| EVERYTHING.contains(glob));
            for glob in globs {
                let bare = glob.trim_start_matches('!');
                let list = if is_out || bare.len() < glob.len() {
                    &mut exclude
                } else if is_everything {
                    continue;
                } else {
                    &mut files
                };
                let bare = bare.trim_start_matches("./");
                if key != "includes" {
                    list.extend(at_any_depth(bare));
                    continue;
                }
                let names_files = bare.contains(['.', '*', '?']) && !bare.starts_with("**");
                list.push(if key == "includes" && names_files && !bare.contains('/') {
                    format!("./{bare}")
                } else {
                    bare.to_owned()
                });
                let name = bare.rsplit('/').next().unwrap_or(bare);
                let is_a_pattern = name.contains('*') && Path::new(name).extension().is_some();
                if !bare.ends_with('*') && !is_a_pattern {
                    list.push(format!("{}/**", bare.trim_end_matches('/')));
                }
            }
        }
    }
    (files, exclude)
}
