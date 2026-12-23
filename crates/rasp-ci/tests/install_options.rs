use rasp_ci::docker::{Config, analyse};

const RECORDED: &str = include_str!("data/options.tsv");
const RULES: [(&str, &str, &str); 2] = [
    ("dnf", "DL3041", "RUN dnf install -y"),
    ("pip", "DL3013", "RUN pip install --no-cache-dir"),
];

fn reports(rule: &str, run: &str) -> bool {
    analyse(&format!("FROM a:1\n{run}\n"), &Config::default())
        .finish(&[])
        .findings
        .iter()
        .any(|finding| finding.rule == rule)
}

#[test]
fn a_value_of_an_option_is_no_package() {
    let mut seen = 0;
    for line in RECORDED.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [tool, option, kind, ..] = fields[..] else {
            panic!("{line}");
        };
        let (_, rule, run) = RULES.iter().find(|(name, ..)| *name == tool).unwrap();
        let pinned = if tool == "pip" { "a==1.0" } else { "a-1.0" };
        let takes_value = kind == "value";
        let command = format!("{run} {option} word {pinned}");
        assert_eq!(reports(rule, &command), !takes_value, "{command}");
        if takes_value
            && !matches!(
                option,
                "-c" | "-e" | "-r" | "--constraint" | "--editable" | "--requirement"
            )
        {
            let command = format!("{run} {option} word a");
            assert!(reports(rule, &command), "{command}");
            let joined = format!("{run} {option}=word a");
            assert!(reports(rule, &joined), "{joined}");
        }
        seen += 1;
    }
    assert!(seen > 150, "{seen}");
}

#[test]
fn a_plugin_to_enable_is_no_package() {
    let run = "RUN dnf install -y --enableplugin foo";
    assert!(!reports("DL3041", &format!("{run} bar-1.0")));
    assert!(reports("DL3041", &format!("{run} bar")));
}

#[test]
fn a_value_joined_to_its_letter_leaves_the_package_alone() {
    for (rule, run, pinned) in [
        ("DL3041", "RUN dnf install -y -d1 -e0", "-1.0"),
        ("DL3041", "RUN dnf install -yxfoo", "-1.0"),
        ("DL3013", "RUN pip install --no-cache-dir -tdir", "==1"),
        ("DL3013", "RUN pip install --no-cache-dir -Ut dir", "==1"),
        ("DL3008", "RUN apt-get install -y -tstable", "=1"),
        ("DL3008", "RUN apt-get install -yt stable", "=1"),
    ] {
        assert!(reports(rule, &format!("{run} a")), "{run}");
        assert!(!reports(rule, &format!("{run} a{pinned}")), "{run}");
    }
}
