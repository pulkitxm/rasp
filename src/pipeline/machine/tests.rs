use super::{in_code, in_scripts};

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
