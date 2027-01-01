use std::path::{Path, PathBuf};

use super::{Script, build_id, words};

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn files_of(script: &Path) -> Vec<PathBuf> {
    let text = std::fs::read(script).unwrap();
    let mut files = Script::read(script, script, &text).files;
    files.sort();
    files.dedup();
    files
}

#[test]
fn a_start_script_names_the_program_behind_it() {
    let home = tempfile::tempdir().unwrap();
    let home = dunce::canonicalize(home.path()).unwrap();
    let script = home.join("kettle");
    let program = home.join("kettle.bin");
    write(&program, b"\0");
    for text in [
        "HERE=\"`dirname \"$WRAPPER\"`\"\nexec -a \"$0\" \"$HERE/kettle.bin\" \"$@\"\n",
        "HERE=\"$(dirname \"$(readlink -f \"$0\")\")\"\nexec \"$HERE/kettle.bin\" \"$@\"\n",
        "exec \"$(dirname \"$0\")/kettle.bin\" \"$@\"\n",
        "exec \"${0%/*}/kettle.bin\" \"$@\"\n",
        "NAME=kettle.bin\nHERE=$(pwd)\n$HERE/${NAME} -h | sed 's,/.*/,,'\n",
    ] {
        write(&script, format!("#!/bin/sh\n{text}").as_bytes());
        assert_eq!(files_of(&script), std::slice::from_ref(&program), "{text}");
    }
    let text = format!(
        "#!/bin/sh\nLIB={0}\nNAME=kettle.bin\n# exec {0}/other\nexec $LIB/$NAME \"$@\"\n",
        home.display().to_string().replace('\\', "/")
    );
    write(&script, text.as_bytes());
    write(&home.join("other"), b"\0");
    assert_eq!(files_of(&script), [program]);
}

#[test]
fn a_batch_file_names_the_program_behind_it() {
    let home = tempfile::tempdir().unwrap();
    let home = dunce::canonicalize(home.path()).unwrap();
    let script = home.join("kettle.cmd");
    let program = home.join("kettle.exe");
    write(&program, b"\0");
    for text in [
        "@\"%~dp0kettle.exe\" %*\r\n".to_owned(),
        "@ECHO off\r\nSETLOCAL\r\n\"%dp0%\\kettle.exe\" %*\r\n".to_owned(),
        format!("rem old.exe\r\n@\"{}\" %*\r\n", program.display()),
    ] {
        write(&script, text.as_bytes());
        assert_eq!(files_of(&script), std::slice::from_ref(&program), "{text}");
    }
}

#[test]
fn a_script_of_another_language_brings_what_runs_it() {
    let home = tempfile::tempdir().unwrap();
    let home = dunce::canonicalize(home.path()).unwrap();
    let python = home.join("python9");
    write(&python, b"\0");
    write(&home.join("leaves"), b"\0");
    let script = home.join("brew");
    let text = format!("#!{} -E\nopen(\"$HOME/leaves\")\n", python.display());
    write(&script, text.as_bytes());
    assert_eq!(files_of(&script), [python]);
}

#[test]
fn the_words_of_a_line_keep_their_quotes_apart() {
    assert_eq!(
        words("a='b c' \"d;e\" f\\ g|h", false),
        ["a", "b c", "d;e", "f g", "h"]
    );
    assert_eq!(
        words("x=$(a \"$(b c)\") d", false),
        ["x", "$of_a_command", "d", "a", "$of_a_command", "b", "c"]
    );
    assert_eq!(words("\"unclosed $(a", false).len(), 2);
}

#[cfg(unix)]
#[test]
fn a_snap_counts_with_the_revision_that_is_chosen() {
    let home = tempfile::tempdir().unwrap();
    let snaps = dunce::canonicalize(home.path()).unwrap();
    for revision in ["3301", "3302"] {
        std::fs::create_dir_all(snaps.join("kettle").join(revision)).unwrap();
    }
    let current = snaps.join("kettle/current");
    let chosen =
        |real: &str| super::chosen_by_snap(&snaps, Path::new("/snap/bin/kettle"), Path::new(real));
    std::os::unix::fs::symlink("3301", &current).unwrap();
    assert_eq!(chosen("/usr/bin/snap"), "3301");
    std::fs::remove_file(&current).unwrap();
    std::os::unix::fs::symlink("3302", &current).unwrap();
    assert_eq!(chosen("/usr/bin/snap"), "3302");
    assert_eq!(chosen("/usr/bin/kettle"), "");
}

#[test]
fn a_large_program_has_the_id_of_its_build_and_any_other_has_none() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("chrome");
    let large = |start: &[u8]| {
        write(&path, start);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_len(super::MOST_NOTED).unwrap();
    };
    let noted = |id: [u8; 20]| {
        let mut start = b"\x7fELF".to_vec();
        start.resize(700, 0);
        start.extend(4_u32.to_le_bytes());
        start.extend(20_u32.to_le_bytes());
        start.extend(b"\x03\0\0\0GNU\0");
        start.extend(id);
        start
    };
    large(&noted([7; 20]));
    assert_eq!(build_id(&path), Some(vec![7; 20]));
    large(&noted([8; 20]));
    assert_eq!(build_id(&path), Some(vec![8; 20]));
    large(b"\x7fELF");
    assert_eq!(build_id(&path), None);
    large(&noted([7; 20])[1..]);
    assert_eq!(build_id(&path), None);
    write(&path, &noted([7; 20]));
    assert_eq!(build_id(&path), None);
}
