import data from "./battle.json";

type Counts = Partial<Record<string, number>>;
type Part = {
  files: number;
  judged: number;
  differ: number;
  unchanged: number;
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
  const [kind, set] = key.split("-");
  const name = names[kind] ?? `${kind[0].toUpperCase()}${kind.slice(1)}`;
  if (set === "biome") {
    return `${name} in Biome projects`;
  }
  return set === "large" ? `${name}, large files` : name;
};
const inSet = ({ kind }: Kind) => kind.split("-")[1] ?? "plain";
const projects = kinds.filter((row) => ["plain", "biome"].includes(inSet(row)));
const large = kinds.filter((row) => inSet(row) === "large");
const peers = kinds.filter((row) =>
  ["black", "oxfmt", "swiftformat"].includes(inSet(row)),
);
if (!data.chosen || !projects.length || !large.length || peers.length < 3) {
  throw new Error("battle.json is not from a whole run of eval/battle.py");
}

const total = (from: Kind[], pick: (row: Kind) => number) =>
  from.reduce((found, row) => found + pick(row), 0);
const sum = (pick: (row: Kind) => number) =>
  total(
    kinds.filter((row) => inSet(row) === "plain"),
    pick,
  );

const columns = [
  ["Stopped", (counts: Counts) => (counts.crash ?? 0) + (counts.hang ?? 0)],
  ["Left alone", (counts: Counts) => counts.left ?? 0],
  ["Refused", (counts: Counts) => counts.refused ?? 0],
  ["Meaning", (counts: Counts) => counts.meaning ?? 0],
  ["White space", (counts: Counts) => counts.space ?? 0],
  ["Lost text", (counts: Counts) => counts.lost ?? 0],
  ["Second run", (counts: Counts) => counts.again ?? 0],
] as const;

const faults = (
  part: "plain" | "changed",
  from: Kind[],
  sides: readonly ("rasp" | "other")[] = ["rasp", "other"],
) => ({
  head: ["Language", "Formatter", "Files", ...columns.map(([name]) => name)],
  rows: from
    .filter((row) => row[part].files)
    .flatMap((row) =>
      sides.map((side) => [
        title(row.kind),
        side === "rasp" ? "rasp" : `${row.other} ${versions[row.other]}`,
        number(row[part].files),
        ...columns.map(([, pick]) => number(pick(row[part][side]))),
      ]),
    ),
});

export const plainFaults = faults("plain", projects);
export const changedFaults = faults("changed", projects);
export const largeFaults = faults("plain", large);
export const peerFaults = faults("plain", peers, ["other"]);

const same = (differ: number, files: number) =>
  files ? `${(Math.floor(1000 * (1 - differ / files)) / 10).toFixed(1)}%` : "-";

const costsOf = (from: Kind[], showsSame = true) => ({
  head: [
    "Language",
    "Formatter",
    ...(showsSame
      ? ["Same output", "Same, of files that change", "Changed by neither"]
      : []),
    "rasp, processor time",
    "Other, processor time",
    "rasp, memory",
    "Other, memory",
  ],
  rows: from.map(({ kind, other, plain }) => [
    title(kind),
    other,
    ...(showsSame
      ? [
          same(plain.differ, plain.files),
          same(plain.differ, plain.files - plain.unchanged),
          number(plain.unchanged),
        ]
      : []),
    `${number(plain.rasp.cpu_s)} s`,
    `${number(plain.other.cpu_s)} s`,
    `${number(plain.rasp.memory_mb)} MB`,
    `${number(plain.other.memory_mb)} MB`,
  ]),
});

export const costs = costsOf(projects);
export const largeCosts = costsOf(large);
export const peerCosts = costsOf(peers, false);

export const causes = {
  head: ["Language", "Cause", "Files", "Why"],
  rows: kinds.flatMap((row) =>
    row.causes.map(({ cause, files, reason }) => [
      title(row.kind),
      cause,
      number(files),
      reason,
    ]),
  ),
};

export const battle = {
  date: data.date,
  projects: number(data.projects),
  chosen: number(data.chosen),
  files: number(sum((row) => row.plain.files)),
  changed: number(sum((row) => row.changed.files)),
  large: number(total(large, (row) => row.plain.files)),
  content: number(
    total(projects, ({ plain, changed }) => plain.content + changed.content),
  ),
  alike: number(
    total(projects, ({ plain, changed }) => plain.alike + changed.alike),
  ),
  rasp: versions.rasp,
};
