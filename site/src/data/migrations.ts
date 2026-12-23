import data from "./migrations.json";

export type File = { name: string; text: string };
type Repo = {
  repo: string;
  commit: string;
  gone: string[];
  left: string[];
  waiting: string[];
  swapped: boolean;
  files: number;
  lines: number;
  packages: number;
  lock_lines: number | null;
  failed: string | null;
};

export const { rasp, date, survey, weight } = data;
const languages = ["json", "toml", "yaml"];
export const language = (file: File) =>
  languages.find((ending) => file.name.endsWith(`.${ending}`)) ?? "text";
export const repos = data.repos as Repo[];
export const all = repos.filter((row) => row.left.length === 0);
export const failed = repos.filter((row) => row.failed);
export const none = repos.filter((row) => row.gone.length === 0 && !row.failed);
export const some = repos.filter(
  (row) => row.gone.length > 0 && row.left.length > 0,
);
export const onlyEslint = none.filter((row) =>
  row.left.every((tool) => tool === "ESLint"),
);

export const swapped = repos.filter((row) => row.swapped);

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

const remarks: Record<string, string> = {
  "yadm-dev/yadm":
    "Import sorting is lost here: isort is gone, and the new list of rules has no I, which is the group that sorts imports.",
  "matplotlib/viscm":
    "The option --exit-non-zero-on-fix is lost here, which a comment in the old file calls important for CI.",
};
export const shown = data.shown.map((row) => ({
  remark: remarks[row.repo],
  ...repos.find((found) => found.repo === row.repo)!,
  before: row.before as File[],
  after: row.after as File[],
  kept: row.kept as string[],
}));
