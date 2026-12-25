use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use rasp_ruby::config::{
    Config, ConfigError, ConfigStore, Enabled, Environment, Map, Options, Unsupported, Value,
    cop_names,
};

const ARGUMENTS: [&[&str]; 3] = [
    &["lib", "a.rb", "docs/readme.md", "README.md", "bin/tool"],
    &[
        "sub/*.rb",
        "vendor/v.rb",
        "bin",
        "./spec/",
        "sub",
        ".hid/h.rb",
    ],
    &["lib/../lib", "Rakefile", ".git/x.rb", "Gemfile", "lib/*"],
];

fn quote(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 32 => _ = write!(out, "\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn dump_map(map: &Map, out: &mut String) {
    out.push('{');
    for (key, value) in map.iter().filter(|(key, _)| *key != "Description") {
        quote(key, out);
        out.push(':');
        dump(value, out);
        out.push(',');
    }
    out.push('}');
}

fn dump(value: &Value, out: &mut String) {
    match value {
        Value::Nil => out.push_str("nil"),
        Value::Bool(value) => _ = write!(out, "{value}"),
        Value::Int(number) => _ = write!(out, "{number}"),
        Value::Float(number) => _ = write!(out, "f{number}"),
        Value::Str(text) => quote(text, out),
        Value::Sym(name) => {
            out.push(':');
            quote(name, out);
        }
        Value::Regexp(regexp) => {
            out.push('r');
            quote(&regexp.to_string(), out);
        }
        Value::Array(items) => {
            out.push('[');
            for item in items {
                dump(item, out);
                out.push(',');
            }
            out.push(']');
        }
        Value::Map(map) => dump_map(map, out),
    }
}

fn describe(store: &ConfigStore, config: &Config, out: &mut String) -> Result<(), ConfigError> {
    for warning in config.warnings() {
        _ = writeln!(out, "warning {}", warning.trim_end().replace('\n', "\\n"));
    }
    for unsupported in config.unsupported() {
        match unsupported {
            Unsupported::Cop(name) => _ = writeln!(out, "unknown {name}"),
            Unsupported::Plugin(name) | Unsupported::RequiredFile(name) => {
                _ = writeln!(out, "extension {name}");
            }
            other => _ = writeln!(out, "left out {other}"),
        }
    }
    let source = config.target_ruby_source();
    _ = writeln!(out, "ruby {} {source}", config.target_ruby_version());
    _ = writeln!(out, "base {}", config.base_dir_for_path_parameters());
    out.push_str("AllCops ");
    dump_map(config.all_cops(), out);
    out.push('\n');
    let gems = config.gem_versions_in_target();
    for (name, gem) in gems.into_iter().flatten() {
        _ = writeln!(out, "gem {name} {}", gem.version.as_str());
    }
    let local = config.path_sourced_gems_in_target().unwrap_or_default();
    _ = writeln!(out, "local {}", local.join(" "));
    for cop in cop_names() {
        let state = config.status(cop);
        _ = write!(
            out,
            "{cop} {} {} ",
            state.is_true(),
            state == Enabled::Pending
        );
        dump_map(config.for_cop(cop).as_map(), out);
        out.push(' ');
        dump_map(config.for_badge(cop).as_map(), out);
        out.push('\n');
    }
    let files = store.target_files(&[])?;
    for file in &files {
        _ = writeln!(out, "file {}", file.display());
    }
    for arguments in ARGUMENTS {
        let paths: Vec<PathBuf> = arguments.iter().map(PathBuf::from).collect();
        for file in store.target_files(&paths)? {
            _ = writeln!(out, "explicit {arguments:?} {}", file.display());
        }
    }
    let step = files.len().div_ceil(25).max(1);
    for file in files.iter().step_by(step) {
        let own = match store.for_file(file) {
            Ok(own) => own,
            Err(error) => {
                _ = writeln!(out, "relevant {} error {}", file.display(), kind(&error));
                continue;
            }
        };
        let skipped: Vec<&str> = cop_names()
            .filter(|cop| !own.cop_relevant_file(cop, file))
            .collect();
        let camel = own.allowed_camel_case_file(file);
        _ = writeln!(
            out,
            "relevant {} {camel} {}",
            file.display(),
            skipped.join(" ")
        );
    }
    Ok(())
}

fn kind(error: &ConfigError) -> &'static str {
    match error {
        ConfigError::NotFound(_) | ConfigError::MissingGem(_) => "not-found",
        ConfigError::Syntax(_) => "syntax",
        ConfigError::Invalid(_) => "invalid",
        ConfigError::Unsupported(_) => "unsupported",
    }
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let list = std::fs::read_to_string(arguments.next().unwrap()).unwrap();
    let out_dir = PathBuf::from(arguments.next().unwrap());
    let options = Options {
        force_exclusion: std::env::var_os("FORCE_EXCLUSION").is_some(),
        ..Options::default()
    };
    for line in list.lines() {
        let (name, dir) = line.split_once('\t').unwrap();
        let store = ConfigStore::new(Path::new(dir), options.clone(), Environment::from_process());
        let mut out = String::new();
        let result = store
            .for_pwd()
            .and_then(|config| describe(&store, &config, &mut out));
        if let Err(error) = result {
            _ = writeln!(
                out,
                "error {} {}",
                kind(&error),
                error.message().replace('\n', "\\n")
            );
        }
        let mut file = std::fs::File::create(out_dir.join(name)).unwrap();
        file.write_all(out.as_bytes()).unwrap();
    }
}
