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
  tool_s: number;
  rasp_s: number;
  rasp_found: number;
  rasp_refused: number;
  migrated: string[];
};

export const steps = data.steps as Step[];
export const { survey, rasp, date, machine } = data;
export const install = data.installs[`rasp@${rasp}` as "rasp@0.1.6"];
export const unpack = data.installs["rasp unpacked"];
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
export const clean = (step: Step) =>
  step.rasp_found === 0 && step.rasp_refused === 0;
export const faster = (own: Step[]) =>
  own.filter((step) => step.rasp_s < step.tool_s);
export const fasterRuns = steps.filter(
  (step) => step.rasp_run_s < step.tool_run_s,
);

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
