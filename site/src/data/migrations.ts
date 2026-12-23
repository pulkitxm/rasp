import data from "./migrations.json";

export type File = { name: string; text: string };
type Repo = {
  repo: string;
  commit: string;
  gone: string[];
  left: string[];
  waiting: string[];
  files: number;
  lines: number;
  packages: number;
  lock_lines: number | null;
};

export const { rasp, date, survey, weight } = data;
const languages: Record<string, string> = {
  json: "json",
  toml: "toml",
  yaml: "yaml",
  flake8: "ini",
};
export const language = (file: File) =>
  file.text.startsWith("#!")
    ? "bash"
    : (languages[file.name.split(".").at(-1)!] ?? "text");
export const repos = data.repos as Repo[];
export const all = repos.filter((row) => row.left.length === 0);
export const none = repos.filter((row) => row.gone.length === 0);
export const some = repos.filter(
  (row) => row.gone.length > 0 && row.left.length > 0,
);
export const onlyEslint = none.filter((row) =>
  row.left.every((tool) => tool === "ESLint"),
);

const tools = [...new Set(repos.flatMap((row) => [...row.gone, ...row.left]))];
const having = (kind: "gone" | "left" | "waiting", name: string) =>
  repos.filter((row) => row[kind].includes(name)).length;
export const byTool = tools
  .map((tool) => ({
    tool,
    gone: having("gone", tool),
    left: having("left", tool),
  }))
  .toSorted((a, b) => b.gone / (b.gone + b.left) - a.gone / (a.gone + a.left));

const listed = 3;
export const waiting = [...new Set(repos.flatMap((row) => row.waiting))]
  .map((hook) => ({ hook, repos: having("waiting", hook) }))
  .toSorted((a, b) => b.repos - a.repos)
  .slice(0, listed);

export const shorter = repos.filter((row) => row.lines < 0).length;
export const longer = repos.filter((row) => row.lines > 0).length;
export const same = repos.length - shorter - longer;
const byLines = repos.toSorted((a, b) => a.lines - b.lines);
export const best = byLines[0];
export const worst = byLines.at(-1)!;

export const withPackages = repos.filter((row) => row.packages > 0);
export const packages = withPackages.reduce(
  (sum, row) => sum + row.packages,
  0,
);
export const lock = repos
  .filter((row) => row.lock_lines)
  .toSorted((a, b) => b.lock_lines! - a.lock_lines!)[0];

export const shown = data.shown.map((row) => ({
  ...repos.find((found) => found.repo === row.repo)!,
  before: row.before as File[],
  after: row.after as File[],
  kept: row.kept as string[],
}));
