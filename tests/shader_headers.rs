use std::path::Path;
use std::process::{Command, Output};

const SHADERS: &[(&str, &str)] = &[
    (
        "shaders/uniforms.sh",
        "/*\n * Shared parameters.\n */\n\nuniform vec4 u_params[2];\n\n#define u_time   u_params[0].x\n#define u_scale  u_params[1].x\n",
    ),
    (
        "shaders/common.sh",
        "#ifndef COMMON_SH\n#define COMMON_SH\nuniform vec4 u_color;\n\n#endif\n\n",
    ),
    (
        "shaders/fs_tint.sh",
        "$input v_texcoord0,   v_color0\n\n#include \"common.sh\"\n\nuniform vec4 u_tint;\n",
    ),
    (
        "shaders/sky.sh",
        "#include \"common.sh\"\n\nLight  sun = u_sun;\nBEGIN_X\nvec4  x;\n",
    ),
    (
        "shaders/fs_blur.sh",
        "#pragma include \"common.sh\"\n#define PI   3.14\nuniform  vec4 u_a;\n",
    ),
    (
        "shaders/shift.sh",
        "const  uint k = 1u << 3; // x\n#define A 1\nvoid main()\n{\n}\n",
    ),
    (
        "shaders/quote.sh",
        "uniform  vec4 u_a; /* x */\n/*\n * Say \"hi\"\n */\n#define A 1\nvec4 b;\n",
    ),
    (
        "shaders/noise.sh",
        "\n// Value noise.\nuniform vec4 u_seed;\n",
    ),
];

const SCRIPT: &str = "build() {\n  cat >probe.c <<EOF\n#include <stdio.h>\n#define A 1\nEOF\n}\n";

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

#[test]
fn shader_headers_named_like_shell_scripts_are_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("shaders")).unwrap();
    for (rel, text) in SHADERS {
        std::fs::write(root.join(rel), text).unwrap();
    }
    std::fs::write(root.join("probe.sh"), SCRIPT).unwrap();
    let lint = rasp(root, &["lint", "--output-format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&lint.stdout).unwrap();
    let mut found: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| finding["path"].as_str().unwrap())
        .collect();
    found.dedup();
    assert_eq!(found, ["probe.sh"], "{report}");
    assert_eq!(report["filesChecked"], 1, "{report}");
    let skipped = report["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), SHADERS.len(), "{report}");
    let fmt = rasp(root, &["fmt"]);
    assert!(
        fmt.status.success(),
        "{}{}",
        String::from_utf8_lossy(&fmt.stdout),
        String::from_utf8_lossy(&fmt.stderr)
    );
    for (rel, text) in SHADERS {
        assert_eq!(&std::fs::read_to_string(root.join(rel)).unwrap(), text);
    }
    assert_eq!(
        std::fs::read_to_string(root.join("probe.sh")).unwrap(),
        SCRIPT.replace("  cat", "\tcat")
    );
}

#[test]
fn a_script_that_writes_c_code_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("two words")).unwrap();
    let script = "echo $NAME\nsed -i '/#include <string>/a\\\n#include \"codec.h\"\n' $NAME\n";
    let files = [
        ("header.sh", script.to_owned()),
        ("two words/windows.sh", script.replace('\n', "\r\n")),
        (
            "comment.sh",
            "#define the folder\nroot=/tmp\nls $root/*.$NAME".to_owned(),
        ),
        (
            "argument.sh",
            "try_compile \"int x;\n#define A 1\nint a;\nint b;\nint c;\n\"\n".to_owned(),
        ),
        (
            "attached.sh",
            "cat >a.c<<EOF\n#include <stdio.h>\nint a;\nint b;\nint c;\nEOF\ncc a.c -o $NAME\n"
                .to_owned(),
        ),
    ];
    for (rel, text) in &files {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let lint = rasp(root, &["lint", "--output-format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&lint.stdout).unwrap();
    for (rel, _) in &files {
        assert!(
            report["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|finding| finding["path"] == *rel && finding["rule"] == "shellcheck/SC2148"),
            "{rel}: {report}"
        );
    }
}
