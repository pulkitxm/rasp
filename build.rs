use std::collections::BTreeMap;
use std::error::Error;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::Value;

#[cfg(feature = "spell")]
#[path = "src/spell/hash.rs"]
mod hash;

const SOURCE: &str = "data/languages.json";
const RESERVE: &str = "src/reserve.c";
const LICENSES: &str = "THIRD-PARTY-LICENSES.txt";
const DROP_UNWIND_TABLES: &str = "SECTIONS
{
  /DISCARD/ : {
    *(EXCLUDE_FILE(*crtbegin*.o *crtend*.o) .eh_frame .gcc_except_table .gcc_except_table.*)
  }
}
INSERT BEFORE .text;
";

fn strings(def: &Value, key: &str) -> Vec<String> {
    def.get(key)
        .and_then(Value::as_array)
        .map_or_default(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
}

fn pairs(def: &Value, key: &str) -> Vec<(String, String)> {
    def.get(key)
        .and_then(Value::as_array)
        .map_or_default(|items| {
            items
                .iter()
                .filter_map(Value::as_array)
                .filter_map(|pair| match pair.as_slice() {
                    [Value::String(open), Value::String(close)] => {
                        Some((open.clone(), close.clone()))
                    }
                    _ => None,
                })
                .collect()
        })
}

fn longest_first(mut items: Vec<(String, String)>) -> Vec<(String, String)> {
    items.sort_by(|a, b| {
        let a_len = a.0.len().max(a.1.len());
        let b_len = b.0.len().max(b.1.len());
        b_len.cmp(&a_len)
    });
    items
}

fn flag(def: &Value, key: &str) -> bool {
    def.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn list(items: &[String]) -> String {
    let mut out = String::from("&[");
    for item in items {
        for part in ["\"", item.as_str(), "\","] {
            out.push_str(part);
        }
    }
    out.push(']');
    out
}

fn pair_list(items: &[(String, String)]) -> String {
    let mut out = String::from("&[");
    for (open, close) in items {
        for part in ["(\"", open.as_str(), "\",\"", close.as_str(), "\"),"] {
            out.push_str(part);
        }
    }
    out.push(']');
    out
}

fn entry(key: &str, def: &Value) -> String {
    let name = def.get("name").and_then(Value::as_str).unwrap_or(key);
    let multi = pairs(def, "multi_line_comments");
    let nested = pairs(def, "nested_comments");
    let quotes = longest_first(pairs(def, "quotes"));
    let verbatim = longest_first(pairs(def, "verbatim_quotes"));
    let doc = pairs(def, "doc_quotes");
    let any_multi: Vec<(String, String)> = multi.iter().chain(&nested).cloned().collect();
    let important: Vec<String> = quotes
        .iter()
        .chain(&doc)
        .chain(&multi)
        .chain(&nested)
        .map(|(open, _)| open.clone())
        .chain(strings(def, "important_syntax"))
        .collect();
    format!(
        "Definition{{key:\"{key}\",name:\"{name}\",line_comments:{},multi_line_comments:{},nested_comments:{},any_multi_line_comments:{},quotes:{},verbatim_quotes:{},doc_quotes:{},important_syntax:{},nested:{},literate:{},extensions:{}}},\n",
        list(&strings(def, "line_comment")),
        pair_list(&multi),
        pair_list(&nested),
        pair_list(&any_multi),
        pair_list(&quotes),
        pair_list(&verbatim),
        pair_list(&doc),
        list(&important),
        flag(def, "nested"),
        flag(def, "literate"),
        list(&strings(def, "extensions")),
    )
}

fn lookup(
    table: &str,
    names: impl IntoIterator<Item = (String, usize)>,
) -> Result<String, Box<dyn Error>> {
    let mut sorted: BTreeMap<String, usize> = BTreeMap::new();
    for (name, language) in names {
        _ = sorted.entry(name).or_insert(language);
    }
    pairs_table(table, sorted)
}

fn pairs_table(
    table: &str,
    entries: impl IntoIterator<Item = (String, usize)>,
) -> Result<String, Box<dyn Error>> {
    let mut out = format!("static {table}: &[(&str, u16)] = &[");
    for (name, language) in entries {
        if name.contains(['\\', '"']) {
            return Err(format!("{name} needs an escape in {table}").into());
        }
        for part in ["(\"", &name, "\",", &language.to_string(), "),"] {
            out.push_str(part);
        }
    }
    out.push_str("];\n");
    Ok(out)
}

fn lookups(languages: &BTreeMap<String, Value>) -> Result<String, Box<dyn Error>> {
    let every = |list: &str| -> Vec<(String, usize)> {
        languages
            .values()
            .enumerate()
            .flat_map(|(at, def)| strings(def, list).into_iter().map(move |name| (name, at)))
            .collect()
    };
    let names: Vec<(String, &String, usize)> = languages
        .iter()
        .enumerate()
        .map(|(at, (key, def))| {
            let name = def.get("name").and_then(Value::as_str).unwrap_or(key);
            (name.to_owned(), key, at)
        })
        .collect();
    let mut out = String::new();
    for (table, list) in [
        ("EXTENSIONS", "extensions"),
        ("FILENAMES", "filenames"),
        ("MIMES", "mime"),
        ("SHEBANGS", "shebangs"),
    ] {
        out.push_str(&lookup(table, every(list))?);
    }
    out.push_str(&pairs_table("PATH_SUFFIXES", every("path_suffixes"))?);
    out.push_str(&pairs_table("ENVS", every("env"))?);
    out.push_str(&lookup(
        "KEYS",
        names.iter().map(|(_, key, at)| ((*key).clone(), *at)),
    )?);
    out.push_str(&lookup(
        "NAMES",
        names
            .iter()
            .flat_map(|(name, key, at)| [(name.clone(), *at), ((*key).clone(), *at)]),
    )?);
    out.push_str(&lookup(
        "LOWER_NAMES",
        names.iter().map(|(name, _, at)| (name.to_lowercase(), *at)),
    )?);
    Ok(out)
}

#[cfg(feature = "spell")]
fn edit(typo: &str, correction: &str) -> Result<String, Box<dyn Error>> {
    let shared = |pairs: &mut dyn Iterator<Item = (u8, u8)>| {
        pairs.take_while(|(a, b)| a == b && a.is_ascii()).count()
    };
    let start = shared(&mut typo.bytes().zip(correction.bytes()));
    let rest = |word: &str| word.get(start..).unwrap_or_default().to_owned();
    let (typo, correction) = (rest(typo), rest(correction));
    let end = shared(&mut typo.bytes().rev().zip(correction.bytes().rev()));
    let middle = correction
        .get(..correction.len() - end)
        .ok_or("the shared end is not a character boundary")?;
    let mut edit = String::new();
    for shared in [start, end] {
        edit.push(char::from(b'0' + u8::try_from(shared)?));
    }
    edit.push_str(middle);
    Ok(edit)
}

#[cfg(feature = "spell")]
fn write_dictionary(out: &Path) -> Result<(), Box<dyn Error>> {
    let words = &typos_dict::WORD;
    let mut entries: Vec<(String, &[&str])> = words
        .map
        .entries()
        .map(|(typo, corrections)| (typo.convert().to_folded_case(), *corrections))
        .collect();
    entries.sort_unstable();
    let mut text = String::from("\n");
    let mut slots = vec![0_u32; 1 << hash::SLOT_BITS];
    for (typo, corrections) in entries {
        let offset = u32::try_from(text.len())?;
        if offset >> hash::OFFSET_BITS != 0 {
            return Err("the spelling dictionary outgrew the offsets in its index".into());
        }
        let hash::Place { slot, tag } = hash::place(&typo);
        let (before, from) = slots.split_at_mut(usize::try_from(slot)?);
        *from
            .iter_mut()
            .chain(before)
            .find(|entry| **entry == 0)
            .ok_or("the spelling dictionary outgrew its index")? =
            (tag << hash::OFFSET_BITS) | offset;
        if corrections.is_empty() {
            return Err(format!("{typo} has no correction").into());
        }
        text.push_str(&typo);
        for correction in corrections {
            text.push(' ');
            text.push_str(&edit(&typo, correction)?);
        }
        text.push('\n');
    }
    let slots: Vec<u8> = slots.into_iter().flat_map(u32::to_le_bytes).collect();
    std::fs::write(
        out.join("spelling.rs"),
        format!(
            "const WORD_LENGTHS: std::ops::RangeInclusive<usize> = {:?};\n",
            words.range
        ),
    )?;
    std::fs::write(out.join("spelling.txt"), text)?;
    std::fs::write(out.join("spelling.bin"), slots)?;
    Ok(())
}

fn is(key: &str, value: &str) -> bool {
    std::env::var(key).is_ok_and(|found| found == value)
}

fn is_linked_by_another_program() -> bool {
    let flags = std::env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    std::env::var_os("RUSTC_LINKER").is_some()
        || ["linker", "-ld"].iter().any(|part| flags.contains(part))
}

fn drop_unwind_tables(out: &Path) -> Result<(), Box<dyn Error>> {
    let is_musl = is("CARGO_CFG_TARGET_ENV", "musl");
    if is_musl || !is_linked_by_another_program() {
        let script = out.join("drop-unwind-tables.ld");
        std::fs::write(&script, DROP_UNWIND_TABLES)?;
        println!("cargo:rustc-link-arg-bins=-Wl,-T,{}", script.display());
    }
    if is_musl {
        println!("cargo:rustc-link-arg-bins=-Wl,--no-eh-frame-hdr");
    }
    Ok(())
}

fn linker_of_rust() -> Option<PathBuf> {
    let asked = std::process::Command::new(std::env::var_os("RUSTC")?)
        .args(["--print", "sysroot"])
        .output()
        .ok()?;
    let sysroot = PathBuf::from(String::from_utf8(asked.stdout).ok()?.trim());
    let host = std::env::var("HOST").ok()?;
    let folder = sysroot.join("lib/rustlib").join(host).join("bin/gcc-ld");
    folder.join("ld.lld").exists().then_some(folder)
}

fn fold_equal_functions() {
    if is_linked_by_another_program() {
        return;
    }
    if let Some(folder) = linker_of_rust() {
        println!("cargo:rustc-link-arg-bins=-B{}", folder.display());
        println!("cargo:rustc-link-arg-bins=-fuse-ld=lld");
        println!("cargo:rustc-link-arg-bins=-Wl,--icf=all");
    }
}

fn write_licenses(target: &Path) -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed={LICENSES}");
    let file = std::fs::File::create(target.join("licenses.gz"))?;
    let mut packed = flate2::write::GzEncoder::new(file, flate2::Compression::best());
    packed.write_all(&std::fs::read(LICENSES)?)?;
    drop(packed.finish()?);
    Ok(())
}

fn drop_unused_frameworks() {
    if std::env::var("CARGO_CFG_TARGET_VENDOR").is_ok_and(|vendor| vendor == "apple") {
        println!("cargo:rustc-link-arg-bins=-Wl,-dead_strip_dylibs");
    }
}

fn start_without_relocating() {
    let is_static = std::env::var("CARGO_CFG_TARGET_FEATURE")
        .is_ok_and(|features| features.split(',').any(|feature| feature == "crt-static"));
    if is("CARGO_CFG_TARGET_OS", "linux")
        && is("CARGO_CFG_TARGET_ENV", "gnu")
        && is("PROFILE", "release")
        && !is_static
    {
        println!("cargo:rustc-link-arg-bins=-no-pie");
    }
}

fn reserve_no_space_under_a_limit() {
    println!("cargo:rerun-if-changed={RESERVE}");
    if is("CARGO_CFG_TARGET_OS", "linux") && is("CARGO_CFG_TARGET_ENV", "gnu") {
        cc::Build::new()
            .file(RESERVE)
            .flag_if_supported("-Wno-prio-ctor-dtor")
            .link_lib_modifier("+whole-archive")
            .compile("reserve");
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    drop_unused_frameworks();
    reserve_no_space_under_a_limit();
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-changed=src/spell/hash.rs");
    let text = std::fs::read_to_string(SOURCE)?;
    let json: Value = serde_json::from_str(&text)?;
    let languages: BTreeMap<String, Value> = json
        .get("languages")
        .and_then(Value::as_object)
        .ok_or("languages.json has no languages table")?
        .iter()
        .map(|(key, def)| (key.clone(), def.clone()))
        .collect();
    let mut out = String::from("&[\n");
    for (key, def) in &languages {
        out.push_str(&entry(key, def));
    }
    out.push(']');
    let target = PathBuf::from(std::env::var("OUT_DIR")?);
    std::fs::write(target.join("languages.rs"), out)?;
    write_licenses(&target)?;
    std::fs::write(target.join("language_lookup.rs"), lookups(&languages)?)?;
    #[cfg(feature = "spell")]
    write_dictionary(&target)?;
    start_without_relocating();
    if is("CARGO_CFG_TARGET_OS", "linux") && is("PROFILE", "release") {
        fold_equal_functions();
        drop_unwind_tables(&target)?;
    }
    Ok(())
}
