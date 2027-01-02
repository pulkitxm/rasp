#[path = "support/project.rs"]
mod project;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use project::Project;

const SHOW: &str = r#"
[tasks.show]
run = "cat said.txt"
env_file = ".env"
cache = false
"#;

fn shown(env: &str, said: &str) -> String {
    let project = Project::new(SHOW);
    project.write(".env", env);
    project.write("said.txt", said);
    let report = project.beside("report.json");
    let report = format!("--report=json={}", report.display());
    let text = project.passes(&["run", "show", &report]);
    let kept = std::fs::read_to_string(project.beside("report.json")).unwrap();
    let kept: serde_json::Value = serde_json::from_str(&kept).unwrap();
    assert!(kept.to_string().contains("***"), "{kept}");
    text + &kept.to_string()
}

#[test]
fn a_value_is_hidden_in_every_way_that_tools_write_it() {
    let said = shown(
        "TOKEN=\"it's a p@ss/w&rd=<\u{e9}>\"\n",
        &[
            r#""it's a p@ss\/w&rd=<\u00e9>""#,
            "\"it's a p@ss/w\\u0026rd=\\u003c\u{e9}\\u003e\"",
            "it%27s+a+p%40ss%2Fw%26rd%3D%3C%C3%A9%3E",
            "it's%20a%20p%40ss%2fw%26rd%3d%3c%c3%a9%3e",
            "it's%20a%20p@ss/w&rd=%3C%C3%A9%3E",
            "+ : 'it'\\''s a p@ss/w&rd=<\u{e9}>'",
            "+ : 'it'\"'\"'s a p@ss/w&rd=<\u{e9}>'",
            "it\\'s\\ a\\ p@ss/w\\&rd=\\<\u{e9}\\>",
            "it&#39;s a p@ss/w&amp;rd=&lt;\u{e9}&gt;",
            "69742773206120704073732f772672643d3cc3a93e",
            "69742773206120704073732F772672643D3CC3A93E",
        ]
        .join("\n"),
    );
    for part in ["ss/", "ss\\/", "ss%2", "rd", "7372", "7264"] {
        assert!(!said.contains(part), "{part} is in {said}");
    }
}

#[test]
fn a_value_with_colors_in_it_is_hidden() {
    let said = shown(
        "TOKEN=first-middle-last\n",
        "a first-\u{1b}[01;31m\u{1b}[Kmiddle\u{1b}[m\u{1b}[K-last b\n\u{1b}[1mfirst-middle-last\u{1b}[0m c\n",
    );
    for part in ["first", "middle", "last"] {
        assert!(!said.contains(part), "{part} is in {said}");
    }
    assert!(said.contains(" b\n"), "{said}");
}

#[test]
fn a_value_in_base64_over_several_lines_is_hidden() {
    let lines: String = (0..8_u8)
        .map(|line| {
            let bytes: Vec<u8> = (0..48_u8)
                .map(|at| line.wrapping_mul(31) ^ at.wrapping_mul(7))
                .collect();
            BASE64_STANDARD.encode(bytes) + "\n"
        })
        .collect();
    for width in [64, 76] {
        let encoded = BASE64_STANDARD.encode(format!("user:{lines}"));
        let wrapped: Vec<&str> = encoded
            .as_bytes()
            .chunks(width)
            .map(|line| std::str::from_utf8(line).unwrap())
            .collect();
        let said = shown(&format!("KEY=\"{lines}\"\n"), &wrapped.join("\n"));
        let later = encoded.get(12..).unwrap().as_bytes();
        for part in later.windows(12) {
            let part = std::str::from_utf8(part).unwrap();
            assert!(!said.contains(part), "{part} is in {said}");
        }
    }
}

#[test]
fn a_very_long_value_is_hidden_in_base64_too() {
    let mut state = 7_u32;
    let value: String = (0..60_000)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            char::from(b'a' + u8::try_from((state >> 16) % 26).unwrap())
        })
        .collect();
    let encoded = BASE64_STANDARD.encode(&value);
    let wrapped: Vec<&str> = encoded
        .as_bytes()
        .chunks(76)
        .map(|line| std::str::from_utf8(line).unwrap())
        .collect();
    let said = shown(
        &format!("KEY={value}\n"),
        &format!("{value}\n{encoded}\n{}\n", wrapped.join("\n")),
    );
    assert!(said.len() < 12_000, "{} bytes", said.len());
    let part = encoded.get(4000..4012).unwrap();
    assert!(!said.contains(part), "{said}");
}
