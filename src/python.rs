use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::{Read as _, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};

use anyhow::Result;
use clap::parser::ValueSource;
use clap::{CommandFactory, FromArgMatches};
use rayon::iter::{IntoParallelIterator as _, ParallelIterator as _};
use ruff::args::Args;
pub(crate) use ruff::stdin::give_standard_input;
use ruff::{Applicability, ExitStatus};
pub(crate) use ruff::{Listing, Reach, expect_files, repeatable_warnings, walkers};

pub(crate) use crate::ruff_excludes::Unreadable;
use ruff_markdown::{MarkdownResult, format_code_blocks};
use ruff_python_ast::{Expr, SourceType, Stmt};
use ruff_text_size::Ranged;
use ruff_workspace::FormatterSettings;
use ruff_workspace::pyproject::find_user_settings_toml;

use crate::config::Config;
use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::{Found, ToolFailure, Walked};
use crate::fmt::depth;
use crate::lsp::details;
use crate::pipeline::Rebase;
use crate::ruff_capture::CHILD;
use crate::rules::chosen;
use crate::text::Text;

static SOURCE_PREFIX: std::sync::LazyLock<Option<regex::Regex>> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r#""file": "[^"]*?ruff_linter-[0-9.]+(/|\\\\)"#).ok()
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Check,
    Format,
}

impl Mode {
    const fn subcommand(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Format => "format",
        }
    }

    const fn rasp_command(self) -> &'static str {
        match self {
            Self::Check => "rasp lint",
            Self::Format => "rasp fmt",
        }
    }
}

#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts about one ruff command line"
)]
pub(crate) struct Invocation {
    args: Args,
    mode: Mode,
    pub(crate) user_args: Vec<OsString>,
    notebook_stdout: bool,
    selection: Vec<OsString>,
    pub(crate) overrides: Vec<String>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) stdin: bool,
    pub(crate) stdin_name: Option<PathBuf>,
    pub(crate) range: Option<String>,
    pub(crate) standalone: bool,
    pub(crate) only_shows: bool,
    pub(crate) one_config: bool,
    listing: Option<Arc<dyn Listing>>,
}

static MAPPED_EXTENSIONS: OnceLock<Vec<String>> = OnceLock::new();

fn extension(path: &Path) -> Option<&[u8]> {
    let bytes = path.as_os_str().as_encoded_bytes();
    let end = bytes
        .iter()
        .rposition(|byte| matches!(byte, b'.' | b'/' | b'\\'))?;
    let (before, ext) = bytes.split_at_checked(end)?;
    let is_after_a_name = before
        .last()
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
    if ext.len() > 1 && ext.starts_with(b".") && is_after_a_name {
        return ext.get(1..);
    }
    path.extension().map(OsStr::as_encoded_bytes)
}

pub(crate) fn is_python(path: &Path) -> bool {
    extension(path).is_some_and(|ext| {
        matches!(ext, b"py" | b"pyi" | b"ipynb")
            || MAPPED_EXTENSIONS
                .get()
                .is_some_and(|mapped| mapped.iter().any(|known| known.as_bytes() == ext))
    }) || cfg!(feature = "python")
        && crate::script::of_file(path) == Some(crate::script::ScriptKind::Python)
}

pub(crate) fn warm_up(root: &Path) {
    let mut configs = [".ruff.toml", "ruff.toml", "pyproject.toml"].iter();
    if configs.any(|name| root.join(name).is_file()) {
        drop(std::thread::Builder::new().spawn(compile_shared_patterns));
    }
}

fn compile_shared_patterns() {
    drop(ignore::gitignore::gitconfig_excludes_path());
    ruff::warm_up();
}

pub(crate) fn is_named(path: &Path, mode: Mode) -> bool {
    path.extension().is_some_and(|ext| ext == "pyw")
        || (matches!(mode, Mode::Check)
            && path.file_name().is_some_and(|name| {
                name == "pyproject.toml" || name == "ruff.toml" || name == ".ruff.toml"
            }))
}

fn mapped_extensions(sub: &clap::ArgMatches) -> Vec<String> {
    sub.get_raw("extension")
        .into_iter()
        .flatten()
        .flat_map(|value| {
            value
                .to_string_lossy()
                .split(',')
                .filter_map(|pair| pair.split_once(':'))
                .map(|(ext, _)| ext.trim().trim_start_matches('.').to_owned())
                .collect::<Vec<_>>()
        })
        .collect()
}

pub(crate) fn settings(config: &Config) -> Vec<String> {
    let mut notes = Vec::new();
    let mut python = crate::fmt::Options::from_rasp(&config.fmt.options, &mut notes);
    python.layer(&crate::fmt::Options::from_rasp(
        &config.fmt.python,
        &mut notes,
    ));
    let top = [
        ("line-length", python.print_width.map(i64::from)),
        ("indent-width", python.tab_width.map(i64::from)),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((key.to_owned(), toml::Value::Integer(value?))));
    let format: toml::Table = [
        (
            "indent-style",
            python
                .use_tabs
                .map(|tabs| if tabs { "tab" } else { "space" }),
        ),
        (
            "quote-style",
            python
                .single_quote
                .map(|single| if single { "single" } else { "double" }),
        ),
        (
            "line-ending",
            python.end_of_line.and_then(|ending| match ending {
                crate::fmt::EndOfLine::Lf => Some("lf"),
                crate::fmt::EndOfLine::Crlf => Some("cr-lf"),
                crate::fmt::EndOfLine::Auto => Some("auto"),
                crate::fmt::EndOfLine::Cr => None,
            }),
        ),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((key.to_owned(), toml::Value::String(value?.to_owned()))))
    .collect();
    let mut table: toml::Table = top.collect();
    if !format.is_empty() {
        table.extend([("format".to_owned(), toml::Value::Table(format))]);
    }
    let mut values: Vec<String> = Vec::new();
    if !table.is_empty() {
        values.push(table.to_string());
    }
    if !config.lint.python.is_empty() {
        values.push(ruff_sections(&config.lint.python).to_string());
    }
    values
}

pub(crate) fn forces_excludes(invocation: &Invocation) -> bool {
    invocation
        .user_args
        .iter()
        .any(|arg| arg == "--force-exclude")
}

pub(crate) fn may_list_ignored(cwd: &Path, config: &Config, user_args: &[OsString]) -> bool {
    config.lint.python.contains_key("respect-gitignore")
        || user_args.iter().any(|arg| {
            arg.to_str().is_none_or(|arg| {
                arg == "--no-respect-gitignore" || arg == "--config" || arg.starts_with("--config=")
            })
        })
        || cwd
            .ancestors()
            .flat_map(|dir| {
                [".ruff.toml", "ruff.toml", "pyproject.toml"].map(|name| dir.join(name))
            })
            .chain(find_user_settings_toml())
            .filter_map(|file| Some((rasp_write::own_text(&file)?, file)))
            .any(|(text, file)| {
                text.contains("respect-gitignore") || (names_extend(&text) && extends(&file, &text))
            })
}

fn extends(file: &Path, text: &str) -> bool {
    let Ok(table) = text.parse::<toml::Table>() else {
        return true;
    };
    if file.file_name().is_none_or(|name| name != "pyproject.toml") {
        return table.contains_key("extend");
    }
    table
        .get("tool")
        .and_then(|tool| tool.get("ruff")?.get("extend"))
        .is_some()
}

fn names_extend(text: &str) -> bool {
    text.match_indices("extend").any(|(at, word)| {
        let before = text.get(..at).and_then(|text| text.chars().next_back());
        let after = text
            .get(at + word.len()..)
            .and_then(|text| text.chars().next());
        let joins = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
        !before.is_some_and(joins) && !after.is_some_and(joins)
    })
}

pub(crate) fn sets_excludes(config: &Config) -> bool {
    let sections = ruff_sections(&config.lint.python);
    let holds = |table: &toml::Table| {
        ["exclude", "extend-exclude"]
            .iter()
            .any(|key| table.contains_key(*key))
    };
    holds(&sections)
        || ["lint", "format"].iter().any(|key| {
            sections
                .get(*key)
                .and_then(toml::Value::as_table)
                .is_some_and(holds)
        })
}

pub(crate) fn cache_dir(config: &Config, root: &Path) -> Option<String> {
    if std::env::var_os("RUFF_CACHE_DIR").is_some() || config.lint.python.contains_key("cache-dir")
    {
        return None;
    }
    if crate::cache::is_turned_off() {
        return Some(NO_CACHE.to_owned());
    }
    let dir = crate::cache::ruff_cache(root);
    Some(dir.as_deref().and_then(Path::to_str).map_or_else(
        || NO_CACHE.to_owned(),
        |dir| {
            let dir = dir.replace('$', "$$");
            toml::Table::from_iter([("cache-dir".to_owned(), dir.into())]).to_string()
        },
    ))
}

pub(crate) fn overrides(
    homes: &crate::config::Tree,
    home: &crate::config::Home,
    targets: &[PathBuf],
    user_args: &[OsString],
    surveys: &crate::survey::Surveys,
) -> Result<(Vec<String>, Vec<Unreadable>, Option<Walked>)> {
    let (config, root) = (&home.config, home.base.as_path());
    let mut values = settings(config);
    let nested_configs = !fixed_config(user_args);
    let excluded =
        crate::ruff_excludes::excluded(homes, root, config, targets, nested_configs, surveys)?;
    if !excluded.globs.is_empty() {
        let globs = toml::Value::Array(
            excluded
                .globs
                .into_iter()
                .map(toml::Value::String)
                .collect(),
        );
        values.push(toml::Table::from_iter([("extend-exclude".to_owned(), globs)]).to_string());
    }
    values.extend(cache_dir(config, root));
    Ok((values, excluded.unreadable, excluded.walked))
}

fn fixed_config(user_args: &[OsString]) -> bool {
    let after = user_args.iter().skip(1).map(Some).chain([None]);
    user_args.iter().zip(after).any(|(arg, next)| {
        let arg = arg.to_string_lossy();
        let is_ours = |config: &Path| crate::config::is_toml(config) && config.is_file();
        arg == "--isolated"
            || arg
                .strip_prefix("--config=")
                .is_some_and(|config| is_ours(Path::new(config)))
            || (arg == "--config" && next.is_some_and(|config| is_ours(Path::new(config))))
    })
}

const RUFF_TOP_LEVEL: &[&str] = &[
    "analyze",
    "builtins",
    "cache-dir",
    "exclude",
    "extend",
    "extend-exclude",
    "extend-include",
    "extension",
    "fix",
    "fix-only",
    "force-exclude",
    "format",
    "include",
    "indent-width",
    "line-length",
    "lint",
    "namespace-packages",
    "output-format",
    "output-prefer-rule-codes",
    "per-file-target-version",
    "preview",
    "required-version",
    "respect-gitignore",
    "show-fixes",
    "src",
    "target-version",
    "unsafe-fixes",
];

pub(crate) fn is_ruff_key(key: &str) -> bool {
    RUFF_TOP_LEVEL.contains(&key)
}

fn ruff_sections(python: &toml::Table) -> toml::Table {
    let (mut table, mut lint): (toml::Table, toml::Table) = python
        .clone()
        .into_iter()
        .partition(|(key, _)| RUFF_TOP_LEVEL.contains(&key.as_str()));
    if lint.is_empty() {
        return table;
    }
    if let Some(toml::Value::Table(explicit)) = table.remove("lint") {
        lint.extend(explicit);
    }
    table.extend([("lint".to_owned(), toml::Value::Table(lint))]);
    table
}

const NO_CACHE: &str = "no-cache";

fn matches(
    mode: Mode,
    user_args: &[OsString],
    overrides: &[String],
) -> Result<clap::ArgMatches, clap::Error> {
    let mut command_line: Vec<OsString> = vec!["rasp".into(), mode.subcommand().into()];
    for value in overrides.iter().filter(|value| *value != NO_CACHE) {
        command_line.push("--config".into());
        command_line.push(value.into());
    }
    command_line.extend(user_args.iter().cloned());
    command(mode)
        .try_get_matches_from(&command_line)
        .or_else(|_| with_rasp_usage(command(mode), mode).try_get_matches_from(command_line))
}

static CHECK_COMMAND: std::sync::LazyLock<clap::Command> =
    std::sync::LazyLock::new(|| command(Mode::Check));

pub(crate) fn flag_takes_value(flag: &str) -> Option<bool> {
    let check = CHECK_COMMAND.find_subcommand("check")?;
    let takes_value = |is_flag: &dyn Fn(&clap::Arg) -> bool| {
        check
            .get_arguments()
            .chain(CHECK_COMMAND.get_arguments())
            .find(|arg| is_flag(arg))
            .map(|arg| arg.get_action().takes_values() && !arg.is_require_equals_set())
    };
    if let Some(long) = flag.strip_prefix("--") {
        return takes_value(&|arg| {
            arg.get_long() == Some(long)
                || arg
                    .get_all_aliases()
                    .is_some_and(|aliases| aliases.contains(&long))
        });
    }
    let mut flags = flag.strip_prefix('-')?.chars();
    let mut found = None;
    while let Some(flag) = flags.next() {
        let is_open = takes_value(&|arg| arg.get_short() == Some(flag))?;
        if is_open {
            return Some(flags.as_str().is_empty());
        }
        found = Some(false);
    }
    found
}

const RANGE: &str = "Only format these lines of one file, both included, such as 10-20. With \
                     columns, as in 10:1-20:5, Python stops right before the end, and other \
                     languages format whole lines";

fn command(mode: Mode) -> clap::Command {
    let base = Args::command().bin_name("rasp");
    match mode {
        Mode::Format => base
            .mut_arg("quiet", |arg| {
                arg.help("Print errors only, on stderr: files that cannot be formatted")
            })
            .mut_arg("silent", |arg| {
                arg.help("Print nothing; the exit code still reports the result")
            })
            .mut_arg("config", |arg| {
                arg.help(
                    "A TOML file with settings of rasp to use instead of rasp.toml, a Prettier, \
                     oxfmt or Biome config file to use for every web file, or a ruff config file \
                     or setting such as \"indent-width = 2\" for Python",
                )
            })
            .mut_subcommand("format", |format| {
                with_ranges(with_selection(format, "format"))
                    .about(
                        "Format files in place: Python with ruff, other languages with \
                         rasp's engines and official tools",
                    )
                    .arg(
                        clap::Arg::new("rasp_list_different")
                            .short('l')
                            .long("list-different")
                            .action(clap::ArgAction::SetTrue)
                            .help(
                                "Write nothing and print only the paths of files that would change",
                            ),
                    )
                    .arg(
                        clap::Arg::new("rasp_ignore_unknown")
                            .short('u')
                            .long("ignore-unknown")
                            .action(clap::ArgAction::SetTrue)
                            .help("Do not fail for a named file that has no formatter"),
                    )
                    .arg(
                        clap::Arg::new("rasp_stdin_filepath")
                            .long("stdin-filepath")
                            .value_name("PATH")
                            .help("Read a file from stdin and format it as if it lived at PATH"),
                    )
                    .arg(
                        clap::Arg::new("rasp_ignore_path")
                            .long("ignore-path")
                            .value_name("FILE")
                            .action(clap::ArgAction::Append)
                            .help("Read ignore patterns from this file instead of .prettierignore"),
                    )
                    .arg(
                        clap::Arg::new("rasp_no_config")
                            .long("no-config")
                            .action(clap::ArgAction::SetTrue)
                            .help("Ignore every config file and use the defaults"),
                    )
                    .arg(
                        clap::Arg::new("rasp_log_level")
                            .long("log-level")
                            .value_name("LEVEL")
                            .help("One of silent, error, warn, log or debug"),
                    )
            }),
        Mode::Check => base
            .mut_arg("quiet", |arg| arg.help("Print only the number of problems"))
            .mut_arg("config", |arg| {
                arg.help(
                    "A TOML file with settings of rasp to use instead of rasp.toml, a config file \
                     of oxlint, or a ruff config file or setting such as \"line-length = 100\" \
                     for Python",
                )
            })
            .mut_subcommand("check", lint_options),
    }
}

fn lint_options(check: clap::Command) -> clap::Command {
    with_selection(check, "lint")
        .mut_arg("output_file", |arg| {
            arg.env(None::<&'static str>).help(
                "Write one report with every linter's findings to this file, in the \
                 --output-format or --format you chose, and print only the summary",
            )
        })
        .mut_arg("output_format", |arg| {
            arg.hide_env(true).help(
                "Format of the findings; without it, rasp prints its own report. The formats \
                     of oxlint work too: default, stylish, unix, checkstyle and agent",
            )
        })
        .after_help(
            "The options of oxlint, such as --max-warnings, -D and --tsconfig, work \
             too. In a folder with only JavaScript or TypeScript files, \
             `rasp lint --help` lists them.",
        )
        .about(
            "Lint files: Python with ruff, JavaScript and TypeScript with oxlint, \
             other languages with rasp's engines and official tools",
        )
        .arg(
            clap::Arg::new("rasp_deny_warnings")
                .long("deny-warnings")
                .action(clap::ArgAction::SetTrue)
                .help("Exit non-zero when warnings are found"),
        )
        .arg(
            clap::Arg::new("rasp_explain")
                .long("explain")
                .value_name("RULE")
                .help("Explain one ruff rule, such as F401, and exit"),
        )
        .arg(
            clap::Arg::new("rasp_online")
                .long("online")
                .action(clap::ArgAction::SetTrue)
                .help(
                    "Also check that web links in Markdown resolve, and let \
                     go vet and clippy download modules, crates and Go toolchains",
                ),
        )
}

fn with_ranges(command: clap::Command) -> clap::Command {
    command
        .mut_arg("range", |arg| arg.help(RANGE).long_help(RANGE))
        .arg(
            clap::Arg::new("rasp_range_start")
                .long("range-start")
                .value_name("BYTE")
                .help("Only format from this byte offset, together with --range-end"),
        )
        .arg(
            clap::Arg::new("rasp_range_end")
                .long("range-end")
                .value_name("BYTE")
                .help("The byte offset where --range-start stops"),
        )
}

fn with_selection(command: clap::Command, verb: &str) -> clap::Command {
    command
        .arg(
            clap::Arg::new("rasp_staged")
                .long("staged")
                .action(clap::ArgAction::SetTrue)
                .help(format!("Only {verb} files staged in git")),
        )
        .arg(
            clap::Arg::new("rasp_strict")
                .long("strict")
                .action(clap::ArgAction::SetTrue)
                .help(format!(
                    "Exit 2 when a file that rasp should {verb} was not"
                )),
        )
        .arg(
            clap::Arg::new("rasp_changed")
                .long("changed")
                .value_name("REF")
                .num_args(0..=1)
                .help(format!(
                    "Only {verb} files changed since REF (default HEAD), plus untracked files"
                )),
        )
        .arg(
            clap::Arg::new("rasp_affected")
                .long("affected")
                .value_name("REF")
                .num_args(0..=1)
                .help(format!(
                    "Only {verb} the workspace packages changed since REF (default HEAD) and \
                     the packages that depend on them"
                )),
        )
}

fn with_rasp_usage(command: clap::Command, mode: Mode) -> clap::Command {
    let mut built = command.clone();
    built.build();
    let Some(usage) = built
        .find_subcommand_mut(mode.subcommand())
        .map(|sub| sub.render_usage().ansi().to_string())
    else {
        return command;
    };
    let ruff_command = format!("rasp {}", mode.subcommand());
    let Some((before, after)) = usage.split_once(&ruff_command) else {
        return command;
    };
    let style = before.rsplit_once(' ').map_or(before, |(_, style)| style);
    let rasp_usage = format!("{style}{}{after}", mode.rasp_command());
    command.mut_subcommand(mode.subcommand(), |sub| {
        sub.override_usage(clap::builder::StyledStr::from(rasp_usage))
    })
}

fn is_fragment(code: &str) -> bool {
    if !code.contains(',') {
        return false;
    }
    let code = &*ruff_python_trivia::textwrap::dedent(code);
    if exceeds_depth(code) {
        return false;
    }
    ruff_python_parser::parse_module(code).is_ok_and(|parsed| {
        parsed.syntax().body.iter().any(|statement| {
            let value = match statement {
                Stmt::Expr(expression) => Some(&expression.value),
                Stmt::Assign(assign) => Some(&assign.value),
                Stmt::AnnAssign(assign) => assign.value.as_ref(),
                _ => None,
            };
            value.is_some_and(|value| {
                matches!(&**value, Expr::Tuple(tuple) if !tuple.parenthesized)
                    && code
                        .get(Range::<usize>::from(value.range()))
                        .is_some_and(|tuple| tuple.ends_with(','))
            })
        })
    })
}

struct HiddenFences {
    backtick: char,
    tilde: char,
}

impl HiddenFences {
    fn unused_in(text: &str) -> Option<Self> {
        let mut unused = ('\u{E000}'..='\u{F8FF}').filter(|private| !text.contains(*private));
        Some(Self {
            backtick: unused.next()?,
            tilde: unused.next()?,
        })
    }

    fn hide(&self, text: &str, lines: &[Range<usize>]) -> String {
        let mut hidden = String::with_capacity(text.len());
        let mut line = 0;
        let mut after_carriage_return = false;
        for piece in text.split_inclusive(['\r', '\n']) {
            if lines.iter().any(|range| range.contains(&line)) {
                hidden.extend(piece.chars().map(|character| match character {
                    '`' => self.backtick,
                    '~' => self.tilde,
                    other => other,
                }));
            } else {
                hidden.push_str(piece);
            }
            if !(after_carriage_return && piece == "\n") {
                line += 1;
            }
            after_carriage_return = piece.ends_with('\r');
        }
        hidden
    }

    fn restore(&self, text: &str) -> String {
        text.chars()
            .map(|character| match character {
                hidden if hidden == self.backtick => '`',
                hidden if hidden == self.tilde => '~',
                other => other,
            })
            .collect()
    }
}

type BlockSettings = HashMap<PathBuf, FormatterSettings>;

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct BlockKeys {
    keys: Vec<String>,
    files: Vec<(PathBuf, usize)>,
}

#[derive(Debug)]
struct KnownKeys {
    keys: Vec<String>,
    files: HashMap<PathBuf, usize>,
    user_args: Vec<OsString>,
    overrides: Vec<String>,
    settings: OnceLock<Result<BlockSettings, String>>,
}

#[derive(Debug, Clone)]
enum BlocksFrom {
    Ruff(BlockSettings),
    Memory(Arc<KnownKeys>),
    Broken(String),
}

#[derive(Debug, Clone)]
pub(crate) struct Blocks {
    from: BlocksFrom,
    unreadable: Vec<(Unreadable, String)>,
    stopped: Vec<(PathBuf, String)>,
}

impl From<BlocksFrom> for Blocks {
    fn from(from: BlocksFrom) -> Self {
        Self {
            from,
            unreadable: Vec::new(),
            stopped: Vec::new(),
        }
    }
}

impl Default for Blocks {
    fn default() -> Self {
        BlocksFrom::Ruff(HashMap::new()).into()
    }
}

impl Blocks {
    pub(crate) fn known(known: BlockKeys, user_args: &[OsString], overrides: &[String]) -> Self {
        BlocksFrom::Memory(Arc::new(KnownKeys {
            keys: known.keys,
            files: known.files.into_iter().collect(),
            user_args: user_args.to_vec(),
            overrides: overrides.to_vec(),
            settings: OnceLock::new(),
        }))
        .into()
    }

    pub(crate) fn keys(&self) -> BlockKeys {
        let BlocksFrom::Ruff(settings) = &self.from else {
            return BlockKeys::default();
        };
        let mut known = BlockKeys::default();
        let mut places: HashMap<String, usize> = HashMap::new();
        let mut files: Vec<_> = settings.iter().collect();
        files.sort_unstable_by_key(|(path, _)| *path);
        for (path, settings) in files {
            let key = format!("{settings:?}");
            let place = *places.entry(key).or_insert_with_key(|key| {
                known.keys.push(key.clone());
                known.keys.len() - 1
            });
            known.files.push((path.clone(), place));
        }
        known
    }

    fn settings(&self, path: &Path) -> Result<Option<&FormatterSettings>> {
        let settings = match &self.from {
            BlocksFrom::Ruff(settings) => settings,
            BlocksFrom::Broken(_) => return Ok(None),
            BlocksFrom::Memory(known) if known.files.is_empty() => return Ok(None),
            BlocksFrom::Memory(known) => known
                .settings
                .get_or_init(|| {
                    project(&known.user_args, &known.overrides)
                        .and_then(|project| Ok(block_settings(&project.find()?)))
                        .map_err(|error| format!("{error:#}"))
                })
                .as_ref()
                .map_err(|error| anyhow::anyhow!(error.clone()))?,
        };
        if settings.is_empty() {
            return Ok(None);
        }
        Ok(settings.get(&place(path)))
    }

    pub(crate) fn files(&self) -> Vec<PathBuf> {
        match &self.from {
            BlocksFrom::Ruff(settings) => settings.keys().cloned().collect(),
            BlocksFrom::Memory(known) => known.files.keys().cloned().collect(),
            BlocksFrom::Broken(_) => Vec::new(),
        }
    }

    pub(crate) fn extend(&mut self, other: Self) {
        match (&mut self.from, other.from) {
            (BlocksFrom::Ruff(settings), BlocksFrom::Ruff(more)) => settings.extend(more),
            (_, more) => self.from = more,
        }
        self.unreadable.extend(other.unreadable);
        self.stopped.extend(other.stopped);
    }

    pub(crate) fn skip(&mut self, root: &Path, unreadable: &[Unreadable]) {
        self.unreadable = unreadable
            .iter()
            .map(|config| (config.clone(), config.cause(root)))
            .collect();
    }

    fn unread(&self, path: &Path) -> Option<&str> {
        if !is_markdown(path) {
            return None;
        }
        let stopped = || {
            self.stopped
                .iter()
                .find(|(target, _)| path.starts_with(target))
                .filter(|_| !matches!(self.settings(path), Ok(Some(_))))
        };
        self.unreadable
            .iter()
            .find(|(config, _)| config.covers(path))
            .map(|(_, cause)| cause)
            .or_else(|| stopped().map(|(_, cause)| cause))
            .map(String::as_str)
    }

    pub(crate) fn left_in(&self, path: &Path, text: &str) -> Option<String> {
        self.unread(path)
            .filter(|_| has_blocks(text))
            .map(|cause| format!("its Python blocks were not formatted, because {cause}"))
    }

    pub(crate) fn format(
        &self,
        path: &Path,
        text: &str,
        verbatim_lines: impl FnOnce(&str, &dyn Fn(&str) -> bool) -> Vec<Range<usize>>,
    ) -> Result<Option<String>> {
        Ok(self
            .settings(path)?
            .and_then(|settings| formatted_blocks(path, text, settings, verbatim_lines)))
    }

    pub(crate) fn problem(&self, text: &str) -> Option<&str> {
        let BlocksFrom::Broken(problem) = &self.from else {
            return None;
        };
        let has_python = text.lines().any(|line| {
            let line = line.trim_start_matches([' ', '\t', '>', '-', '*', '+']);
            let info = line
                .strip_prefix("```")
                .or_else(|| line.strip_prefix("~~~"));
            info.is_some_and(is_python_info)
        });
        has_python.then_some(problem.as_str())
    }

    pub(crate) fn key(&self, path: &Path) -> String {
        if let Some(cause) = self.unread(path) {
            return cause.to_owned();
        }
        if let BlocksFrom::Memory(known) = &self.from {
            if known.files.is_empty() {
                return String::new();
            }
            return path
                .canonicalize()
                .ok()
                .and_then(|path| known.keys.get(*known.files.get(&path)?).cloned())
                .unwrap_or_default();
        }
        self.settings(path)
            .ok()
            .flatten()
            .map_or_else(String::new, |settings| format!("{settings:?}"))
    }
}

fn formatting_switch(line: &str) -> Option<bool> {
    let (tool, state) = line.strip_prefix("<!--")?.split_once(':')?;
    let tool = tool.trim();
    if !["blacken-docs", "fmt"]
        .iter()
        .any(|name| tool.eq_ignore_ascii_case(name))
    {
        return None;
    }
    match state.split_once("-->")?.0.trim() {
        "off" => Some(false),
        "on" => Some(true),
        _ => None,
    }
}

struct Fence {
    marker: char,
    length: usize,
    language: String,
}

impl Fence {
    fn opened_by(line: &str) -> Option<Self> {
        let marker = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
        let info = line.trim_start_matches(marker);
        let length = line.len() - info.len();
        if length < 3 || (marker == '`' && info.contains('`')) {
            return None;
        }
        let info = info.trim_start();
        let language = info
            .strip_prefix('{')
            .unwrap_or(info)
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect::<String>()
            .to_ascii_lowercase();
        Some(Self {
            marker,
            length,
            language,
        })
    }

    fn is_closed_by(&self, line: &str) -> bool {
        line.len() >= self.length && line.chars().all(|c| c == self.marker)
    }

    fn holds(&self, line: &str) -> bool {
        match self.language.as_str() {
            "python" | "py" | "python3" | "py3" | "pyi" => !line.is_empty(),
            "pycon" => line.starts_with(">>> "),
            _ => false,
        }
    }
}

fn has_blocks(markdown: &str) -> bool {
    let mut on = true;
    let mut lines = markdown.split(['\r', '\n']).map(str::trim);
    while let Some(line) = lines.next() {
        if let Some(switched) = formatting_switch(line) {
            on = switched;
        } else if let Some(fence) = Fence::opened_by(line) {
            let mut found = false;
            for line in lines.by_ref().take_while(|line| !fence.is_closed_by(line)) {
                found |= fence.holds(line);
            }
            if on && found {
                return true;
            }
        }
    }
    false
}

fn stopped(error: &anyhow::Error) -> String {
    let error = format!("{error:#}");
    let reason = error.lines().next().unwrap_or_default();
    format!("ruff could not run: {reason}")
}

fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "md")
}

pub(crate) fn blocks_of_each(
    error: &anyhow::Error,
    paths: &[PathBuf],
    user_args: &[OsString],
    overrides: &[String],
) -> Blocks {
    let mut found = HashMap::new();
    let mut undone = Vec::new();
    if paths.is_empty() {
        undone.push((PathBuf::new(), stopped(error)));
    }
    let mut groups: BTreeMap<&Path, Vec<PathBuf>> = BTreeMap::new();
    for path in paths {
        let dir = if path.is_file() {
            path.parent().filter(|_| is_markdown(path))
        } else {
            Some(path.as_path())
        };
        if let Some(dir) = dir {
            groups.entry(dir).or_default().push(path.clone());
        }
    }
    for targets in groups.into_values() {
        let settings = project(user_args, overrides)
            .and_then(|project| Ok(block_settings(&project.only(targets.clone()).find()?)));
        match settings {
            Ok(settings) => found.extend(settings),
            Err(error) => {
                let cause = stopped(&error);
                undone.extend(targets.into_iter().map(|target| (target, cause.clone())));
            }
        }
    }
    Blocks {
        stopped: undone,
        ..BlocksFrom::Ruff(found).into()
    }
}

pub(crate) fn is_reached(
    config: &Unreadable,
    user_args: &[OsString],
    overrides: &[String],
) -> bool {
    project(user_args, &without(config, overrides))
        .and_then(|project| {
            Ok(project
                .find()?
                .formattable()
                .any(|(path, _)| config.covers(path)))
        })
        .unwrap_or(true)
}

pub(crate) fn is_linted(config: &Unreadable, user_args: &[OsString], overrides: &[String]) -> bool {
    let mut overrides = without(config, overrides);
    overrides.push("respect-gitignore = false".to_owned());
    parse(Mode::Check, user_args, &overrides).is_ok_and(|invocation| {
        resolved(Mode::Check, &invocation)
            .map_or(true, |files| files.iter().any(|path| config.covers(path)))
    })
}

fn without(config: &Unreadable, overrides: &[String]) -> Vec<String> {
    let glob = config.glob();
    let without = |text: &String| {
        let Ok(mut table) = text.parse::<toml::Table>() else {
            return text.clone();
        };
        if let Some(toml::Value::Array(globs)) = table.get_mut("extend-exclude")
            && let Some(at) = globs.iter().position(|other| other.as_str() == Some(&glob))
        {
            drop(globs.remove(at));
        }
        table.to_string()
    };
    overrides.iter().map(without).collect()
}

fn formatted_blocks(
    path: &Path,
    text: &str,
    settings: &FormatterSettings,
    verbatim_lines: impl FnOnce(&str, &dyn Fn(&str) -> bool) -> Vec<Range<usize>>,
) -> Option<String> {
    let format = |text: &str| match format_code_blocks(text, Some(path), settings) {
        MarkdownResult::Formatted(formatted) => Some(formatted),
        MarkdownResult::Unchanged => None,
    };
    let formatted = format(text)?;
    let verbatim = verbatim_lines(text, &|code| is_fragment(code) || breaks(code, format));
    if verbatim.is_empty() {
        return Some(formatted);
    }
    let hidden = HiddenFences::unused_in(text)?;
    format(&hidden.hide(text, &verbatim)).map(|formatted| hidden.restore(&formatted))
}

fn project(user_args: &[OsString], overrides: &[String]) -> Result<ruff::Project> {
    let matches = matches(Mode::Format, user_args, overrides)?;
    ruff::Project::to_format(Args::from_arg_matches(&matches)?)
}

pub(crate) fn blocks(user_args: &[OsString], overrides: &[String]) -> Result<Blocks> {
    Ok(blocks_of(&project(user_args, overrides)?.find()?))
}

fn blocks_of(found: &ruff::Found<'_>) -> Blocks {
    BlocksFrom::Ruff(block_settings(found)).into()
}

fn breaks(code: &str, format: impl Fn(&str) -> Option<String>) -> bool {
    let is_session = code.trim_start().starts_with(PROMPT);
    let language = if is_session { "pycon" } else { "python" };
    let fence = "~".repeat(code.matches('~').count() + 3);
    let opening = format!("{fence}{language}\n");
    let Some(formatted) = format(&format!("{opening}{code}{fence}\n")) else {
        return false;
    };
    let block = formatted.strip_prefix(&opening);
    let Some(block) = block.and_then(|block| block.strip_suffix(&format!("{fence}\n"))) else {
        return true;
    };
    let parts = |code: &str| {
        if is_session {
            statements(code)
        } else {
            vec![code.to_owned()]
        }
    };
    let parses = |code: &String| ruff_python_parser::parse_module(code).is_ok();
    let before = parts(&ruff_python_trivia::textwrap::dedent(code));
    let mut parts = before.iter().zip(parts(block));
    parts.any(|(before, after)| parses(before) && !parses(&after))
}

const PROMPT: &str = ">>> ";

fn statements(session: &str) -> Vec<String> {
    let mut statements: Vec<String> = Vec::new();
    let mut is_open = false;
    for line in session.lines() {
        if let Some(first) = line.strip_prefix(PROMPT) {
            statements.push(format!("{first}\n"));
            is_open = true;
        } else if let Some(next) = line.strip_prefix("...").filter(|_| is_open) {
            if let Some(statement) = statements.last_mut() {
                statement.push_str(next.strip_prefix(' ').unwrap_or(next));
                statement.push('\n');
            }
        } else {
            is_open = false;
        }
    }
    statements
}

fn is_python_info(info: &str) -> bool {
    let info = info.trim_start_matches(['`', '~', ' ', '\t', '{']);
    let language = info
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        language.as_str(),
        "python" | "py" | "python3" | "py3" | "pyi" | "pycon"
    )
}

fn place(path: &Path) -> PathBuf {
    path.canonicalize()
        .ok()
        .or_else(|| crate::canonical::named(path).ok())
        .unwrap_or_else(|| path.to_path_buf())
}

fn format_command(
    format_args: &[OsString],
    overrides: &[String],
) -> Result<(ruff::args::FormatArguments, ruff::args::ConfigArguments)> {
    let matches = matches(Mode::Format, format_args, overrides)?;
    let global = ruff::args::GlobalConfigArgs::from_arg_matches(&matches)?;
    let sub = matches
        .subcommand_matches(Mode::Format.subcommand())
        .ok_or_else(|| clap::Error::new(clap::error::ErrorKind::MissingSubcommand))?;
    ruff::args::FormatCommand::from_arg_matches(sub)?.partition(global)
}

fn check_config(
    check_args: &[OsString],
    overrides: &[String],
) -> Result<ruff::args::ConfigArguments> {
    let matches = matches(Mode::Check, check_args, overrides)?;
    let global = ruff::args::GlobalConfigArgs::from_arg_matches(&matches)?;
    let sub = matches
        .subcommand_matches(Mode::Check.subcommand())
        .ok_or_else(|| clap::Error::new(clap::error::ErrorKind::MissingSubcommand))?;
    ruff::args::CheckCommand::from_arg_matches(sub)?.config_arguments(global)
}

impl Invocation {
    pub(crate) fn maps(&self, path: &Path) -> Result<bool> {
        let config = match self.mode {
            Mode::Format => format_command(&self.user_args, &self.overrides)?.1,
            Mode::Check => check_config(&self.user_args, &self.overrides)?,
        };
        let project = ruff::resolve::resolve(&config, Some(path))?;
        let mapping = &project.project.settings.formatter.extension;
        let is_mapped = path
            .extension()
            .is_some_and(|ext| mapping.extensions().any(|known| ext == known.as_str()));
        Ok(is_mapped && matches!(mapping.get_source_type(path), SourceType::Python(_)))
    }
}

pub(crate) fn blocks_for(path: &Path, user_args: &[OsString], overrides: &[String]) -> Blocks {
    settings_of(path, user_args, overrides).map_or_else(
        |error| BlocksFrom::Broken(format!("{error:#}")).into(),
        |settings| {
            let settings = settings.map(|settings| (place(path), settings));
            BlocksFrom::Ruff(settings.into_iter().collect()).into()
        },
    )
}

fn settings_of(
    path: &Path,
    user_args: &[OsString],
    overrides: &[String],
) -> Result<Option<FormatterSettings>> {
    let path = std::path::absolute(path)?;
    let mut args = user_args.to_vec();
    args.push(path.as_os_str().to_owned());
    let project = project(&args, overrides)?;
    let found = project.find()?;
    if path.exists() {
        Ok(found
            .formattable()
            .last()
            .map(|(_, settings)| settings.clone()))
    } else {
        Ok(found.formattable_as(&path).cloned())
    }
}

pub(crate) fn is_left_out(
    mode: Mode,
    base: &Path,
    file: &Path,
    config: &Config,
    is_ignored: impl FnOnce() -> bool,
) -> bool {
    let left_out = || -> Result<bool> {
        let project = project(&[file.into()], &settings(config))?;
        let found = project.find()?;
        let formats = mode == Mode::Format;
        Ok(found.leaves_out(base, file, formats, is_ignored))
    };
    left_out().unwrap_or_default()
}

fn block_settings(found: &ruff::Found<'_>) -> BlockSettings {
    found
        .formattable()
        .filter(|(path, _)| is_markdown(path))
        .filter_map(|(path, settings)| Some((path.canonicalize().ok()?, settings.clone())))
        .collect()
}

pub(crate) fn resolved(mode: Mode, invocation: &Invocation) -> Result<Vec<PathBuf>> {
    let project = project(&invocation.selection, &invocation.overrides)?;
    let found = project.find()?;
    let chosen = match mode {
        Mode::Check => found.lintable(),
        Mode::Format => found.formattable().map(|(path, _)| path).collect(),
    };
    Ok(chosen.into_iter().map(Path::to_path_buf).collect())
}

pub(crate) struct Session {
    project: ruff::Project,
}

pub(crate) struct PythonFiles<'a> {
    files: ruff::Found<'a>,
}

#[derive(Default)]
pub(crate) struct Formatted {
    pub(crate) code: u8,
    pub(crate) attempted: usize,
    pub(crate) failed: usize,
    pub(crate) too_deep: Vec<PathBuf>,
    pub(crate) summary: Vec<u8>,
    pub(crate) repeatable: bool,
}

fn named_markdown(name: Option<&OsStr>) -> bool {
    name.is_some_and(|name| name.as_encoded_bytes().ends_with(b".md"))
}

fn is_only_markdown(path: &Path, settings: &FormatterSettings) -> bool {
    named_markdown(path.file_name())
        && !matches!(
            settings.extension.get_source_type(path),
            SourceType::Python(_)
        )
}

fn exceeds_depth(source: &str) -> bool {
    depth::is_too_deep(source, depth::Syntax::Python, crate::nesting::fmt_levels())
}

impl Session {
    pub(crate) fn start(invocation: Invocation) -> Result<Self> {
        crate::child::watch_signals();
        ruff::set_up(&invocation.args)?;
        Ok(Self {
            project: ruff::Project::to_format(invocation.args)?,
        })
    }

    pub(crate) fn find(&self) -> Result<PythonFiles<'_>> {
        Ok(PythonFiles {
            files: crate::fmt::on_large_stacks(|| self.project.find())??,
        })
    }
}

impl PythonFiles<'_> {
    pub(crate) fn blocks(&self) -> Blocks {
        blocks_of(&self.files)
    }

    pub(crate) fn reach(&self) -> Reach {
        self.files.reach()
    }

    pub(crate) fn markdown_named_as_python(&self) -> HashSet<PathBuf> {
        self.files
            .formattable()
            .filter(|(path, settings)| {
                named_markdown(path.file_name()) && !is_only_markdown(path, settings)
            })
            .filter_map(|(path, _)| path.canonicalize().ok())
            .collect()
    }

    pub(crate) fn sources(&self) -> Vec<PathBuf> {
        self.files
            .formattable()
            .filter(|(path, settings)| !is_only_markdown(path, settings))
            .map(|(path, _)| path)
            .filter(|path| path.extension().is_none_or(|ext| ext != "toml"))
            .map(Path::to_path_buf)
            .collect()
    }

    pub(crate) fn leave_out(&mut self, paths: &HashSet<PathBuf>) {
        self.files.retain(|path, _| !paths.contains(path));
    }

    pub(crate) fn format(self, out: &mut (dyn Write + Send)) -> Result<Formatted> {
        let mut files = self.files;
        files.retain(|path, settings| !is_only_markdown(path, settings));
        format_found(files, out)
    }
}

fn format_found(files: ruff::Found<'_>, out: &mut (dyn Write + Send)) -> Result<Formatted> {
    let holds_python = files
        .formattable()
        .any(|(path, _)| path.extension().is_none_or(|ext| ext != "toml"));
    if !holds_python {
        return Ok(Formatted::default());
    }
    let limit = ruff::DepthLimit::new(exceeds_depth);
    let formatted = crate::fmt::on_large_stacks(|| files.format(&limit, out))??;
    Ok(Formatted {
        code: code(formatted.status),
        attempted: formatted.attempted,
        failed: formatted.failed,
        too_deep: formatted.too_deep,
        summary: formatted.summary,
        repeatable: formatted.repeatable,
    })
}

pub(crate) fn byte_range(start: usize, end: usize) -> OsString {
    format!("--range={}{start}-{end}", ruff::args::BYTES).into()
}

pub(crate) fn parse(
    mode: Mode,
    user_args: &[OsString],
    overrides: &[String],
) -> Result<Invocation, clap::Error> {
    let matches = matches(mode, user_args, overrides)?;
    let mut args = Args::from_arg_matches(&matches)?;
    if crate::cache::disabled() {
        args.leave_cache();
    } else if overrides.iter().any(|value| value == NO_CACHE) {
        args.leave_unnamed_cache();
    }
    let sub = matches
        .subcommand_matches(mode.subcommand())
        .ok_or_else(|| clap::Error::new(clap::error::ErrorKind::MissingSubcommand))?;
    let files: Vec<PathBuf> = sub
        .get_many::<PathBuf>("files")
        .map_or_default(|values| values.cloned().collect());
    let stdin_name = sub.get_one::<PathBuf>("stdin_filename").cloned();
    let stdin = stdin_name.is_some() || files.iter().any(|file| file.as_os_str() == "-");
    let explicit = |id: &str| {
        matches!(
            sub.value_source(id),
            Some(ValueSource::CommandLine | ValueSource::EnvVariable)
        )
    };
    if explicit("extension") {
        drop(MAPPED_EXTENSIONS.set(mapped_extensions(sub)));
    }
    let flag = |id: &str| explicit(id) && sub.get_flag(id);
    let fix = mode == Mode::Check && (flag("fix") || flag("fix_only"));
    let check = mode == Mode::Format && flag("check");
    let diff = flag("diff");
    let range = (mode == Mode::Format && explicit("range")).then(String::new);
    let one_config = mode == Mode::Check
        && ["show_files", "show_settings", "statistics", "watch"]
            .into_iter()
            .any(flag);
    let standalone = one_config || (mode == Mode::Check && explicit("add_noqa"));
    let selection = match mode {
        Mode::Format => user_args.to_vec(),
        Mode::Check => selection_args(sub, &files),
    };
    let notebook_stdout = stdin_name
        .as_ref()
        .is_some_and(|name| name.extension().is_some_and(|ext| ext == "ipynb"))
        && !diff
        && match mode {
            Mode::Check => fix,
            Mode::Format => !check,
        };
    Ok(Invocation {
        args,
        mode,
        user_args: user_args.to_vec(),
        notebook_stdout,
        selection,
        overrides: overrides.to_vec(),
        files,
        stdin,
        stdin_name,
        range,
        standalone,
        only_shows: mode == Mode::Check && (flag("show_files") || flag("show_settings")),
        one_config,
        listing: None,
    })
}

pub(crate) fn without_files(mode: Mode, invocation: &Invocation) -> Vec<OsString> {
    let args = &invocation.user_args;
    let named = |arg: &OsString| {
        invocation
            .files
            .iter()
            .any(|file| file.as_os_str() == arg.as_os_str())
    };
    let ambiguous = args.iter().filter(|arg| named(arg)).count() > invocation.files.len();
    let is_file = |at: usize| {
        let mut probe = args.clone();
        let Some(slot) = probe.get_mut(at) else {
            return false;
        };
        *slot = "rasp-probe".into();
        parse(mode, &probe, &invocation.overrides)
            .is_ok_and(|parsed| parsed.files.iter().any(|file| file == "rasp-probe"))
    };
    args.iter()
        .enumerate()
        .filter(|(at, arg)| !named(arg) || (ambiguous && !is_file(*at)))
        .map(|(_, arg)| arg.clone())
        .collect()
}

const SELECTION_VALUES: &[(&str, &str)] = &[
    ("exclude", "--exclude"),
    ("extend_exclude", "--extend-exclude"),
    ("extension", "--extension"),
];

const SELECTION_FLAGS: &[(&str, &str)] = &[
    ("respect_gitignore", "--respect-gitignore"),
    ("no_respect_gitignore", "--no-respect-gitignore"),
    ("force_exclude", "--force-exclude"),
    ("no_force_exclude", "--no-force-exclude"),
];

fn selection_args(sub: &clap::ArgMatches, files: &[PathBuf]) -> Vec<OsString> {
    let explicit = |id: &str| {
        matches!(
            sub.value_source(id),
            Some(ValueSource::CommandLine | ValueSource::EnvVariable)
        )
    };
    let mut args: Vec<OsString> = Vec::new();
    for (id, flag) in SELECTION_VALUES {
        if explicit(id)
            && let Some(values) = sub.get_raw(id)
        {
            for value in values {
                args.push((*flag).into());
                args.push(value.to_owned());
            }
        }
    }
    for (id, flag) in SELECTION_FLAGS {
        if explicit(id) && sub.get_flag(id) {
            args.push((*flag).into());
        }
    }
    args.extend(files.iter().map(|file| file.as_os_str().to_owned()));
    args
}

impl Invocation {
    pub(crate) fn with_args(&self, user_args: &[OsString]) -> Result<Self, clap::Error> {
        let mut invocation = parse(self.mode, user_args, &self.overrides)?;
        invocation.use_listing(self.listing.clone());
        Ok(invocation)
    }

    pub(crate) fn use_listing(&mut self, listing: Option<Arc<dyn Listing>>) {
        self.listing = listing.filter(|_| !self.standalone);
        self.args.use_listing(self.listing.clone());
    }

    pub(crate) fn may_write(&self) -> bool {
        ruff::set_up(&self.args).is_err() || self.args.may_write()
    }

    fn names_format(&self) -> bool {
        let mut args = self.user_args.iter().filter_map(|arg| arg.to_str());
        args.any(|arg| arg.split('=').next() == Some("--output-format"))
    }

    pub(crate) fn relays(&self) -> bool {
        self.notebook_stdout && std::env::var_os(CHILD).is_none()
    }
}

pub(crate) fn run(invocation: Invocation) -> Result<u8> {
    if invocation.relays() {
        return relay(&invocation, &invocation.user_args);
    }
    run_here(invocation)
}

pub(crate) fn places_read() -> [Vec<PathBuf>; 2] {
    [ruff::folders_read(), ruff::named_read()]
}

pub(crate) fn linted_files() -> usize {
    ruff::linted_files()
}

pub(crate) fn rehearse(runs: Vec<Invocation>) {
    ruff::rehearse(|| {
        for mut run in runs {
            run.args.leave_cache();
            drop(match run.mode {
                Mode::Check => check(run, None, None).map(drop),
                Mode::Format => Session::start(run)
                    .and_then(|session| session.find()?.format(&mut std::io::sink()).map(drop)),
            });
        }
    });
}

pub(crate) fn has_unread() -> bool {
    ruff::has_unread()
}

pub(crate) fn unread() -> Vec<(PathBuf, String)> {
    ruff::unread()
}

pub(crate) fn run_here(invocation: Invocation) -> Result<u8> {
    match invocation.mode {
        Mode::Format => {
            crate::child::watch_signals();
            ruff::refuse_standard_input(exceeds_depth);
            crate::fmt::on_large_stacks(|| ruff::run(invocation.args))?.map(code)
        }
        Mode::Check => {
            if invocation.stdin && !invocation.names_format() {
                ruff::fix_carefully();
            }
            check(invocation, None, None).map(code)
        }
    }
}

#[derive(Default)]
pub(crate) struct Linted {
    pub(crate) code: u8,
    pub(crate) found: Option<Found>,
    pub(crate) reach: Option<Reach>,
}

pub(crate) fn lint(invocation: Invocation, root: &Path) -> Result<Linted> {
    if invocation.relays() {
        return lint_notebook_stdin(&invocation, root);
    }
    ruff::fix_carefully();
    let (mut found, mut reach) = (None, None);
    let status = check(invocation, Some(&mut found), Some(&mut reach))?;
    Ok(Linted {
        code: code(status),
        found: found.map(|found| (findings(found, root), Vec::new())),
        reach,
    })
}

fn lint_notebook_stdin(invocation: &Invocation, root: &Path) -> Result<Linted> {
    let report = crate::crash::file()?.into_temp_path();
    let mut args: Vec<OsString> = ["--output-format", "json", "--output-file"]
        .into_iter()
        .map(OsString::from)
        .collect();
    args.push(report.as_os_str().to_owned());
    args.extend(invocation.user_args.iter().cloned());
    let code = relay(invocation, &args)?;
    let json = std::fs::read_to_string(&report)?;
    Ok(Linted {
        code,
        found: relayed(code, &json, root),
        reach: None,
    })
}

fn relayed(code: u8, json: &str, root: &Path) -> Option<Found> {
    crate::pipeline::parse_lint(json, root, root).or_else(|| {
        let unchecked = anyhow::anyhow!("ruff could not check the notebook on stdin");
        (code > 1).then(|| (Vec::new(), vec![ToolFailure::new("ruff", &unchecked)]))
    })
}

fn check(
    invocation: Invocation,
    findings: Option<&mut Option<ruff::Findings>>,
    reach: Option<&mut Option<Reach>>,
) -> Result<ExitStatus> {
    crate::child::watch_signals();
    ruff::refuse_sources_with(|source| {
        crate::nesting::python_too_deep(source).map(|reason| format!("{reason}, too deep to lint"))
    });
    let hooks = ruff::Hooks {
        findings,
        reach,
        shown: shown_by_ruff,
        escaped: crate::style::painted_or_patch,
    };
    ruff::chosen::choose_rules_with(ruff::chosen::Levels {
        rules: |path| chosen::of(path)?.python(),
        is_warning: |path, code| {
            level_of(path, &format!("ruff/{code}")) == Severity::Warn && !chosen::denies_warnings()
        },
    });
    let status = crate::fmt::on_large_stacks(|| ruff::run_with(invocation.args, hooks));
    note_undone();
    status?
}

fn shown_by_ruff(text: &str) -> Cow<'_, str> {
    match crate::slash::tool_text(text) {
        Cow::Borrowed(text) => crate::style::painted_or_patch(text),
        Cow::Owned(text) => Cow::Owned(crate::style::painted_or_patch(&text).into_owned()),
    }
}

fn note_undone() {
    for (path, undone) in ruff::undone::take() {
        let path = path.canonicalize().unwrap_or(path);
        match undone {
            ruff::undone::Undone::Read(error) => crate::skipped::unread(&path, &error),
            ruff::undone::Undone::Write(error) => crate::skipped::unsaved(&path, &error),
        }
    }
}

const MANY: usize = 8192;

fn findings(found: ruff::Findings, root: &Path) -> Vec<Diagnostic> {
    let applied = found.applied;
    let mut found = found.files;
    found.sort_by(|one, other| one.path().cmp(&other.path()));
    let count = found.iter().map(ruff::Packed::count).sum();
    let mut all = Vec::with_capacity(count);
    if count > MANY && !details::wanted() {
        let read = || read_at_once((std::mem::take(&mut found), applied), root, &mut all);
        if crate::fmt::on_large_stacks(read).is_ok() {
            return all;
        }
    }
    let mut rebase = Rebase::new(root);
    for file in found {
        read((&file, applied), &mut rebase, root, &mut all);
    }
    all
}

fn read_at_once(
    (found, applied): (Vec<ruff::Packed>, Applicability),
    root: &Path,
    all: &mut Vec<Diagnostic>,
) {
    let mut found = found.into_iter().peekable();
    while found.peek().is_some() {
        let mut count = 0;
        let group: Vec<ruff::Packed> = std::iter::from_fn(|| {
            let file = found.next_if(|_| count < MANY)?;
            count += file.count();
            Some(file)
        })
        .collect();
        let files: Vec<Vec<Diagnostic>> = group
            .into_par_iter()
            .map_init(
                || Rebase::new(root),
                |rebase, file| {
                    let mut all = Vec::with_capacity(file.count());
                    read((&file, applied), rebase, root, &mut all);
                    all
                },
            )
            .collect();
        for mut file in files {
            all.append(&mut file);
        }
    }
}

fn read(
    (file, applied): (&ruff::Packed, Applicability),
    rebase: &mut Rebase,
    root: &Path,
    all: &mut Vec<Diagnostic>,
) {
    let mut last: Option<(&str, Text)> = None;
    for finding in file.findings() {
        let told = finding.path.unwrap_or_default();
        let path = match &last {
            Some((before, path)) if *before == told => path.clone(),
            _ => rebase.path(told, root).into(),
        };
        last = Some((told, Text::clone(&path)));
        all.push(diagnostic(finding, path, applied));
    }
}

fn diagnostic(finding: ruff::Finding<'_>, path: Text, applied: Applicability) -> Diagnostic {
    let place = |at: Option<ruff::Position>| at.map_or((1, 1), |at| (at.line, at.column));
    let (line, column) = place(finding.start);
    let (end_line, end_column) = place(finding.end);
    let rule = format!("ruff/{}", finding.code.unwrap_or("syntax"));
    let severity = level_of(Path::new(finding.path.unwrap_or_default()), &rule);
    let diagnostic = Diagnostic {
        rule: rule.into(),
        severity,
        path,
        line,
        column,
        end_line,
        end_column,
        message: finding.message.into(),
        source: None,
        fixable: finding.fix.is_some_and(|fix| fix >= Applicability::Unsafe),
        unsafe_fix: finding.fix == Some(Applicability::Unsafe) && applied == Applicability::Safe,
    };
    details::record(&diagnostic, || {
        details::ruff(
            Path::new(finding.path.unwrap_or_default()),
            (line, column),
            (end_line, end_column),
            finding.repair,
        )
    });
    diagnostic
}

fn relay(invocation: &Invocation, args: &[OsString]) -> Result<u8> {
    let command = match invocation.mode {
        Mode::Check => "lint",
        Mode::Format => "fmt",
    };
    let mut input = Vec::new();
    _ = std::io::stdin().lock().read_to_end(&mut input)?;
    let mut child = crate::child::rasp()?
        .arg(command)
        .args(args)
        .env(CHILD, "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        drop(stdin.write_all(&input));
    }
    let output = child.wait_with_output()?;
    let is_refused = output.stdout.starts_with(&input)
        && invocation.stdin_name.as_ref().is_some_and(|name| {
            let change = match invocation.mode {
                Mode::Check => crate::keep::Change::Content,
                Mode::Format => crate::keep::Change::Layout,
            };
            crate::keep::of(name, &String::from_utf8_lossy(&input), change).is_some()
        });
    let stdout = if is_refused || output.stdout == input {
        output.stdout
    } else {
        ruff::notebook::in_order(&input, output.stdout)
    };
    rasp_write::stdout().lock().write_all(&stdout)?;
    Ok(output
        .status
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .unwrap_or(2))
}

const fn code(status: ExitStatus) -> u8 {
    match status {
        ExitStatus::Success => 0,
        ExitStatus::Failure => 1,
        ExitStatus::Error => 2,
    }
}

pub(crate) fn explain(rule: &str, rest: &[OsString]) -> Result<ExitCode> {
    let json = rest
        .windows(2)
        .any(|pair| matches!(pair, [flag, value] if flag == "--output-format" && value == "json"))
        || rest.iter().any(|arg| arg == "--output-format=json");
    if json && std::env::var_os(CHILD).is_none() {
        let output = crate::child::rasp()?
            .args(["lint", "--explain", rule])
            .args(rest)
            .env(CHILD, "1")
            .stderr(std::process::Stdio::inherit())
            .output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        let relative = SOURCE_PREFIX.as_ref().map_or_else(
            || text.to_string(),
            |pattern| {
                pattern
                    .replace_all(&text, |caps: &regex::Captures<'_>| {
                        let sep = caps.get(1).map_or("/", |m| m.as_str());
                        format!("\"file\": \"crates{sep}ruff_linter{sep}")
                    })
                    .into_owned()
            },
        );
        rasp_write::stdout().lock().write_all(relative.as_bytes())?;
        return Ok(ExitCode::from(
            output
                .status
                .code()
                .and_then(|code| u8::try_from(code).ok())
                .unwrap_or(2),
        ));
    }
    let mut command_line: Vec<OsString> = vec!["rasp".into(), "rule".into(), rule.into()];
    command_line.extend(rest.iter().cloned());
    let parsed = Args::command()
        .bin_name("rasp")
        .try_get_matches_from(command_line)
        .and_then(|matches| Args::from_arg_matches(&matches))
        .unwrap_or_else(|error| error.exit());
    Ok(ExitCode::from(code(ruff::run(parsed)?)))
}

#[derive(Debug)]
pub(crate) struct RuffCode {
    pub(crate) code: String,
    pub(crate) stable: usize,
    pub(crate) all: usize,
}

pub(crate) type Chosen = Arc<ruff::chosen::Chosen>;

pub(crate) fn is_rule(code: &str) -> bool {
    ruff::chosen::rule(code).is_some()
}

pub(crate) fn rules() -> Vec<String> {
    ruff::chosen::ids()
}

pub(crate) fn chosen(levels: &[(&str, Severity)]) -> Option<Chosen> {
    let (off, on): (Vec<_>, Vec<_>) = levels
        .iter()
        .filter_map(|(code, level)| Some((ruff::chosen::rule(code)?, *level)))
        .partition(|(_, level)| *level == Severity::Off);
    let rules = |some: Vec<(_, Severity)>| some.into_iter().map(|(rule, _)| rule).collect();
    (!levels.is_empty()).then(|| Arc::new(ruff::chosen::Chosen::new(rules(on), rules(off))))
}

fn level_of(path: &Path, rule: &str) -> Severity {
    chosen::level(path, rule)
        .filter(|level| *level != Severity::Off)
        .unwrap_or(Severity::Error)
}

pub(crate) fn ruff_code(code: &str) -> Option<RuffCode> {
    use ruff_linter::rule_selector::{PreviewOptions, RuleSelector};
    let selector: RuleSelector = code.parse().ok()?;
    let all = selector
        .all_rules()
        .filter(|rule| !rule.is_removed())
        .count();
    if all == 0 {
        return None;
    }
    let stable = selector.rules(&PreviewOptions::default()).count();
    let (prefix, suffix) = selector.prefix_and_code();
    Some(RuffCode {
        code: format!("{prefix}{suffix}"),
        stable,
        all,
    })
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::path::Path;
    use std::sync::Mutex;

    use rasp_grep::ignore::{WalkBuilder, WalkState};
    use ruff::removed::was_removed;

    use super::{extension, may_list_ignored, relayed};
    use crate::config::Config;

    #[test]
    fn the_extension_of_a_path_is_the_one_that_the_standard_library_reads() {
        let names = [
            "a.py",
            "a",
            ".py",
            "..py",
            "a..py",
            "a.",
            ".",
            "..",
            "a.b.pyi",
            "\u{e9}.py",
            "a-.py",
            "a.py\\b",
            "a.\u{e9}",
            "a_.ipynb",
            "",
        ];
        for folder in ["", "/", "b/", "b.py/", "./", "../", "b\\"] {
            for end in ["", "/", "/.", "//", "/.."] {
                for name in names {
                    let text = format!("{folder}{name}{end}");
                    let path = Path::new(&text);
                    let want = path.extension().map(OsStr::as_encoded_bytes);
                    assert_eq!(extension(path), want, "{text}");
                }
            }
        }
    }

    #[test]
    fn only_a_ruff_config_that_extends_another_may_hide_a_setting() {
        let asks = |name: &str, text: &str| {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join(name), text).unwrap();
            may_list_ignored(dir.path(), &Config::default(), &[])
        };
        for (name, text) in [
            ("pyproject.toml", "[tool.tox.env.x]\nextend = true\n"),
            ("pyproject.toml", "[tool.ruff]\nline-length = 90\n"),
            ("pyproject.toml", "extend = \"base.toml\"\n"),
            ("ruff.toml", "[lint]\nextend = \"base.toml\"\n"),
            ("ruff.toml", "[lint]\nextend-select = [\"B\"]\n"),
        ] {
            assert!(!asks(name, text), "{name}: {text}");
        }
        for (name, text) in [
            ("pyproject.toml", "[tool.ruff]\nextend = \"base.toml\"\n"),
            ("pyproject.toml", "tool.ruff.extend = \"base.toml\"\n"),
            (
                "pyproject.toml",
                "[tool]\n\"ruff\" = { \"extend\" = \"b\" }\n",
            ),
            ("pyproject.toml", "[tool.tox]\nextend = true\nbroken\n"),
            ("pyproject.toml", "[tool.ruff]\nrespect-gitignore = false\n"),
            ("ruff.toml", "extend = \"base.toml\"\n"),
            (".ruff.toml", "extend = \"base.toml\"\r\n"),
        ] {
            assert!(asks(name, text), "{name}: {text}");
        }
    }

    #[test]
    fn a_child_that_ends_without_a_report_is_a_failure() {
        let root = Path::new("/project");
        let (found, failed) = relayed(2, "", root).unwrap();
        assert_eq!(found, []);
        assert_eq!(
            failed[0].message,
            "ruff could not check the notebook on stdin"
        );
        assert!(relayed(0, "", root).is_none());
        assert!(relayed(1, "", root).is_none());
    }

    #[test]
    fn only_a_folder_removed_during_the_walk_was_removed() {
        let dir = tempfile::tempdir().unwrap();
        let folders = ["one", "two"].map(|name| dir.path().join(name));
        for folder in &folders {
            std::fs::create_dir_all(folder).unwrap();
        }
        let errors = Mutex::new(Vec::new());
        WalkBuilder::new(dir.path())
            .threads(1)
            .build_parallel()
            .run(|| {
                Box::new(|entry| {
                    match entry {
                        Err(err) => errors.lock().unwrap().push(err),
                        Ok(entry) if entry.depth() == 1 => folders
                            .iter()
                            .filter(|folder| *folder != entry.path())
                            .for_each(|folder| std::fs::remove_dir(folder).unwrap()),
                        Ok(_) => (),
                    }
                    WalkState::Continue
                })
            });
        let errors = errors.into_inner().unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors.iter().all(was_removed), "{errors:?}");
        for folder in &folders {
            std::fs::create_dir_all(folder).unwrap();
        }
        assert!(!errors.iter().any(was_removed), "it is there again");
        let missing = WalkBuilder::new(dir.path().join("missing")).build();
        assert!(!missing.filter_map(Result::err).any(|err| was_removed(&err)));
    }
}
