import { median } from "./benchmarks";
import data from "./ci-steps.json";

type Step = {
  repo: string;
  commit: string;
  job: string;
  tools: string[];
  install: string;
  tool_run_s: number;
  rasp_run_s: number;
  rasp_runs: number;
  tool_s: number;
  rasp_s: number;
  tool_fails: boolean;
  rasp_fails: boolean;
  rasp_found: number;
  rasp_refused: number;
  migrated: string[];
};

export const steps = data.steps as Step[];
export const { survey, rasp, machine } = data;
export const date = data.dates.join(" to ");
export const install = data.install_s;
export const unpack = data.unpack_s;
export const leftOut = data.left_out;
export const readIn = "0.1.6";
export const known = survey.kinds.part + survey.kinds.whole;
export const repositories = new Set(steps.map((step) => step.repo)).size;

const bare = (tool: string) =>
  tool.replace(/(?<=.)@[^@/]*$/, "").replace(/^@biomejs\//, "");
export const toolsOf = (step: Step) => step.tools.map(bare).join(" and ");
export const versionsOf = (step: Step) =>
  step.tools
    .map((tool) => tool.replace(/^@biomejs\//, "").replace(/(?<=.)@/, " "))
    .join(" and ");
export const workflow = (step: Step) =>
  `https://github.com/${step.repo}/blob/${step.commit}/.github/workflows/${step.job.split("#")[0]}`;
export const passes = steps.filter((step) => !step.rasp_fails);
export const warned = passes.filter((step) => step.rasp_found > 0);
export const failing = steps.filter((step) => step.tool_fails);
export const faster = (own: Step[]) =>
  own.filter((step) => step.rasp_s < step.tool_s);

export const outcome = (step: Step) => {
  if (!step.rasp_fails) return "passes";
  return step.tool_fails ? "fails, allowed" : "fails";
};

const words: Record<string, string> = {
  goes: "removed",
  stays: "kept",
  ready: "preinstalled",
};
export const installOf = (step: Step) => words[step.install];

export const kinds = Object.keys(words).map((kind) => {
  const own = steps.filter((step) => step.install === kind);
  return {
    kind,
    steps: own,
    faster: faster(own).length,
    tool: median(own.map((step) => step.tool_s)),
    rasp: median(own.map((step) => step.rasp_s)),
  };
});

export const byTool = [
  ...Map.groupBy(
    steps.filter((step) => step.install === "goes"),
    toolsOf,
  ),
]
  .map(([tool, own]) => ({
    tool,
    steps: own.length,
    now: median(own.map((step) => step.tool_s)),
    rasp: median(own.map((step) => step.rasp_s)),
  }))
  .toSorted((a, b) => b.now / b.rasp - a.now / a.rasp);

const gain = (step: Step) => step.tool_s - step.rasp_s;
const ordered = steps.toSorted((a, b) => gain(b) - gain(a));
export const best = ordered[0];
export const worst = ordered.at(-1)!;

export const fasterAndPasses = faster(passes);
export const fasterRuns = steps.filter(
  (step) => step.rasp_run_s < step.tool_run_s,
);
export const bestPassing = ordered.find((step) => !step.rasp_fails)!;
