use std::path::Path;
use std::process::Command;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn passes(root: &Path, cache: Option<&Path>, home: &Path) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["fmt", "--check", "."])
        .current_dir(root)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS");
    _ = match cache {
        Some(dir) => command
            .env("RASP_CACHE_DIR", dir)
            .env_remove("RASP_NO_CACHE"),
        None => command.env("RASP_NO_CACHE", "1"),
    };
    let output = command.output().unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned()
            + &String::from_utf8_lossy(&output.stdout),
    )
}

const TWO: &str = "int f() {\n  g();\n  return 1;\n}\n";
const FOUR: &str = "BasedOnStyle: LLVM\nIndentWidth: 4\n";
const LLVM: &str = "BasedOnStyle: LLVM\n";

fn follows(config: &str, shared: &str) {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    write(&root, "src/a.cpp", TWO);
    write(&root, "src/.clang-format", config);
    write(&base, shared, LLVM);
    let cache = tempfile::tempdir().unwrap();
    for state in ["cold", "warm"] {
        let (code, text) = passes(&root, Some(cache.path()), &base);
        assert_eq!(code, Some(0), "{state} {config}: {text}");
    }
    write(&base, shared, FOUR);
    let (code, text) = passes(&root, None, &base);
    assert_eq!(code, Some(1), "without a cache {config}: {text}");
    let (code, text) = passes(&root, Some(cache.path()), &base);
    assert_eq!(code, Some(1), "after the edit {config}: {text}");
}

#[test]
fn an_edit_of_an_inherited_config_is_seen() {
    follows(
        "BasedOnStyle: InheritParentConfig=../../shared\n",
        "shared/.clang-format",
    );
}

#[test]
fn an_edit_of_an_inherited_config_is_seen_through_quotes_and_flow_style() {
    follows(
        "{ BasedOnStyle: \"InheritParentConfig=..\\x2f../shared\", ColumnLimit: 90 }\n",
        "shared/_clang-format",
    );
}

#[test]
fn an_edit_of_an_inherited_config_is_seen_in_a_section_for_one_language() {
    follows(
        "---\nLanguage: Java\nBasedOnStyle: LLVM\n---\nLanguage: Cpp\nBasedOnStyle: InheritParentConfig=../../shared\n...\n",
        "shared/.clang-format",
    );
}

#[test]
fn an_edit_of_a_config_two_steps_away_is_seen() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("project");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    write(&root, "a.cpp", TWO);
    write(
        &root,
        ".clang-format",
        "BasedOnStyle: InheritParentConfig=../one/deep\n",
    );
    write(
        &base,
        "one/deep/.clang-format",
        "BasedOnStyle: InheritParentConfig\n",
    );
    write(&base, "one/.clang-format", LLVM);
    let cache = tempfile::tempdir().unwrap();
    let (code, text) = passes(&root, Some(cache.path()), &base);
    assert_eq!(code, Some(0), "{text}");
    write(&base, "one/.clang-format", FOUR);
    let (code, text) = passes(&root, None, &base);
    assert_eq!(code, Some(1), "{text}");
    let (code, text) = passes(&root, Some(cache.path()), &base);
    assert_eq!(code, Some(1), "{text}");
}

#[test]
fn an_edit_of_an_inherited_config_is_seen_in_the_home_folder() {
    follows(
        "BasedOnStyle: InheritParentConfig=~/shared\n",
        "shared/.clang-format",
    );
}

#[cfg(unix)]
#[test]
fn folders_that_link_to_themselves_do_not_hang_the_cache() {
    use std::fmt::Write as _;

    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(base.join(".git")).unwrap();
    let languages = [("Cpp", "x"), ("Java", "y"), ("Proto", "z")];
    let mut config = String::new();
    for (language, link) in languages {
        std::os::unix::fs::symlink(".", base.join(link)).unwrap();
        _ = write!(
            config,
            "---\nLanguage: {language}\nBasedOnStyle: InheritParentConfig={link}\n"
        );
    }
    write(&base, ".clang-format", &config);
    write(&base, "a.cpp", TWO);
    let cache = tempfile::tempdir().unwrap();
    let started = std::time::Instant::now();
    let (code, _) = passes(&base, Some(cache.path()), &base);
    assert_eq!(code, Some(2));
    assert!(started.elapsed().as_secs() < 30);
}
