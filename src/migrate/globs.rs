use std::path::Path;

use serde_json::Value as Json;

pub(super) fn of_biome<'c>(places: impl Iterator<Item = &'c Json>) -> (Vec<String>, Vec<String>) {
    let mut files = Vec::new();
    let mut exclude = Vec::new();
    for place in places {
        for (key, is_out) in [("includes", false), ("include", false), ("ignore", true)] {
            let listed = place.get(key).and_then(Json::as_array);
            for glob in listed.into_iter().flatten().filter_map(Json::as_str) {
                let bare = glob.trim_start_matches('!');
                let list = if is_out || bare.len() < glob.len() {
                    &mut exclude
                } else if ["**", "**/*", "./**"].contains(&bare) {
                    continue;
                } else {
                    &mut files
                };
                let bare = bare.trim_start_matches("./");
                list.push(bare.to_owned());
                if !bare.ends_with('*') && Path::new(bare).extension().is_none() {
                    list.push(format!("{}/**", bare.trim_end_matches('/')));
                }
            }
        }
    }
    (files, exclude)
}
