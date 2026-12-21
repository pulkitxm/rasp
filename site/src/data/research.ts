import {
  byId,
  ciTime,
  comparisons,
  median,
  seconds,
  summary,
  times,
  type Comparison,
} from "./benchmarks";

export type Range = {
  id: string;
  tool: string;
  command: string;
  n: number;
  median: number;
  p25: number;
  p75: number;
};

function quantile(values: number[], q: number) {
  const sorted = values.toSorted((a, b) => a - b);
  const position = (sorted.length - 1) * q;
  const low = Math.floor(position);
  const high = Math.ceil(position);
  return sorted[low] + (sorted[high] - sorted[low]) * (position - low);
}

const toRange = (row: Comparison): Range => {
  const speedups = row.points.map((point) => point.speedup);
  return {
    id: row.id,
    tool: row.tool,
    command: row.command,
    n: row.points.length,
    median: row.median,
    p25: quantile(speedups, 0.25),
    p75: quantile(speedups, 0.75),
  };
};

export const comparisonsShown = comparisons.length;

export const ranges: Range[] = comparisons
  .map(toRange)
  .toSorted((a, b) => b.median - a.median);

export const nodeAndPython = ["prettier", "eslint", "black", "flake8"].map(
  byId,
);
export const rustNative = ["biome", "oxlint", "ruff-format", "ruff-check"].map(
  byId,
);

export const publicCi = summary.ci;
export const ciRuns = ciTime;
export const configFiles = summary.config_files;
export const wholeRepository = summary.whole_repository;

export const ciMedianRatio = median(
  ciTime.repos.map((row) => row.baseline_first_s / row.rasp_first_s),
);

export type Fix = {
  prs: number[];
  open?: boolean;
  before: string;
  after: string;
};

export const fixes: Fix[] = [
  {
    prs: [245],
    open: true,
    before:
      "rasp lint re-ran itself as a child process to collect each engine's JSON since #225",
    after:
      "oxlint, ruff and the external linters run in rasp's own process, with the same output and exit codes",
  },
  {
    prs: [247],
    before: "every file path was canonicalized on its own",
    after:
      "once per directory: on a 1,000-file Python repo lint went from 170 to 84 ms and fmt from 224 to 135 ms",
  },
  {
    prs: [240],
    before:
      "rasp spell built typos' file-type policy before it started walking",
    after:
      "the walk and the policy build overlap: 31 to 21 ms in an empty directory, where typos takes 26 ms",
  },
  {
    prs: [241],
    before: "clang-tidy ran its 64-file chunks one at a time",
    after:
      "chunks run in parallel: rasp lint on facebook/react-native went from 144.2 to 87.9 s cold",
  },
  {
    prs: [251],
    before: "clang-tidy results were never cached",
    after:
      "a cache per translation unit: a warm run on facebook/react-native went from 207.6 to 42.5 s, with the same findings",
  },
  {
    prs: [256],
    before: ".component.html files were formatted as plain HTML",
    after:
      "they are formatted as Angular templates, as prettier does: 228 of 228 compared files identical, up from 212",
  },
  {
    prs: [239],
    before:
      "empty Astro tags were not self-closed as prettier-plugin-astro does",
    after:
      "self-closed in every astroCompressHTML mode, with the jsx mode output unchanged on 1,806 files",
  },
  {
    prs: [258, 261],
    before: "rasp fmt started a second copy of rasp to run ruff",
    after:
      "ruff runs in rasp's own process with byte-identical output: on CI runners fastapi went from 0.86x to 1.18x of ruff, httpx from 1.01x to 1.11x and flask from 0.86x to 0.95x",
  },
  {
    prs: [259],
    before: "prettier's parser option was ignored with a warning",
    after:
      "the parser picks the formatter, in overrides too: 2,334 of 2,334 JSON files match prettier on shadcn/ui, mermaid and jest, up from 2,328",
  },
  {
    prs: [253],
    before:
      "the rasp action saved only the task cache, and nothing after a failing run",
    after:
      "it restores and saves rasp's per-file results and ruff's cache too, also after a failing run",
  },
  {
    prs: [235],
    before:
      "some commands, flags, config keys and environment variables had no test that ran the real binary",
    after:
      "end-to-end journeys cover them, and the bugs they found are fixed, each with a test",
  },
  {
    prs: [257],
    open: true,
    before:
      "in a monorepo, a package's rasp.toml applied only when rasp ran inside that package",
    after:
      "each file uses its nearest rasp.toml, so results are the same from the root, the package or a path",
  },
];

export const highlights: { label: string; text: string }[] = [
  {
    label: "#51",
    text: "rasp fmt aborted on deeply nested files in oven-sh/bun; it now formats on 64 MiB stacks and reports files nested past 1,000 levels as errors.",
  },
  {
    label: "#44",
    text: "Committed Python virtualenvs and site-packages folders were checked and formatted; they are now skipped like other dependency folders.",
  },
  {
    label: "#94",
    text: "Checking one file rewrote a project's whole result cache; the cache is now split into 256 shards, so a run touches only the shards of its files.",
  },
  {
    label: "#86 to #105",
    text: "A run of fixes for formatting differences from prettier in TypeScript, JSX, Vue, Angular templates, SCSS and CSS.",
  },
  {
    label: "#117",
    text: "rasp lint let cargo rewrite a stale Cargo.lock; it now runs clippy with --locked and reports a stale lockfile instead.",
  },
];

const ratio = (value: number) => `${value.toFixed(2)}x`;
const spread = (values: number[]) =>
  [Math.min(...values), Math.max(...values)].map(times);

const [nodeLow, nodeHigh] = spread(nodeAndPython.map((row) => row.median));
const [rustLow, rustHigh] = spread(rustNative.map((row) => row.median));

export const headings = {
  time: `Against Node and Python tools rasp is ${nodeLow} to ${nodeHigh} faster; against Rust tools it lands between ${rustLow} and ${rustHigh}`,
  ci: `The usual lint and format job took ${ratio(ciMedianRatio)} as long as rasp in real GitHub Actions runs`,
  config: "A config nothing runs drifts, so keep rasp.toml small and enforced",
  testing: "Running rasp on real repositories found bugs no synthetic test had",
};

export const findings = [
  {
    href: "#ci",
    text: `Real CI jobs: ${Math.round(ciTime.totals.baseline_first_s)} s of the usual lint and format jobs against ${Math.round(ciTime.totals.rasp_first_s)} s with rasp on ${ciTime.repos.length} public repositories, the usual job taking ${ratio(ciMedianRatio)} as long at the median.`,
  },
  {
    href: "#time",
    text: `On the same files, rasp fmt is ${times(byId("prettier").median)} faster than prettier and rasp lint ${times(byId("eslint").median)} faster than ESLint.`,
  },
  {
    href: "#ci-simulated",
    text: `A simulated quality job, installing the tools and running format check, lint and spell check, takes a median ${seconds(summary.ci.classic.median_cold_s)} with the classic tools and ${seconds(summary.ci.rasp.median_cold_s)} with rasp, cold.`,
  },
];
