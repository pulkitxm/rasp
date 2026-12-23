#![cfg(feature = "sql")]

use std::path::Path;
use std::process::{Command, Output};

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (rel, text) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn lint(root: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn unparsed(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .chain(String::from_utf8_lossy(&output.stderr).lines())
        .filter(|line| line.contains("could not be parsed"))
        .map(str::to_owned)
        .collect()
}

const PRISMA_SCHEMA: &str =
    "datasource db {\n  provider = \"postgresql\"\n  url      = env(\"DATABASE_URL\")\n}\n";

const PRISMA_MIGRATION: &str = "-- CreateIndex\nCREATE UNIQUE INDEX \"GithubToken_userId_key\" ON \"GithubToken\"(\"userId\");\n\n-- AddForeignKey\nALTER TABLE \"GithubToken\" ADD CONSTRAINT \"GithubToken_userId_fkey\" FOREIGN KEY (\"userId\") REFERENCES \"User\"(\"id\") ON DELETE RESTRICT ON UPDATE CASCADE;\n";

const MYSQL_DUMP: &str = "--\n-- Estrutura da tabela \"estado\"\n--\n\nCREATE TABLE `estado` (\n  `id` int(11) NOT NULL,\n  `nome` varchar(75) DEFAULT NULL,\n  `uf` varchar(2) DEFAULT NULL\n) ENGINE=InnoDB DEFAULT CHARSET=utf8;\n";

const POSTGRES_FUNCTION: &str = "CREATE FUNCTION touch() RETURNS trigger AS $$\nBEGIN\n    NEW.updated_at = now();\n    RETURN NEW;\nEND;\n$$ LANGUAGE plpgsql;\n";

#[test]
fn prisma_migrations_are_read_as_the_database_of_the_schema() {
    let dir = project(&[
        ("prisma/schema.prisma", PRISMA_SCHEMA),
        (
            "prisma/migrations/20230312122749_add_github_token/migration.sql",
            PRISMA_MIGRATION,
        ),
    ]);
    let output = lint(dir.path());
    assert_eq!(unparsed(&output), Vec::<String>::new(), "{output:?}");
}

#[test]
fn a_mysql_dump_in_a_mysql_folder_is_read_as_mysql() {
    let dir = project(&[("MySQL/estado.sql", MYSQL_DUMP)]);
    let output = lint(dir.path());
    assert_eq!(unparsed(&output), Vec::<String>::new(), "{output:?}");
}

#[test]
fn a_mysql_dump_anywhere_is_read_as_mysql_by_its_text() {
    let dir = project(&[("data/estado.sql", MYSQL_DUMP)]);
    let output = lint(dir.path());
    assert_eq!(unparsed(&output), Vec::<String>::new(), "{output:?}");
}

#[test]
fn drizzle_migrations_are_read_as_the_dialect_of_its_config() {
    let dir = project(&[
        (
            "drizzle.config.ts",
            "export default { schema: './src/schema.ts', out: './drizzle', dialect: 'postgresql' };\n",
        ),
        ("drizzle/0000_first.sql", POSTGRES_FUNCTION),
    ]);
    let output = lint(dir.path());
    assert_eq!(unparsed(&output), Vec::<String>::new(), "{output:?}");
}

#[test]
fn a_configured_dialect_wins_over_the_place() {
    let dir = project(&[
        (".sqruff", "[sqruff]\ndialect = ansi\n"),
        ("MySQL/estado.sql", MYSQL_DUMP),
    ]);
    let output = lint(dir.path());
    assert!(!unparsed(&output).is_empty(), "{output:?}");
    assert!(!output.status.success(), "{output:?}");
}
