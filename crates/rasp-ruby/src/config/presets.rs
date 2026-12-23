use super::path::join;

const ROOT: &str = "bundled:";

struct Preset {
    gem: &'static str,
    version: &'static str,
    files: &'static [(&'static str, &'static str)],
}

macro_rules! config {
    ($gem:literal, $($name:literal),+) => {
        &[$((
            concat!("config/", $name),
            include_str!(concat!("presets/", $gem, "/", $name)),
        )),+]
    };
}

const PRESETS: &[Preset] = &[
    Preset {
        gem: "rubocop-rails-omakase",
        version: "1.1.0",
        files: &[(
            "rubocop.yml",
            include_str!("presets/rubocop-rails-omakase.yml"),
        )],
    },
    Preset {
        gem: "standard",
        version: "1.57.0",
        files: config!(
            "standard",
            "base.yml",
            "ruby-1.8.yml",
            "ruby-1.9.yml",
            "ruby-2.0.yml",
            "ruby-2.1.yml",
            "ruby-2.2.yml",
            "ruby-2.3.yml",
            "ruby-2.4.yml",
            "ruby-2.5.yml",
            "ruby-2.6.yml",
            "ruby-2.7.yml",
            "ruby-3.0.yml",
            "ruby-3.1.yml",
            "ruby-3.2.yml",
            "ruby-3.3.yml",
            "ruby-3.4.yml"
        ),
    },
    Preset {
        gem: "standard-performance",
        version: "1.9.0",
        files: config!(
            "standard-performance",
            "base.yml",
            "ruby-1.8.yml",
            "ruby-1.9.yml",
            "ruby-2.0.yml",
            "ruby-2.1.yml",
            "ruby-2.2.yml"
        ),
    },
    Preset {
        gem: "standard-custom",
        version: "1.0.2",
        files: config!("standard-custom", "base.yml"),
    },
];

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
