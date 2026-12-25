use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::{env, panic};

use rasp_ruby::comment_config::CommentConfig;
use rasp_ruby::config::{Config, ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::{CopDef, Options, Status};
use rasp_ruby::cops;
use rasp_ruby::file::SourceFile;
use rasp_ruby::parse::parse;
use rasp_ruby::source::Source;
use rasp_ruby::team::{CopResult, investigate};
use rasp_ruby::util::{inspect, inspect_binary};

fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn run(path: &str, config: &Config, defs: &[&'static CopDef]) -> Option<Vec<String>> {
    let raw = fs::read_to_string(path).ok()?;
    let src = Source::decode(path, raw.into_bytes()).ok()?;
    let parsed = parse(&src, config.target_ruby_version());
    if !parsed.is_valid() {
        return None;
    }
    let file = SourceFile::new(&src, Some(&parsed.tree), &parsed.tokens, &parsed.comments);
    let comments = CommentConfig::new(&file, config.registry(), config);
    let options = Options {
        autocorrect: true,
        ..Options::default()
    };
    let mut out = Vec::new();
    for result in investigate(&file, defs, config, &comments, options) {
        let CopResult {
            offenses,
            corrector,
            ..
        } = result;
        let mut text = Vec::new();
        for o in offenses {
            let status = match o.status {
                Status::Corrected => "cor",
                Status::Disabled => "dis",
                Status::Uncorrected => "unc",
                Status::Unsupported => "uns",
            };
            let message = if src.binary().is_some() && !o.message.is_ascii() {
                inspect_binary(o.message.as_bytes())
            } else {
                inspect(&o.message)
            };
            text.push(format!(
                "{}:{} {}-{} {status} {}\n",
                o.line, o.column, o.begin, o.end, message
            ));
        }
        if !corrector.is_empty() {
            let fixed = corrector.process();
            if env::var_os("SHOW").is_some() {
                fs::write(env::var_os("SHOW").expect("path"), &fixed).expect("write");
            }
            let binary: Option<Vec<u8>> = src
                .binary()
                .map(|_| fixed.chars().map(|c| c as u8).collect());
            let (length, bytes) = binary.as_deref().map_or_else(
                || (fixed.chars().count(), fixed.as_bytes()),
                |bytes| (bytes.len(), bytes),
            );
            text.push(format!("fixed {length} {}\n", crc32(bytes)));
        }
        out.push(text.concat());
    }
    Some(out)
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let options = ConfigOptions {
        config: Some(PathBuf::from(&args[1])),
        ..ConfigOptions::default()
    };
    let config = ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .expect("config");
    let list = fs::read_to_string(&args[2]).expect("list");
    let defs: Vec<_> = cops::ported_for(&config)
        .filter(|def| {
            args[4]
                .split(',')
                .any(|name| name == def.name || (name.ends_with('/') && def.name.starts_with(name)))
        })
        .collect();
    let mut files: Vec<_> = defs
        .iter()
        .map(|def| {
            let path = format!("{}/{}", args[3], def.name.replace('/', "_"));
            BufWriter::new(File::create(path).expect("create"))
        })
        .collect();
    let mut skipped = BufWriter::new(File::create(format!("{}/skipped", args[3])).expect("create"));
    for path in list.lines() {
        let result = panic::catch_unwind(|| run(path, &config, &defs));
        match result {
            Ok(Some(results)) => {
                for (file, text) in files.iter_mut().zip(results) {
                    if !text.is_empty() {
                        write!(file, "=== {path}\n{text}").expect("write");
                    }
                }
            }
            Ok(None) => writeln!(skipped, "{path}").expect("write"),
            Err(_) => writeln!(skipped, "{path} PANIC").expect("write"),
        }
    }
}
