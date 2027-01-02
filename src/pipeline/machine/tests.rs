use super::{OF_ONE_RUN, in_code, in_scripts, is_of_the_ci, on_processor};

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

#[test]
fn the_same_tools_on_another_processor_are_another_machine() {
    let seen = b"one clang for both";
    let keys = ["aarch64", "x86_64"].map(|name| on_processor(name, seen));
    assert_ne!(keys[0], keys[1]);
    assert_eq!(keys[0], on_processor("aarch64", seen));
}
