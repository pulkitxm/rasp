#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Loads {
    Named,
    Beside,
    Elsewhere,
}

const OPENING: [char; 3] = [' ', '\t', '('];
const OWN_PLACE: [&str; 2] = ["__dir__", "__FILE__"];
const READERS: [&str; 16] = [
    "Dir[",
    "Dir.",
    "File.binread",
    "File.exist",
    "File.foreach",
    "File.open",
    "File.read",
    "IO.binread",
    "IO.foreach",
    "IO.read",
    "Pathname",
    "load_file",
    "load_yaml",
    "inject_defaults!",
    "$LOAD_PATH",
    "$:",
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
    let found = code.lines().map(of_line).max().unwrap_or(Loads::Named);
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

fn of_line(line: &str) -> Loads {
    let code = without_text(line);
    let reads = READERS.iter().any(|reader| code.contains(reader));
    let searched = if reads { line } else { &code };
    let places = OWN_PLACE.iter().any(|place| searched.contains(place));
    let mut found = match (reads, places) {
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
        "open",
    ] {
        for at in calls(&code, word) {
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
    let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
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

fn without_text(line: &str) -> String {
    let mut code = String::with_capacity(line.len());
    let mut quote = None;
    let mut escaped = false;
    let mut before = ' ';
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        let is_code = match quote {
            Some(_) if escaped => {
                escaped = false;
                false
            }
            Some(open) => {
                escaped = letter == '\\';
                if letter == open {
                    quote = None;
                }
                letter == open
            }
            None if letter == '#' && before.is_whitespace() => break,
            None if letter == '%'
                && let Some(kind) = letters.next_if(|next| "wWiIqQ".contains(*next)) =>
            {
                code.push(letter);
                quote = letters.peek().and_then(|open| closing(*open));
                before = kind;
                code.push(kind);
                if quote.is_some() {
                    code.extend(letters.next());
                }
                continue;
            }
            None => {
                quote = matches!(letter, '\'' | '"').then_some(letter);
                true
            }
        };
        if is_code {
            code.push(letter);
        } else {
            code.extend(std::iter::repeat_n(' ', letter.len_utf8()));
        }
        before = letter;
    }
    code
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
            "'open require é",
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
            "$LOAD_PATH.unshift(__dir__)\nrequire 'one'\n",
            "require_relative '../x'\nrequire File.join(__dir__, 'y')\n",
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
        ] {
            assert_eq!(of(code), Loads::Elsewhere, "{code}");
        }
    }
}
