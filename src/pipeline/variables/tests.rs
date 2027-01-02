use super::{Counts, counts, in_percent_signs, in_scripts};

fn in_code(text: &[u8]) -> Vec<&str> {
    super::in_code(text, |_, _| None)
}

#[test]
fn a_file_that_takes_the_whole_environment_names_every_word_in_capitals() {
    for text in [
        "const { TEA } = process.env;",
        "const env = schema({ TEA: text }).parse(process.env);",
        "const all = process.env, house = all.TEA;",
        "const name = 'TEA'; process.env[name]",
        "import { env } from 'node:process'; env.TEA",
        "const { TEA } = import.meta.env;",
        "env = os.environ\nenv['TEA']",
        "name = 'TEA'\nos.environ[name]",
        "std::env::vars().find(|(name, _)| name == \"TEA\")",
        "for _, one := range os.Environ() { is(one, \"TEA\") }",
        "System.getenv().get(\"TEA\")",
        "name = \"TEA\"\nSystem.get_env(name)",
        "System.fetch_env!(\"TEA\")",
        "ProcessInfo.processInfo.environment[\"TEA\"]",
        "Platform.environment['TEA']",
        "std.process.getEnvVarOwned(all, \"TEA\")",
    ] {
        let found = in_code(text.as_bytes());
        assert!(found.contains(&"TEA"), "{text}: {found:?}");
    }
    for text in [
        "const TEA = process.env.HOUSE;",
        "const TEA = process.env?.HOUSE;",
        "const TEA = process.env['HOUSE'];",
        "TEA = os.environ.get('HOUSE')",
        "TEA = os.environ['HOUSE']",
        "const TEA = env; process.envelope",
        "TEA = invent()",
    ] {
        let found = in_code(text.as_bytes());
        assert!(!found.contains(&"TEA"), "{text}: {found:?}");
    }
}

#[test]
fn a_value_of_powershell_maven_and_bun_is_named() {
    for text in ["$env:TEA", "${env:TEA}", "${env.TEA}", "Bun.env.TEA"] {
        assert_eq!(in_code(text.as_bytes()), ["TEA"], "{text}");
    }
}

#[test]
fn scripts_ask_for_variables_without_a_dollar_too() {
    let text = b"printenv ONE; echo ${!TWO} ${#THREE}; [ -v FOUR ]";
    let mut found: Vec<&str> = in_scripts(text).collect();
    found.sort_unstable();
    assert_eq!(found, ["FOUR", "ONE", "THREE", "TWO"]);
    let text = b"<p style=\"width: 100%\">%ONE%</p> %TWO:~0,1% 5% x";
    let found: Vec<&str> = in_percent_signs(text).collect();
    assert_eq!(found, ["ONE", "TWO"]);
}

#[test]
fn what_belongs_to_one_shell_never_counts() {
    assert_eq!(counts("PATH"), Counts::Never);
    assert_eq!(counts("PWD"), Counts::Never);
    assert_eq!(counts("HOME"), Counts::InTheCommand);
    assert_eq!(counts("GIT_INDEX_FILE"), Counts::InTheCommand);
    assert_eq!(counts("RASP_TEA"), Counts::InTheCommand);
    assert_eq!(counts("GIT_COMMIT"), Counts::WhereItIsNamed);
    assert_eq!(counts("TEA"), Counts::WhereItIsNamed);
}
