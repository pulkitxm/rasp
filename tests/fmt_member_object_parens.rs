#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const TS: &str = r#"const first = (item?.someDirectories ?? group.state.someDirectoriesaaaaaaaaaaaaaaaaaaa)?.[0];
(g.someEditor_channels ?? (g.someEditor_channels = {}))[channelIdentifier] = (host) => { a(); };
const tag = (response.items.find((x) => x[0].toLowerCase() === "tag aaaaaaaaaaaaa") ?? [])[1]?.trim();
const next = (controls === this._previousaaaaaaaaaaaaaaaaaaaaaa ? this._nextControls : this._previous)[0] ?? this._view;
const text = (response.items.find((x) => x[0].toLowerCase() === "tag aaaaaaaaaaaaaaaaaaaaaaa") ?? []).trim();
"#;

#[test]
fn computed_member_objects_break_without_paren_lines() {
    assert_matches_prettier("member.ts", TS);
}
