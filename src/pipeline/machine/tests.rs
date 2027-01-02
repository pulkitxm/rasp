use super::{Names, OF_ONE_RUN, READ_BY_TOOLS, Read, add_read, in_scripts, is_of_the_ci, reads};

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
        "Bun.env.NAME",
        "Deno.env.has('NAME')",
        "os.environ.pop('NAME', None)",
        "os.environb[b'NAME']",
        "click.option('--tea', envvar='NAME')",
        "ENV.has_key?('NAME')",
        "ENV.include?('NAME')",
        "`env:\"NAME\"`",
        "#[arg(long, env = \"NAME\")]",
        "Platform.environment['NAME']",
        "ProcessInfo.processInfo.environment[\"NAME\"]",
        "System.getenv()[\"NAME\"]",
        "System.getenv().get(\"NAME\")",
        "$env:NAME",
    ];
    for way in ways {
        let text = format!("a = {way};\n");
        let found: Vec<Read<'_>> = reads(text.as_bytes()).collect();
        assert_eq!(found, [Read::Named("NAME")], "{way}");
    }
    let others = "env.NAME env vars(NAME) process.envy ENV[key] v";
    assert_eq!(reads(others.as_bytes()).count(), 0);
}

#[test]
fn a_file_that_takes_the_whole_environment_reads_each_name_in_it() {
    let ways = [
        "const { TEA = 1, NAME: kind } = process.env;",
        "const {\n  TEA,\n  NAME,\n} = process.env;",
        "if ('TEA' in process.env || 'NAME' in process.env) {}",
        "import { env } from 'node:process';\nenv.TEA + env.NAME",
        "const all = process.env;\nall.TEA + all.NAME",
        "const at = (key) => process.env[key];\nat('TEA') + at('NAME')",
        "import { TEA, NAME } from '$env/static/private';",
        "if 'TEA' in os.environ and 'NAME' not in os.environ: pass",
        "const all = Platform.environment; all['TEA'] + all['NAME']",
    ];
    for way in ways {
        let mut names = Names::new();
        add_read(&mut names, way.as_bytes());
        assert!(
            ["NAME", "TEA"].iter().all(|name| names.contains(*name)),
            "{way}: {names:?}"
        );
    }
    let mut names = Names::new();
    add_read(&mut names, b"const NAME = process.env.TEA; // environment");
    assert_eq!(names.into_iter().collect::<Vec<_>>(), ["TEA"]);
}

#[test]
fn a_script_names_its_variables_after_a_dollar() {
    let text = b"echo $ONE ${TWO:-1} $(THREE) $1 $$ $";
    let found: Vec<&str> = in_scripts(text).collect();
    assert_eq!(found, ["ONE", "TWO", "THREE"]);
    let text = b"${#ONE} ${!TWO}\nprintenv THREE\n[[ -v FOUR ]]\nifdef FIVE\nifndef SIX\n";
    let found: Vec<&str> = in_scripts(text).collect();
    assert_eq!(found, ["ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX"]);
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
    assert!(READ_BY_TOOLS.is_sorted());
}
