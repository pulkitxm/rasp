use std::path::Path;

use super::ConfigError;
use super::path::{basename, join};

pub(super) fn is_remote(uri: &str) -> bool {
    uri.starts_with("http://") || uri.starts_with("https://")
}

fn split(uri: &str) -> (&str, &str, &str) {
    let host = uri.find("://").map_or(0, |at| at + 3);
    let path = uri[host..]
        .find(['/', '?', '#'])
        .map_or(uri.len(), |at| host + at);
    let end = uri[path..]
        .find(['?', '#'])
        .map_or(uri.len(), |at| path + at);
    (&uri[..path], &uri[path..end], &uri[end..])
}

pub(super) fn relative(uri: &str, file: &str) -> String {
    let (host, path, rest) = split(uri);
    let file = file.strip_prefix("./").unwrap_or(file);
    let dir = path.rfind('/').map_or(path, |at| &path[..at]);
    format!("{host}{dir}/{file}{rest}")
}

pub(super) fn cached(uri: &str, cache_root: Option<&str>) -> Result<String, ConfigError> {
    let name = basename(split(uri).1);
    let lower = name.to_ascii_lowercase();
    let stem = [".yml", ".yaml"]
        .iter()
        .find(|suffix| lower.ends_with(**suffix))
        .map_or(name, |suffix| &name[..name.len() - suffix.len()]);
    let mut end = stem.len().min(217);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let file = format!("{}-{}.yml", &stem[..end], md5(uri.as_bytes()));
    cache_root.map(|root| join(root, &file)).filter(|path| Path::new(path).is_file()).ok_or_else(
        || {
            ConfigError::Unsupported(format!(
                "the remote configuration {uri} is not in RuboCop's cache, and nothing is downloaded"
            ))
        },
    )
}

pub(super) fn md5(input: &[u8]) -> String {
    const SHIFTS: [[u32; 4]; 4] = [
        [7, 12, 17, 22],
        [5, 9, 14, 20],
        [4, 11, 16, 23],
        [6, 10, 15, 21],
    ];
    let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    let mut message = input.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend((input.len() as u64 * 8).to_le_bytes());
    for block in message.as_chunks::<64>().0 {
        let words: Vec<u32> = block
            .as_chunks()
            .0
            .iter()
            .map(|word| u32::from_le_bytes(*word))
            .collect();
        let [mut a, mut b, mut c, mut d] = state;
        for round in 0..64 {
            let (mix, word) = match round / 16 {
                0 => ((b & c) | (!b & d), round),
                1 => ((d & b) | (!d & c), (5 * round + 1) % 16),
                2 => (b ^ c ^ d, (3 * round + 5) % 16),
                _ => (c ^ (b | !d), (7 * round) % 16),
            };
            let constant = (((round + 1) as f64).sin().abs() * 4_294_967_296.0) as u32;
            let sum = a
                .wrapping_add(mix)
                .wrapping_add(constant)
                .wrapping_add(words[word]);
            (a, d, c) = (d, c, b);
            b = b.wrapping_add(sum.rotate_left(SHIFTS[round / 16][round % 4]));
        }
        for (total, part) in state.iter_mut().zip([a, b, c, d]) {
            *total = total.wrapping_add(part);
        }
    }
    state
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
