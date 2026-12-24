import data from "./wide.json";

type Row = {
  scope: string;
  case: string;
  tool: string;
  cache: string;
  tool_cache: string;
  repos: number;
  runs: number;
  files: number | null;
  listed: number | null;
  rasp_ms: number | null;
  tool_ms: number | null;
  rasp_spread: number | null;
  tool_spread: number | null;
  speedup: number | null;
  speedup_q1: number | null;
  speedup_q3: number | null;
  faster: number;
  same: number;
  slower: number;
  left_out: Record<string, number>;
};

type Measured = Row & {
  rasp_ms: number;
  tool_ms: number;
  rasp_spread: number;
  tool_spread: number;
  speedup: number;
  speedup_q1: number;
  speedup_q3: number;
};

type Alone = {
  case: string;
  cache: string;
  language: string | null;
  repos: number;
  ms: number | null;
  ms_q1: number | null;
  ms_q3: number | null;
  ms_max: number | null;
  spread: number | null;
  incomplete: number;
  failed: number;
  over_limit: number;
};

type Runner = {
  runner: string;
  rasp: string;
  rasp_commit: string;
  runs: number;
  limit_s: number;
  target_s: number;
  max_files: number;
  tools: Record<string, string>;
  cpus: Record<string, number>;
  cores: number[];
  dates: string[];
  medians: number;
  timed_runs: number;
  changed_files: number;
  comparisons: Row[];
  alone: Alone[];
  repos: { name: string; language: string; url: string; commit: string }[];
};

export const runners = data.runners as Runner[];

export const cacheOf = (row: Row) =>
  row.cache === "warm" && row.tool_cache === "none"
    ? "warm, the tool has none"
    : row.cache;

const subjects: Record<string, string> = {
  prettier: "the files prettier checks",
  biome: "the files Biome formats",
  eslint: "the files ESLint lints",
  oxlint: "the files oxlint lints",
  ruff: "Python",
  black: "Python",
  flake8: "Python",
  js: "JavaScript",
  python: "Python",
  go: "Go",
  rust: "Rust",
  c: "C and C++",
  java: "Java",
  kotlin: "Kotlin",
  dart: "Dart",
  shell: "Shell",
  terraform: "Terraform",
  php: "PHP",
  ruby: "Ruby",
  docker: "Dockerfiles",
  actions: "GitHub Actions",
  sql: "SQL",
  swift: "Swift",
};

const toolNames: Record<string, string> = {
  rg: "ripgrep",
  biome: "Biome",
  black: "Black",
  eslint: "ESLint",
  flake8: "Flake8",
  dart: "dart",
  shellcheck: "ShellCheck",
  swiftlint: "SwiftLint",
  rubocop: "RuboCop",
};

const flags: Record<string, string> = { fmt: "fmt --check" };

export function describeCase(name: string) {
  const [command, ...rest] = name.split("-");
  const subject = rest.join("-");
  return {
    command: `rasp ${flags[command] ?? command}`,
    subject: subject ? subjects[subject] : null,
  };
}

export const toolName = (tool: string) => toolNames[tool] ?? tool;

export const scopeNames: Record<string, string> = {
  repo: "whole repository",
  package: "one package",
  file: "one file",
};

export const measured = (runner: Runner) =>
  runner.comparisons.filter(
    (row): row is Measured => row.repos > 0 && row.speedup != null,
  );

export const isSlower = (row: Row) =>
  row.speedup != null && Math.round(row.speedup * 100) < 100;

export const slower = (runner: Runner) =>
  measured(runner)
    .filter(isSlower)
    .toSorted((a, b) => a.speedup - b.speedup);

export function paired(runner: Runner, scope: string) {
  const rows = measured(runner).filter((row) => row.scope === scope);
  return rows
    .filter((row) => row.cache !== "warm")
    .map((row) => ({
      ...row,
      warm: rows.find(
        (other) =>
          other.cache === "warm" &&
          other.case === row.case &&
          other.tool === row.tool,
      ),
    }))
    .toSorted((a, b) => a.speedup - b.speedup);
}

export function commands(runner: Runner) {
  const rows = runner.alone.filter((row) => row.language == null);
  return rows
    .filter((row) => row.cache !== "warm" && row.ms != null)
    .map((row) => ({
      ...row,
      warm: rows.find(
        (other) => other.cache === "warm" && other.case === row.case,
      ),
    }));
}

export const unmeasured = (runner: Runner) =>
  runner.comparisons.filter((row) => row.repos === 0 && row.cache !== "warm");

export const reasonsOf = (row: Row) =>
  Object.entries(row.left_out)
    .map(([reason, count]) => `${count} ${reason}`)
    .join(", ") || "none";

export const systemOf = (runner: Runner) => runner.runner.split("-")[0];

export const notMeasured = (runner: Runner) =>
  (data.missing as Record<string, string[]>)[systemOf(runner)] ?? [];

export const missingSystems = ["linux", "macos", "windows"].filter(
  (system) => !runners.some((entry) => systemOf(entry) === system),
);

export const filesUsed = (row: Row) =>
  row.listed ? `${row.files} of ${row.listed}` : "own walk";

export function duration(value: number | null | undefined) {
  if (value == null) return "n/a";
  if (value < 10) return `${value.toFixed(1)} ms`;
  if (value < 1000) return `${Math.round(value)} ms`;
  return `${(value / 1000).toFixed(2)} s`;
}

export const speed = (value: number) =>
  `${value >= 10 ? value.toFixed(1) : value.toFixed(2)}x`;

export const share = (value: number) => `${Math.round(value * 100)}%`;
