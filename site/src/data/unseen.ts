import fixData from "./fix-effects.json";
import ciData from "./local-ci.json";

type Sums = {
  changed: number;
  files: number;
  broken: number;
  tests: number;
  comments: number;
  again: number;
  claims: number;
};
type Compared = {
  step: string;
  tool: string;
  projects: number;
  rasp: Sums;
  official: Sums;
  findings?: { both: number; rasp_only: number; official_only: number };
};

const commands: Record<string, string> = {
  check: "rasp check --fix",
  deadcode: "rasp deadcode --fix",
  lint: "rasp lint --fix",
  "lint-all": "rasp lint --fix, every rule on",
  spell: "rasp spell --fix",
};

const compared: Compared[] = fixData.compared;

export const effects = {
  projects: fixData.projects,
  tested: fixData.tested,
  rasp: fixData.rasp,
  tools: fixData.tools,
  rows: compared.map((row) => ({
    ...row,
    command: commands[row.step] ?? row.step,
  })),
};

const changeNames: Record<string, string> = {
  source: "A source file",
  config: "A config file",
  lock: "The lockfile",
  outside: "An outside file in `inputs`",
  environment: "A variable that a script reads",
  setting: "A variable that the tool reads",
  tool: "Another version of the tool",
  "own file": "A file that the task writes itself",
  stopped: "The run was killed and started again",
  "two at once": "Two runs at the same time",
  "left behind": "A process that the task leaves behind",
};

export const localCi = {
  ...ciData,
  rows: Object.entries(ciData.changes).map(([name, counts]) => ({
    name: changeNames[name] ?? name,
    ...counts,
  })),
};
