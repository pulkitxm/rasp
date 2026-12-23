use super::path::join;

const ROOT: &str = "bundled:";

struct Preset {
    gem: &'static str,
    version: &'static str,
    files: &'static [(&'static str, &'static str)],
}

const PRESETS: &[Preset] = &[Preset {
    gem: "rubocop-rails-omakase",
    version: "1.1.0",
    files: &[(
        "rubocop.yml",
        include_str!("presets/rubocop-rails-omakase.yml"),
    )],
}];

fn preset(gem: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|preset| preset.gem == gem)
}

pub(super) fn version(gem: &str) -> Option<&'static str> {
    preset(gem).map(|preset| preset.version)
}

pub(super) fn path(gem: &str, file: &str) -> Option<String> {
    let file = file.trim_start_matches("./");
    let is_there = preset(gem)?.files.iter().any(|(name, _)| *name == file);
    is_there.then(|| join(&format!("{ROOT}{gem}"), file))
}

pub(super) fn is_preset(path: &str) -> bool {
    path.starts_with(ROOT)
}

pub(super) fn text(path: &str) -> Option<&'static str> {
    let (gem, file) = path.strip_prefix(ROOT)?.split_once('/')?;
    let (_, text) = preset(gem)?.files.iter().find(|(name, _)| *name == file)?;
    Some(text)
}
