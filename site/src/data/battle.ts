import data from "./battle.json";

type Counts = Partial<Record<string, number>>;
type Part = {
  files: number;
  judged: number;
  differ: number;
  content: number;
  alike: number;
  rasp: Counts;
  other: Counts;
};
type Cause = {
  cause: string;
  files: number;
  reason:
    | "on purpose"
    | "fault of rasp"
    | "limit of rasp"
    | "fault of the other"
    | "layout";
};
type Kind = {
  kind: string;
  other: string;
  plain: Part;
  changed: Part;
  causes: Cause[];
};

const kinds = data.kinds as Kind[];
const versions = data.versions as Record<string, string>;
const number = (value = 0) => value.toLocaleString("en-US");
const names: Record<string, string> = {
  javascript: "JavaScript",
  typescript: "TypeScript",
  css: "CSS",
  scss: "SCSS",
  less: "Less",
  json: "JSON",
  markdown: "Markdown",
  mdx: "MDX",
  yaml: "YAML",
  graphql: "GraphQL",
  html: "HTML",
  c: "C",
  cpp: "C++",
  php: "PHP",
  sql: "SQL",
};
const title = (key: string) => {
  const kind = key.replace("-biome", "");
  const name = names[kind] ?? `${kind[0].toUpperCase()}${kind.slice(1)}`;
  return kind === key ? name : `${name} in Biome projects`;
};
const sum = (pick: (row: Kind) => number) =>
  kinds
    .filter(({ kind }) => !kind.endsWith("-biome"))
    .reduce((total, row) => total + pick(row), 0);

const columns = [
  ["Stopped", (counts: Counts) => (counts.crash ?? 0) + (counts.hang ?? 0)],
  ["Left alone", (counts: Counts) => counts.left ?? 0],
  ["Refused", (counts: Counts) => counts.refused ?? 0],
  ["Meaning", (counts: Counts) => counts.meaning ?? 0],
  ["White space", (counts: Counts) => counts.space ?? 0],
  ["Lost text", (counts: Counts) => counts.lost ?? 0],
  ["Second run", (counts: Counts) => counts.again ?? 0],
] as const;

const faults = (part: "plain" | "changed") => ({
  head: ["Language", "Formatter", "Files", ...columns.map(([name]) => name)],
  rows: kinds
    .filter((row) => row[part].files)
    .flatMap((row) =>
      (["rasp", "other"] as const).map((side) => [
        side === "rasp" ? title(row.kind) : "",
        side === "rasp" ? "rasp" : `${row.other} ${versions[row.other]}`,
        number(row[part].files),
        ...columns.map(([, pick]) => number(pick(row[part][side]))),
      ]),
    ),
});

export const plainFaults = faults("plain");
export const changedFaults = faults("changed");

export const costs = {
  head: [
    "Language",
    "Formatter",
    "Same output",
    "rasp, processor time",
    "Other, processor time",
    "rasp, memory",
    "Other, memory",
  ],
  rows: kinds.map(({ kind, other, plain }) => [
    title(kind),
    other,
    `${(100 * (1 - plain.differ / plain.files)).toFixed(1)}%`,
    `${number(plain.rasp.cpu_s)} s`,
    `${number(plain.other.cpu_s)} s`,
    `${number(plain.rasp.memory_mb)} MB`,
    `${number(plain.other.memory_mb)} MB`,
  ]),
};

export const causes = {
  head: ["Language", "Cause", "Files", "Why"],
  rows: kinds.flatMap((row) =>
    row.causes.map(({ cause, files, reason }, at) => [
      at ? "" : title(row.kind),
      cause,
      number(files),
      reason,
    ]),
  ),
};

export const battle = {
  date: data.date,
  projects: number(data.projects),
  files: number(sum((row) => row.plain.files)),
  changed: number(sum((row) => row.changed.files)),
  content: number(sum((row) => row.plain.content + row.changed.content)),
  alike: number(sum((row) => row.plain.alike + row.changed.alike)),
  rasp: versions.rasp,
};
