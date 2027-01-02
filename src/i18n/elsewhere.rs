use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::LazyLock;

use rayon::prelude::*;
use regex::Regex;

use super::message::pattern;

static DECLARED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"<(?:string|plurals|string-array|integer-array|array|item)\b[^>]*?\bname\s*=\s*["']([\w.]+)["']"#,
    )
});

static BUILT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"\bresValue[\s(]+["']string["']\s*,\s*["']([\w.]+)["']"#));

static PLURAL: LazyLock<Regex> = LazyLock::new(|| pattern("<key>([^<]+)</key>"));

const OF_LIBRARIES: &[&str] = &[
    "abc_",
    "androidx_",
    "appbar_scrolling_view_behavior",
    "bottom_sheet_behavior",
    "bottomsheet_",
    "character_counter_",
    "com_facebook_",
    "com_google_",
    "common_google_play_services_",
    "default_web_client_id",
    "exo_",
    "fab_transformation_",
    "facebook_",
    "firebase_database_url",
    "gcm_defaultSenderId",
    "google_api_key",
    "google_app_id",
    "google_crash_reporting_api_key",
    "google_storage_bucket",
    "hide_bottom_view_on_scroll_behavior",
    "m3_",
    "material_",
    "mtrl_",
    "project_id",
    "side_sheet_behavior",
    "status_bar_notification_info_overflow",
];

pub(super) fn is_of_an_android_library(name: &str) -> bool {
    OF_LIBRARIES.iter().any(|start| name.starts_with(start))
}

pub(super) fn declared(files: &[(PathBuf, String)]) -> HashSet<String> {
    files
        .par_iter()
        .filter_map(|(path, rel)| {
            let (folder, name) = rel.rsplit_once('/').unwrap_or(("", rel));
            let folder = folder.rsplit('/').next().unwrap_or(folder);
            let is_a_table = folder == "values" || folder.starts_with("values-");
            let names = if is_a_table && name.to_ascii_lowercase().ends_with(".xml") {
                &*DECLARED
            } else if name.ends_with(".gradle") || name.ends_with(".gradle.kts") {
                &*BUILT
            } else if name.ends_with(".stringsdict") {
                &*PLURAL
            } else {
                return None;
            };
            let text = String::from_utf8(crate::engine::read_bytes(path)?).ok()?;
            let names = names.captures_iter(&text);
            let is_of_apple = name.ends_with(".stringsdict");
            Some(
                names
                    .filter_map(|found| Some(found.get(1)?.as_str()))
                    .map(|name| {
                        if is_of_apple {
                            name.to_owned()
                        } else {
                            name.replace('.', "_")
                        }
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .flatten()
        .collect()
}
