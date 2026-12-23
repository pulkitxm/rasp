import { median } from "./benchmarks";
import data from "./upkeep.json";

type Counts = Record<string, number>;
type Row = {
  repo: string;
  commit: string;
  files: number;
  errors: number;
  rules: Counts;
  left_errors: number;
  left: Counts;
  again: number;
  blank_ends: number;
  changed: number;
  python: number;
  strings: number;
  score: number | null;
};

export const { rasp, date } = data;
export const example = data.example;
export const repos = data.repos as unknown as Row[];

export const total = (counts: Counts) =>
  Object.values(counts).reduce((sum, count) => sum + count, 0);

export const found = repos.reduce((sum, row) => sum + total(row.rules), 0);
export const left = repos.reduce((sum, row) => sum + total(row.left), 0);
export const clean = repos.filter((row) => total(row.left) === 0);
export const passing = repos.filter((row) => row.left_errors === 0);
export const passingBefore = repos.filter((row) => row.errors === 0);
export const again = repos.filter((row) => row.again > 0);
export const otherAgain = again.filter((row) => row.blank_ends < row.again);
export const emDash = byRuleLeft("no-em-dash");
export const python = repos.filter((row) => row.python > 0);
export const strings = repos
  .filter((row) => row.strings > 0)
  .toSorted((a, b) => b.strings - a.strings);
export const mostStrings = strings.slice(0, 2);
export const stringFiles = strings.reduce((sum, row) => sum + row.strings, 0);
export const pythonFiles = python.reduce((sum, row) => sum + row.python, 0);
export const scored = repos
  .flatMap(({ repo, score }) => (score === null ? [] : [{ repo, score }]))
  .toSorted((a, b) => b.score - a.score);
export const score = median(scored.map((row) => row.score));
export const rulesLeft = median(
  repos.map((row) => Object.keys(row.left).length),
);
export const mostRulesLeft = Math.max(
  ...repos.map((row) => Object.keys(row.left).length),
);

function byRuleLeft(rule: string) {
  return repos.reduce((sum, row) => sum + (row.left[rule] ?? 0), 0);
}

const names = [...new Set(repos.flatMap((row) => Object.keys(row.rules)))];
export const byRule = names
  .map((rule) => ({
    rule,
    repos: repos.filter((row) => row.rules[rule]).length,
    left: repos.filter((row) => row.left[rule]).length,
  }))
  .toSorted((a, b) => b.repos - a.repos || a.rule.localeCompare(b.rule));

export const neverFixed = byRule.filter((row) => row.left === row.repos);
export const listed = byRule.slice(0, 7);
