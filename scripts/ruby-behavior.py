import argparse
import random
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

DEFAULTS = Path(__file__).parent.parent / "crates/rasp-ruby/src/config/default.yml"
FOLDERS = 40
CONFIG = """AllCops:
  TargetRubyVersion: 3.3
  SuggestExtensions: false
"""

STYLES = {
    "Style/ConditionalAssignment": "  EnforcedStyle: assign_inside_condition\n"
    "  IncludeTernaryExpressions: true\n"
}

RUNNER = r"""
require 'timeout'
$VERBOSE = nil
$stderr = File.open(File::NULL, 'w')
ERRORS = [ArgumentError, FrozenError, NameError, RuntimeError, TypeError, ZeroDivisionError].freeze
TEXTS = [%w[abc b] << '', ['', 'ab', 'xa']].freeze
LISTS = [[[], [1, 2], [2, 3, 1]], [[1], [3, 1], []]].freeze
HASHES = [[{}, { k: 1 }, { k: false }], [{ k: nil }, { k: 2, z: 1 }, {}]].freeze
FLAGS = [true, false].product([true, false, nil], [true, false])
INPUTS = FLAGS.each_with_index.flat_map do |flags, i|
  [0, 1].map do |j|
    number = j.zero? ? i % 4 : (i + 1) % 3
    [*flags, number, j + 1, TEXTS[j][i % 3], LISTS[j][i % 3], HASHES[j][i % 3]]
  end
end

def outcome(name, input)
  trace = []
  input = Marshal.load(Marshal.dump(input))
  value = Timeout.timeout(0.3, Timeout::ExitException) { send(name, trace, *input) }
  [trace, value.equal?(trace) ? :trace : value].inspect.gsub(/0x\h+/, '')
rescue Timeout::ExitException
  'endless'
rescue *ERRORS => e
  [trace, e.class].inspect.gsub(/0x\h+/, '')
end

Dir[File.join(ARGV[0], '*/*.rb')].sort_by { |path| File.basename(path) }.each do |file|
  name = File.basename(file, '.rb')
  load file
  puts "#{name} #{INPUTS.map { |input| outcome(name, input) }.join('|')}"
rescue SyntaxError
  puts "#{name} invalid"
end
"""

CONDITIONS = """a|b|c|x > y|x == y|x != y|x <= 1|x.zero?|x == 0|x.nil?|s.empty?|s == ''|s.size > 0
s.length == 0|l.empty?|l.any?|l.size == 0|h.key?(:k)|h.keys.include?(:k)|s.nil?|!s.nil?|s =~ /b/
s.match?(/a/)|x.even?|x % 2 == 0|l.include?(x)|s.is_a?(String)|a.nil?|x >= 1 && x <= 2|l.first == 1
(x == 1 @@ x == 2)|l[0] == 1|l.select { ~e~ e > 1 }.first|l.map { ~e~ e + 1 }.include?(2)
l.count == 0|s.start_with?("a")|s[0] == "a"|h[:k]|h.fetch(:k, nil)|l.find { ~e~ e == x }|not(a)
!!b|(a)|!(x > y)|!(a && b)|!x.zero?|l.none? { ~e~ e == 1 }|!l.any? { ~e~ e.even? }|!l.empty?
defined?(x)|x.between?(0, 1)|a && defined? x|!defined? z|!s.is_a? String|s.start_with? "a"
(x == 1)..(x == 2)|(a and b)|x == 1 && !l.include?(x)|x.eql? y|!a & b"""

VALUES = r"""x|y|s|1|'q'|"w"|nil|x + 1|x - y|s + "z"|"#{s}"|"#{x}#{y}"|s.to_s|l.map { ~e~ e.to_s }
l.map { ~e~ [e, 1] }.to_h|l.reduce(0) { ~m, e~ m + e }|l.inject { ~m, e~ m + e }|l.sort.first
l.sort { ~p, q~ q <=> p }|l.reverse.first|[x, y].max|l.each_with_index.map { ~e, i~ e * i }
h.map { ~k, v~ [k, v] }|h.select { ~k, v~ v }|h.reject { ~k, v~ v }.keys|if a then x else y end
l.dup.push(x)|l.flatten|Array(l).length|s.gsub("a", "b")|s.sub(/a/, "")|x.to_f / 2|format("%d", x)
"%s-%s" % [x, y]|[1, 2, 3].freeze|{ :k => x }|{ "k" => x, :z => y }|l.compact.size
l.each_with_object([]) { ~e, m~ m << e }|-> (e) { e + 1 }.call(x)|proc { ~e~ e }.call(y)
lambda { ~e~ e }.(x)|l.inject(:+)|l&.size|x.!|(x if a)|begin; x; end|(a and b)|(a or b)|[*l, x]
l.take_while { ~e~ e < 2 }|h.each_with_object({}) { ~(k, v), m~ m[k] = v }|x.send(:+, 1)|x ** 2
h.to_a.to_h { ~k, v~ [k, v.to_s] }|s.each_char.to_a|s.split("").size|(x..y).to_a|x.clamp(0, 1)
(0..x).each_slice(2).to_a"""

STATEMENTS = r"""t << V
t << N
t.push(W) if C
t.push(W) unless C
z = W;; t << z
K C;; B;; end
K C;; B;; else;; B;; end
if C;; B;; elsif C;; B;; else;; B;; end
if C;; B;; elsif C;; B;; end
case x;; when 0 then t << V;; when 1, 2;; B;; else;; B;; end
case;; when C;; B;; when C then t << 5;; end
l.each do |e|;; t << e;; L;; end
for e in l do;; t << e;; L;; end
l.each_with_index do |e, i|;; t << e;; L;; end
return if C
return t << 7 unless C
begin;; B;; raise "e" if C;; rescue StandardError => e;; t << :r;; ensure;; t << :n;; end
begin;; B;; raise "e" if C;; rescue RuntimeError;; t << :r;; end
z = K C;; W;; else;; W;; end;; t << z
n = 0;; while n < 3;; n += 1;; t << n;; end
n = 0;; until !(n < 3);; n += 1;; t << n;; end
t << (C ? V : V)
z = s;; z = W if C;; t << z
a and t << N
b or t << N
t << (C)
w = nil;; w ||= W;; t << w
w = [x, y];; p1, p2 = w;; t << p1 << p2
loop do;; B;; break;; end
K C; t << V; else t << V; end
K C then t << V else t << V end
K C; t << V else K C then t << 1 else t << 2 end end
if C;; B;; else;; K C;; B;; end;; end
K C;; K C;; B;; end;; end
if C;; else;; B;; end
K C;; B;; else;; end
if C;; t << x;; B;; else;; t << x;; B;; end
if C;; B;; t << x;; else;; B;; t << x;; end
if (q = V);; t << q;; B;; end
v = W;; v = v ? v : V;; t << v
v = nil;; v = V unless v;; v = V if v.nil?;; t << v
k = 0;; begin;; k += 1;; t << k;; end while !(k > 2)
t << "a" \;; "b#{x}" + s
[[1, 2], [3, 4]].each do |e, f|;; next K C;; t << e << f;; L;; end
i = x;; i = i + 1;; i = i - y if C;; t << i
K C and not a;; B;; else;; B;; end
K C || !b;; B;; else;; B;; end
t << (K C then V else V end)
K C then;; B;; else;; B;; end
K C;; B;; else t << V;; B;; end
K C then;; B;; else t << V;; B;; end
K C;;; B;; else t << V end
K C;t << N;else t << N end
if C;t << N;t << N;else t << N;; B;; end
z = if C;; V;; elsif C;; W and V;; else;; V if C;; end;; t << z
z = case x;; when 0 then V;; when 1;; W or V;; else V;; end;; t << z
z = case x;; in 0 then V;; in Integer;; W and V;; end;; t << z
t << if C;; V;; elsif C;; W;; else;; x == y;; end
a && t << (C ? V : V)
z = (C ? V : V);; t << z
if C;; t << V if C;; end
unless C;; t << V unless C;; end
t << "#{[1.50, 'a', :b]} #{%w[a b]} #{1..2}".to_s"""


def options(text):
    entries = text.replace("\n", "|").split("|")
    bars = [re.sub(r"(?<!=)~", "|", entry) for entry in entries]
    return [entry.replace("@@", "||") for entry in bars]


class Writer:
    def __init__(self, seed):
        self.random = random.Random(seed)
        self.conditions = options(CONDITIONS)
        self.values = options(VALUES)
        self.statements = STATEMENTS.split("\n")

    def in_parentheses(self, code):
        return f"({code})" if " " in code else code

    def condition(self, depth=0):
        chance = self.random.random()
        if depth > 1 or chance < 0.45:
            return self.random.choice(self.conditions)
        inner = self.in_parentheses(self.condition(depth + 1))
        if chance < 0.7:
            return ("!" if chance < 0.6 else "not ") + inner.removeprefix("!")
        operator = self.random.choice(["&&", "||"])
        return f"{inner} {operator} {self.in_parentheses(self.condition(depth + 1))}"

    def value(self):
        if self.random.random() < 0.1:
            condition = self.in_parentheses(self.condition(1))
            return self.random.choice(
                [f"({condition} ? x : y)", f"{condition} ? true : false"]
            )
        return self.random.choice(self.values)

    def body(self, depth, is_loop=False):
        count = self.random.choice([1, 1, 1, 2])
        lines = "".join(self.statement(depth, is_loop) for _ in range(count))
        return lines.removesuffix("\n")

    def fill(self, letter, depth):
        if letter == "K":
            return self.random.choice(["if", "unless"])
        if letter == "N":
            return str(self.random.randrange(9))
        if letter == "C":
            return self.condition()
        if letter in "BL":
            return self.body(depth + 1, letter == "L")
        value = self.value()
        return self.in_parentheses(value) if letter == "V" else value

    def statement(self, depth=0, is_loop=False):
        choices = self.statements[:5] if depth > 2 else self.statements
        if is_loop and self.random.random() < 0.1:
            choices = ["next if C", "next unless C"]
        parts = self.random.choice(choices).split(";; ")
        filled = [
            re.sub(r"\b[KNCBLVW]\b", lambda found: self.fill(found[0], depth), part)
            for part in parts
        ]
        return "\n".join(filled) + "\n"

    def method(self, name):
        body = "".join(
            self.statement() for _ in range(self.random.choice([1, 2, 2, 3]))
        )
        end = self.random.choice(["t\n", "return t\n", "", "nil\n"])
        return f"def {name}(t, a, b, c, x, y, s, l, h)\n{body}{end}end\n"


def configuration(index, chance):
    if index % 2 == 0:
        return CONFIG + "  NewCops: enable\n"
    cops = re.findall(r"^(?:Layout|Lint|Style)/\w+", DEFAULTS.read_text(), re.MULTILINE)
    share = chance.choice([0.1, 0.3, 0.6])
    chosen = [cop for cop in cops if chance.random() < share]
    enabled = [f"{cop}:\n  Enabled: true\n{STYLES.get(cop, '')}" for cop in chosen]
    return CONFIG + "  DisabledByDefault: true\n" + "".join(enabled)


def outcomes(runner, folder):
    command = ["ruby", str(runner), str(folder)]
    lines = subprocess.run(command, capture_output=True, text=True, check=True).stdout
    return dict(line.split(" ", 1) for line in lines.splitlines())


def main():
    parser = argparse.ArgumentParser(
        description="Compare what generated Ruby programs do before and after rasp lint --fix."
    )
    parser.add_argument("rasp", type=Path)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--programs", type=int, default=4000)
    parser.add_argument("--show", type=int, default=3)
    parser.add_argument("--keep", type=Path)
    arguments = parser.parse_args()
    writer = Writer(arguments.seed)
    names = [f"m{index:05}" for index in range(arguments.programs)]
    programs = {name: writer.method(name) for name in names}
    paths = {name: f"{index % FOLDERS}/{name}.rb" for index, name in enumerate(names)}
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        runner = root / "runner.rb"
        runner.write_text(RUNNER)
        before, after = root / "before", root / "after"
        for side in (before, after):
            for index in range(FOLDERS):
                (side / str(index)).mkdir(parents=True)
            for name, text in programs.items():
                (side / paths[name]).write_text(text)
        rasp = str(arguments.rasp.resolve())
        for index in range(FOLDERS):
            config = configuration(index, writer.random)
            (after / str(index) / ".rubocop.yml").write_text(config)
            command = [rasp, "lint", "--fix", "."]
            subprocess.run(
                command, cwd=after / str(index), capture_output=True, check=False
            )
        corrected = {name: (after / paths[name]).read_text() for name in names}
        if arguments.keep:
            shutil.copytree(root, arguments.keep, dirs_exist_ok=True)
        want, got = outcomes(runner, before), outcomes(runner, after)
    valid = [name for name in names if want[name] != "invalid"]
    changed = [name for name in valid if corrected[name] != programs[name]]
    different = [name for name in changed if want[name] != got[name]]
    print(
        f"{len(valid)} valid programs, {len(changed)} changed, {len(different)} differ"
    )
    for name in different[: arguments.show]:
        print(f"\n{paths[name]}\n{programs[name]}\n=>\n\n{corrected[name]}")
    raise SystemExit(bool(different) or not changed)


if __name__ == "__main__":
    main()
