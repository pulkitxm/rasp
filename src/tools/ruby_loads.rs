#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Loads {
    Named,
    Beside,
    Elsewhere,
}

const OPENING: [char; 3] = [' ', '\t', '('];
const OWN_PLACE: [&str; 2] = ["__dir__", "__FILE__"];
const FINDERS: [&str; 8] = [
    "Dir[",
    "Dir.",
    "Dir::",
    "load_file",
    "load_yaml",
    "inject_defaults!",
    "$LOAD_PATH",
    "$:",
];
const READERS: [&str; 13] = [
    "`",
    "%x",
    "Bundler.",
    "CSV.",
    "ENV",
    "FileList",
    "FileTest",
    "Find.",
    "IO.",
    "IO::",
    "Open3",
    "Pathname",
    "parse_file",
];
const PURE: [&str; 10] = [
    "absolute_path",
    "basename",
    "dirname",
    "expand_path",
    "extname",
    "fnmatch",
    "join",
    "path",
    "realpath",
    "split",
];
const ABOVE: [&str; 4] = ["dirname(__dir__", "dirname(File", ".parent", "pwd"];

pub(super) fn required_beside(code: &str) -> impl Iterator<Item = &str> {
    code.split("require_relative").skip(1).filter_map(literal)
}

pub(super) fn required(code: &str) -> impl Iterator<Item = &str> {
    code.split("require")
        .skip(1)
        .filter(|after| after.starts_with(OPENING))
        .filter_map(literal)
}

fn is_continued(after: &str, name: &str) -> bool {
    let end = after.find(name).map(|at| at + name.len() + 1);
    let rest = end.and_then(|end| after.get(end..)).unwrap_or_default();
    rest.trim_start_matches([' ', '\t'])
        .starts_with(['+', '%', '.'])
}

fn literal(after: &str) -> Option<&str> {
    let after = after.trim_start_matches(OPENING);
    let quote = after.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    after.get(1..)?.split(quote).next()
}

pub(super) fn of(code: &str) -> Loads {
    let mut is_certain = true;
    let found = code.lines().map(|line| {
        let start = line.trim_start();
        if start.starts_with('#') && !start.starts_with("#{") {
            return Loads::Named;
        }
        let (seen, is_whole) = without_text(line);
        is_certain &= is_whole;
        let hides_text = seen.contains(['/', '`'])
            || ["%(", "%[", "%{", "%r"]
                .iter()
                .any(|open| seen.contains(open));
        of_code(
            line,
            if is_certain && !hides_text {
                &seen
            } else {
                line
            },
        )
    });
    let found = found.max().unwrap_or(Loads::Named);
    if found == Loads::Beside && code.lines().any(leaves_the_folder) {
        return Loads::Elsewhere;
    }
    found
}

fn leaves_the_folder(line: &str) -> bool {
    if line.contains("require_relative") && of_line(line) == Loads::Named {
        return false;
    }
    let up = line.split(['\'', '"', '/']).filter(|part| *part == "..");
    let from_the_file = line.contains("__FILE__") && !line.contains("dirname");
    up.count() > usize::from(from_the_file) || ABOVE.iter().any(|above| line.contains(above))
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn reads_a_file(code: &str) -> bool {
    let asks_file = ["File.", "File::"].iter().any(|file| {
        code.split(file).skip(1).any(|after| {
            let name = after.split(|letter| !is_word(letter)).next();
            name.is_some_and(|name| {
                name.starts_with(char::is_lowercase) && !PURE.contains(&name.trim_end_matches('?'))
            })
        })
    });
    let goes_on = ["File", "FileTest", "IO", "Dir"].iter().any(|name| {
        let before = code.trim_end().strip_suffix(name);
        before.is_some_and(|before| !before.ends_with(is_word))
    });
    asks_file || goes_on || READERS.iter().any(|reader| code.contains(reader))
}

fn of_line(line: &str) -> Loads {
    of_code(line, &without_text(line).0)
}

fn of_code(line: &str, code: &str) -> Loads {
    if reads_a_file(code) {
        return Loads::Elsewhere;
    }
    let finds = FINDERS.iter().any(|finder| code.contains(finder));
    let searched = if finds { line } else { code };
    let places = OWN_PLACE.iter().any(|place| searched.contains(place));
    let mut found = match (finds, places) {
        (false, false) => Loads::Named,
        (_, true) => Loads::Beside,
        (true, false) => Loads::Elsewhere,
    };
    for word in [
        "require",
        "require_relative",
        "load",
        "autoload",
        "eval",
        "exec",
        "open",
        "popen",
        "spawn",
        "system",
    ] {
        for at in calls(code, word) {
            let after = line.get(at + word.len()..).unwrap_or_default();
            let named =
                literal(after).filter(|name| !name.contains("#{") && !is_continued(after, name));
            let one = match (word, named) {
                ("require_relative", Some(_)) => Loads::Named,
                ("require", Some(name)) if !name.starts_with(['.', '/']) => Loads::Named,
                (_, Some(_)) => Loads::Elsewhere,
                _ => Loads::Beside,
            };
            found = found.max(one);
        }
    }
    found
}

fn calls<'a>(code: &'a str, word: &'a str) -> impl Iterator<Item = usize> + 'a {
    code.match_indices(word)
        .map(|(at, _)| at)
        .filter(move |at| {
            let before = code.get(..*at).unwrap_or_default();
            let after = code.get(at + word.len()..).unwrap_or_default();
            let after = after.trim_start_matches([' ', '\t']);
            !before.ends_with(is_word)
                && !before.ends_with([':', '@', '$'])
                && !before.trim_end().ends_with("def")
                && after.starts_with(|next: char| {
                    is_word(next) || matches!(next, '(' | '"' | '\'' | ':')
                })
                && !code
                    .get(at + word.len()..)
                    .is_some_and(|rest| rest.starts_with(|next: char| is_word(next) || next == ':'))
        })
}

const fn closing(open: char) -> Option<char> {
    match open {
        '[' => Some(']'),
        '(' => Some(')'),
        '{' => Some('}'),
        '<' => Some('>'),
        _ => None,
    }
}

struct Text {
    end: char,
    has_code: bool,
}

fn without_text(line: &str) -> (String, bool) {
    let mut code = String::with_capacity(line.len());
    let mut around: Vec<(Text, u32)> = Vec::new();
    let mut text = None;
    let mut braces = 0;
    let mut before = ' ';
    let mut letters = line.chars().peekable();
    let blank = |code: &mut String, letter: char| {
        code.extend(std::iter::repeat_n(' ', letter.len_utf8()));
    };
    while let Some(letter) = letters.next() {
        if let Some(Text { end, has_code }) = text {
            if letter == end {
                text = None;
                code.push(letter);
            } else {
                blank(&mut code, letter);
                if letter == '\\' {
                    if let Some(escaped) = letters.next() {
                        blank(&mut code, escaped);
                    }
                } else if letter == '#' && has_code && letters.next_if_eq(&'{').is_some() {
                    code.push(' ');
                    around.push((Text { end, has_code }, std::mem::take(&mut braces)));
                    text = None;
                }
            }
            before = letter;
            continue;
        }
        match letter {
            '#' if before.is_whitespace() && letters.peek() != Some(&'{') => break,
            '?' if !is_word(before) && !matches!(before, ')' | ']') => {
                code.push(letter);
                if let Some(quote) = letters.next_if(|next| matches!(next, '\'' | '"')) {
                    blank(&mut code, quote);
                }
            }
            '%' => {
                code.push(letter);
                if let Some(kind) = letters.next_if(|next| "wWiIqQ".contains(*next)) {
                    code.push(kind);
                    let end = letters.peek().and_then(|open| closing(*open));
                    text = end.map(|end| Text {
                        end,
                        has_code: "WIQ".contains(kind),
                    });
                    if text.is_some() {
                        code.extend(letters.next());
                    }
                    before = kind;
                    continue;
                }
            }
            '}' if braces == 0 && !around.is_empty() => {
                if let Some((outer, outer_braces)) = around.pop() {
                    text = Some(outer);
                    braces = outer_braces;
                }
                code.push(' ');
            }
            _ => {
                if matches!(letter, '\'' | '"') {
                    text = Some(Text {
                        end: letter,
                        has_code: letter == '"',
                    });
                }
                braces += u32::from(letter == '{');
                braces = braces.saturating_sub(u32::from(letter == '}'));
                code.push(letter);
            }
        }
        before = letter;
    }
    (code, text.is_none() && around.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{Loads, of};

    #[test]
    fn a_cop_that_only_speaks_of_loading_names_all_its_code() {
        for code in [
            "require 'rubocop'\nrequire \"rubocop-ast\"\n",
            "require_relative '../../lib/cops/one'\n",
            "def_node_matcher :bad?, '(send nil? :load ...)'\n",
            "MSG = 'Do not load records here...'\n",
            "x = 1 # we require a name, see __dir__\n",
            "MSG = 'Set require: false'\n",
            "RESTRICT_ON_SEND = %i[require load autoload].freeze\n",
            "  {:require :load} ...\n",
            "def load(node)\nend\n",
            "add(load: 1, é: 'é load é')\n",
            "MSG = \"Use `#{name}` in %<file>s, not File.read\"\n",
            "path = File.join('a', File.basename(name)) + File::SEPARATOR\n",
            "# `File.read` it's fine\n  # ENV\n",
            "\"#{names.map { |name| \"File.read #{name}\" }}\"\n",
        ] {
            assert_eq!(of(code), Loads::Named, "{code}");
        }
    }

    #[test]
    fn code_that_finds_files_below_its_folder_stays_beside_it() {
        for code in [
            "Dir[File.join(__dir__, 'cop', '*.rb')].each { |file| require file }\n",
            "Dir[File.expand_path('../cop/*.rb', __FILE__)].each { |file| require file }\n",
            "Dir[\"#{__dir__}/cop/*.rb\"].each { |file| require file }\n",
            "%w[a b].each { |name| require_relative name }\n",
            "require_relative \"cop/#{name}\"\n",
            "require_relative './' + 'beside'\n",
            "require __dir__ + '/one'\n",
            "$LOAD_PATH.unshift(__dir__)\nrequire 'one'\n",
            "require_relative '../x'\nrequire File.join(__dir__, 'y')\n",
            "'open require é",
        ] {
            assert_eq!(of(code), Loads::Beside, "{code}");
        }
    }

    #[test]
    fn code_that_reads_from_another_folder_is_told_apart() {
        for code in [
            "require './lib/cops/one'\n",
            "Dir['lib/cops/*.rb'].each { |f| require File.expand_path(f) }\n",
            "Dir[File.join(File.dirname(__dir__), 'lib/*.rb')].each { |f| require f }\n",
            "Dir[File.join(__dir__, '../lib/*.rb')].each { |f| require f }\n",
            "require File.expand_path('../../lib/one', __FILE__)\n",
            "require File.expand_path('../..', __FILE__)\n",
            "require File.dirname(__FILE__) + '/../lib/one'\n",
            "root = File.expand_path('..', __dir__)\nrequire root\n",
            "load 'cops/one.rb'\n",
            "$LOAD_PATH.unshift(\"cops\")\nrequire \"one\"\n",
            "$:.unshift 'cops'\n",
            "require_relative '../' + name\n",
            "RuboCop::ConfigLoader.inject_defaults!('config/default.yml')\n",
            "eval(File.read('cops/one.rb'))\n",
            "WORDS = YAML.load_file('config/words.yml')\n",
            "WORDS = \"in #{File.read('words.txt')}\"\n",
            "WORDS = \"#{{ a: \"}\" }} #{File.read('words.txt')}\"\n",
            "WORDS = [/[\"']/, File.read('words.txt')]\n",
            "WORDS = \"one\ntwo\" + File.read('words.txt')\n",
            "WORDS = %(it's) + File.read('words.txt')\n",
            "WORDS = ::File::read('words.txt')\n",
            "WORDS = File.new('words.txt').read\n",
            "WORDS = File.read(File.join(__dir__, 'words.txt'))\n",
            "WORDS = CSV.read('words.csv')\n",
            "WORDS = `cat words.txt`\n",
            "WORDS = %x(cat words.txt)\n",
            "WORDS = IO.popen('cat words.txt').read\n",
            "ON = File.file?('flag')\n",
            "ON = File.size('flag') > 1\n",
            "ON = ENV['ON']\n",
            "WORDS = <<~X\n  in #{File.read('words.txt')}\n#{File.read('words.txt')}\nX\n",
            "#{File.read('words.txt')}\n",
            "WORDS = File\n  .read('words.txt')\n",
            "WORDS = [?\", File.read('words.txt'), ?\"]\n",
            "ON = FileTest.exist?('words/on.txt')\n",
            "RuboCop::ConfigLoader.load_yaml_configuration('config/default.yml')\n",
            "ON = ENV.fetch('ON', nil)\n",
            "system('true')\n",
        ] {
            assert_eq!(of(code), Loads::Elsewhere, "{code}");
        }
    }
}
