use std::path::Path;

use serde_json::Value as Json;

const EVERYTHING: [&str; 3] = ["**", "**/*", "./**"];
pub(super) const TAKEN_BACK: (&str, &str) = (
    "any of these settings",
    "one of the globs of `includes` takes files back in that an earlier one leaves out, which rasp.toml cannot say; write the settings into it by hand",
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

pub(super) fn of_biome<'c>(places: impl Iterator<Item = &'c Json>) -> (Vec<String>, Vec<String>) {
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
                list.push(bare.to_owned());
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
