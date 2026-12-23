use std::fmt::Write as _;

use super::*;

const HEX: &str = "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn a_file_is_looked_up_only_in_the_lists_that_may_name_it() {
    let dir = tempfile::tempdir().unwrap();
    let top = plain(dir.path()).unwrap();
    let names: Vec<String> = (0..1000).map(|at| format!("f{at}.sha256")).collect();
    let mut all = String::new();
    for (at, name) in names.iter().enumerate() {
        write(&top.join(name), &format!("{HEX}  src/f{at}.ts\n"));
        writeln!(all, "{HEX}  src/f{at}.ts").unwrap();
    }
    write(&top.join("SHA256SUMS"), &all);
    let names = names.iter().map(String::as_str).chain(["SHA256SUMS"]);
    let found: Lists = names.filter_map(|name| lists(&top, name)).collect();
    assert_eq!(found.lists.len(), 1001);
    let looked_at = |name: &str| found.that_may_name(&top.join(name)).count();
    let hits: usize = (0..1000)
        .map(|at| looked_at(&format!("src/f{at}.ts")))
        .sum();
    let others: usize = (0..1000)
        .map(|at| looked_at(&format!("src/g{at}.ts")))
        .sum();
    assert_eq!((hits, others), (2000, 0));
}

#[test]
fn the_lists_of_a_project_are_read_once() {
    let dir = tempfile::tempdir().unwrap();
    let top = plain(dir.path()).unwrap();
    std::fs::create_dir_all(top.join(".git")).unwrap();
    write(&top.join("SHA256SUMS"), &format!("{HEX}  src/a.ts\n"));
    write(&top.join("src/a.ts"), "let a = 1;\n");
    let (whole, folder) = (project(&top), node(&top.join("src"), DEPTH_WITHOUT_GIT));
    assert_eq!(beside(&top.join("src/a.ts")), Some(Keep::Listed));
    assert_eq!(beside(&top.join("src/b.ts")), None);
    assert!(Arc::ptr_eq(&whole, &project(&top)));
    assert!(Arc::ptr_eq(
        &folder,
        &node(&top.join("src"), DEPTH_WITHOUT_GIT)
    ));
}

#[test]
fn a_source_file_never_lists_others() {
    let known =
        "ts tsx js jsx mjs cjs py rs go java kt rb php c h cc cpp hpp cs swift css html vue";
    for ext in known.split(' ') {
        let name = format!("checksums.{ext}");
        assert!(is_common_code(ext.as_bytes()), "{ext}");
        assert!(!may_list_files(&name) && !is_index(&name), "{name}");
    }
    for ext in SIGNATURES.iter().chain(DIGESTS) {
        assert!(is_a_digest_or_signature(ext.as_bytes()), "{ext}");
        assert!(
            is_notable(format!("a.{}", ext.to_uppercase()).as_bytes()),
            "{ext}"
        );
    }
    let names = "dist Release SHA256SUMS .git a.js.sig shasum.txt a_b2sum CKSUMS checksum \
                 my-checksums-2.yml Manifest.md5 tagmanifest-sha256.txt MD5.txt a.spdx.json";
    for name in names.split_ascii_whitespace() {
        assert!(is_notable(name.as_bytes()), "{name}");
    }
}
