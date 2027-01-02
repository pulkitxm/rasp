use std::borrow::Cow;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::LazyLock;

use rayon::prelude::*;
use regex::{Captures, Regex};

use super::message::pattern;
use super::usage::XML_NOTE;

static DECLARED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"<(?:string|plurals|string-array|integer-array|array)\b[^>]*?\bname\s*=\s*["']([\w.]+)["']"#,
    )
});

static ITEM: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"<item\b[^>]*?\bname\s*=\s*["']([\w.]+)["'][^>]*?\btype\s*=\s*["'](?:string|plurals|array)["']|<item\b[^>]*?\btype\s*=\s*["'](?:string|plurals|array)["'][^>]*?\bname\s*=\s*["']([\w.]+)["']"#,
    )
});

static BUILT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"\bresValue[\s(]+["']string["']\s*,\s*["']([\w.]+)["']"#));

static PLURAL: LazyLock<Regex> = LazyLock::new(|| pattern("<key>([^<]+)</key>"));

static GRADLE_TEXT_OR_NOTE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#""(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|//[^\n]*|(?s:/\*.*?\*/)"#));

const RESERVED_STARTS: &[&str] = &[
    "abc_",
    "androidx_",
    "com_facebook_",
    "com_google_",
    "common_google_play_services_",
    "exo_",
    "m3_",
    "mtrl_",
];

const OF_LIBRARIES: &[&str] = &[
    "appbar_scrolling_view_behavior",
    "bottom_sheet_behavior",
    "bottomsheet_action_collapse",
    "bottomsheet_action_expand",
    "bottomsheet_action_expand_halfway",
    "bottomsheet_drag_handle_clicked",
    "bottomsheet_drag_handle_content_description",
    "character_counter_content_description",
    "character_counter_overflowed_content_description",
    "character_counter_pattern",
    "default_web_client_id",
    "fab_transformation_scrim_behavior",
    "fab_transformation_sheet_behavior",
    "firebase_database_url",
    "gcm_defaultSenderId",
    "google_api_key",
    "google_app_id",
    "google_crash_reporting_api_key",
    "google_storage_bucket",
    "hide_bottom_view_on_scroll_behavior",
    "material_clock_display_divider",
    "material_clock_toggle_content_description",
    "material_hour_24h_suffix",
    "material_hour_selection",
    "material_hour_suffix",
    "material_minute_selection",
    "material_minute_suffix",
    "material_motion_easing_accelerated",
    "material_motion_easing_decelerated",
    "material_motion_easing_emphasized",
    "material_motion_easing_linear",
    "material_motion_easing_standard",
    "material_slider_range_end",
    "material_slider_range_start",
    "material_slider_value",
    "material_timepicker_am",
    "material_timepicker_clock_mode_description",
    "material_timepicker_hour",
    "material_timepicker_minute",
    "material_timepicker_pm",
    "material_timepicker_select_time",
    "material_timepicker_text_input_mode_description",
    "project_id",
    "side_sheet_accessibility_pane_title",
    "side_sheet_behavior",
    "status_bar_notification_info_overflow",
];

pub(super) fn is_of_an_android_library(name: &str) -> bool {
    OF_LIBRARIES.contains(&name) || RESERVED_STARTS.iter().any(|start| name.starts_with(start))
}

fn without_notes(text: &str, is_gradle: bool) -> Cow<'_, str> {
    if !is_gradle {
        return XML_NOTE.replace_all(text, " ");
    }
    GRADLE_TEXT_OR_NOTE.replace_all(text, |found: &Captures<'_>| {
        let found = found.get(0).map_or("", |found| found.as_str());
        let kept = if found.starts_with('/') { " " } else { found };
        kept.to_owned()
    })
}

pub(super) fn declared(files: &[(PathBuf, String)]) -> HashSet<String> {
    files
        .par_iter()
        .filter_map(|(path, rel)| {
            let (folder, name) = rel.rsplit_once('/').unwrap_or(("", rel));
            let folder = folder.rsplit('/').next().unwrap_or(folder);
            let is_a_table = folder == "values" || folder.starts_with("values-");
            let is_gradle = name.ends_with(".gradle") || name.ends_with(".gradle.kts");
            let is_of_apple = name.ends_with(".stringsdict");
            let names: [Option<&Regex>; 2] =
                if is_a_table && name.to_ascii_lowercase().ends_with(".xml") {
                    [Some(&*DECLARED), Some(&*ITEM)]
                } else if is_gradle {
                    [Some(&*BUILT), None]
                } else if is_of_apple {
                    [Some(&*PLURAL), None]
                } else {
                    return None;
                };
            let text = String::from_utf8(crate::engine::read_bytes(path)?).ok()?;
            let text = without_notes(&text, is_gradle);
            Some(
                names
                    .into_iter()
                    .flatten()
                    .flat_map(|names| names.captures_iter(&text))
                    .filter_map(|found| Some(found.get(1).or_else(|| found.get(2))?.as_str()))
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
