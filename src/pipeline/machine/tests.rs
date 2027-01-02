use super::{OF_ONE_RUN, in_code, in_scripts, is_of_the_ci, like_variables};

#[test]
fn every_way_to_read_a_variable_is_seen() {
    let ways = [
        "process.env.NAME",
        "process.env?.NAME",
        "import.meta.env.NAME",
        "process.env[ 'NAME']",
        "os.environ['NAME']",
        "os.environ.get(\"NAME\")",
        "os.environ.setdefault('NAME', '1')",
        "os.getenv('NAME')",
        "os.Getenv(\"NAME\")",
        "os.LookupEnv(\"NAME\")",
        "Environment.GetEnvironmentVariable(\"NAME\")",
        "ENV['NAME']",
        "ENV.fetch('NAME')",
        "ENV.key?('NAME')",
        "$_ENV['NAME']",
        "$_SERVER['NAME']",
        "$ENV{NAME}",
        "std::env::var(\"NAME\")",
        "std::env::var_os(\"NAME\")",
        "Deno.env.get('NAME')",
        "option_env!(\"NAME\")",
    ];
    for way in ways {
        let text = format!("a = {way};\n");
        let found: Vec<&str> = in_code(text.as_bytes()).collect();
        assert_eq!(found, ["NAME"], "{way}");
    }
    let others = "env.NAME env vars(NAME) process.envy ENV[key] v";
    assert_eq!(in_code(others.as_bytes()).count(), 0);
}

#[test]
fn a_file_that_reads_the_environment_in_another_way_names_every_variable_it_may_read() {
    for text in [
        "const { NAME, MORE: more = 1 } = process.env;",
        "import { env } from 'node:process';\nenv.NAME + env.MORE",
        "const all = process.env;\nall.NAME + all.MORE",
        "Bun.env.NAME + Bun.env.MORE",
        "from os import getenv as g\ng('NAME') + g('MORE')",
        "os.path.expandvars('$NAME/$MORE')",
        "printenv NAME MORE",
        "const name = \"NAME\"; os.Getenv(name); os.Getenv(\"MORE\")",
        "System.getenv().get(\"NAME\") + System.getenv().get(\"MORE\")",
        "ENV.values_at('NAME', 'MORE')",
        "ENV.fetch 'NAME', ENV.fetch('MORE')",
    ] {
        let found = like_variables(text.as_bytes());
        let found: Vec<&str> = found.filter(|name| *name != "ENV").collect();
        assert_eq!(found, ["NAME", "MORE"], "{text}");
    }
    assert_eq!(like_variables(b"const NAME = MORE;").count(), 0);
}

#[test]
fn a_script_names_its_variables_after_a_dollar() {
    let text = b"echo $ONE ${TWO:-1} $(THREE) $1 $$ $";
    let found: Vec<&str> = in_scripts(text).collect();
    assert_eq!(found, ["ONE", "TWO", "THREE"]);
}

#[test]
fn the_files_of_a_ci_system_are_known() {
    for name in [
        ".github/workflows/ci.yml",
        ".github/actions/tea/action.yaml",
        "../.gitlab-ci.yml",
        ".circleci/config.yml",
        "azure-pipelines.yml",
        "Jenkinsfile",
    ] {
        assert!(is_of_the_ci(name), "{name}");
    }
    for name in [
        ".github/actions/tea/brew.sh",
        "ci.yml",
        "workflows/ci.yml",
        "compose.yaml",
        "Makefile",
    ] {
        assert!(!is_of_the_ci(name), "{name}");
    }
    assert!(OF_ONE_RUN.is_sorted());
}
