use std::collections::HashSet;

use super::{Event, Message, Metadata};

const MISSING: [&str; 2] = ["can't find crate for `test`", "can't find crate for `std`"];
const THROUGH_TEST: &str = "(which `test` depends on)";

fn needs_what_the_target_lacks(message: &Message) -> bool {
    match message.code.as_ref().map(|code| code.code.as_str()) {
        Some("E0463") => MISSING.contains(&message.text.as_str()),
        Some("E0152") => message
            .children
            .iter()
            .map(|note| &note.message)
            .chain([&message.text])
            .any(|said| said.contains(THROUGH_TEST)),
        _ => false,
    }
}

pub(super) fn packages_without(stdout: &str) -> HashSet<String> {
    stdout
        .lines()
        .filter(|line| line.contains("E0463") || line.contains("E0152"))
        .filter_map(|line| serde_json::from_str::<Event>(line).ok())
        .filter(|event| {
            event
                .message
                .as_ref()
                .is_some_and(needs_what_the_target_lacks)
        })
        .map(|event| event.package_id)
        .collect()
}

pub(super) fn selection(known: &Metadata) -> Vec<&'static str> {
    let has_library = known
        .packages
        .iter()
        .flat_map(|package| &package.targets)
        .any(|target| target.is_library());
    let library = has_library.then_some("--lib");
    ["--workspace", "--bins", "--examples"]
        .into_iter()
        .chain(library)
        .collect()
}

pub(super) fn is_superseded(event: &Event, without: &HashSet<String>) -> bool {
    without.contains(&event.package_id)
        && event
            .message
            .as_ref()
            .is_some_and(|message| message.level == "error")
}
