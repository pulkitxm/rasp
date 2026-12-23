import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import {
  best,
  bestPassing,
  byTool,
  failing,
  known,
  outcome,
  passes,
  rasp,
  readIn,
  warned,
  faster,
  fasterAndPasses,
  install,
  kinds,
  steps,
  survey,
  toolsOf,
  unpack,
  versionsOf,
  workflow,
  worst,
} from "../src/data/ci-steps.ts";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const plan = Bun.TOML.parse(read("../../eval/ci-steps.toml")).step;

describe("steps of real workflows", () => {
  test("shows every step of the plan and no other", () => {
    const key = (step) => `${step.repo}@${step.commit} ${step.job}`;
    expect(steps.map(key)).toEqual(plan.map(key));
    expect(new Set(steps.map((step) => step.repo)).size).toBeGreaterThanOrEqual(
      30,
    );
  });

  test("puts every step in one kind and counts the slower ones too", () => {
    const shown = kinds.flatMap((kind) => kind.steps);
    expect(shown.length).toBe(steps.length);
    expect(new Set(shown).size).toBe(steps.length);
    expect(kinds.reduce((sum, kind) => sum + kind.faster, 0)).toBe(
      faster(steps).length,
    );
    for (const kind of kinds) expect(kind.steps.length).toBeGreaterThan(0);
  });

  test("charges rasp for its install in every step", () => {
    for (const step of steps)
      expect(step.rasp_s).toBeGreaterThanOrEqual(
        Math.round((step.rasp_run_s + install) * 100) / 100 - 0.01,
      );
    expect(unpack).toBeLessThan(install);
  });

  test("charges a tool for its install only where the step takes it away", () => {
    for (const step of steps)
      if (step.install === "goes")
        expect(step.tool_s).toBeGreaterThan(step.tool_run_s);
      else expect(step.tool_s).toBeCloseTo(step.tool_run_s, 2);
  });

  test("names the largest gain and the largest loss", () => {
    const gains = steps.map((step) => step.tool_s - step.rasp_s);
    expect(best.tool_s - best.rasp_s).toBe(Math.max(...gains));
    expect(worst.tool_s - worst.rasp_s).toBe(Math.min(...gains));
  });

  test("shows tools by their short name and links the workflow at its commit", () => {
    const step = {
      tools: ["@biomejs/biome@2.5.1", "rustfmt"],
      repo: "a/b",
      commit: "c",
      job: "ci.yml#web",
    };
    expect(toolsOf(step)).toBe("biome and rustfmt");
    expect(versionsOf(step)).toBe("biome 2.5.1 and rustfmt");
    expect(workflow(step)).toBe(
      "https://github.com/a/b/blob/c/.github/workflows/ci.yml",
    );
  });

  test("groups the steps whose tool goes", () => {
    expect(byTool.reduce((sum, row) => sum + row.steps, 0)).toBe(
      steps.filter((step) => step.install === "goes").length,
    );
  });

  test("a step passes by its exit code, not by its findings", () => {
    const raw = JSON.parse(read("../src/data/ci-steps.json")).steps;
    expect(passes.length).toBe(raw.filter((step) => !step.rasp_fails).length);
    expect(warned.length).toBeGreaterThan(0);
    expect(fasterAndPasses.length).toBe(
      raw.filter((step) => step.rasp_s < step.tool_s && !step.rasp_fails)
        .length,
    );
    expect(outcome(bestPassing)).toBe("passes");
    expect(outcome({ rasp_fails: false, tool_fails: true })).toBe("passes");
    expect(outcome({ rasp_fails: true, tool_fails: false })).toBe("fails");
    expect(outcome({ rasp_fails: true, tool_fails: true })).toBe(
      "fails, allowed",
    );
    const allowed = plan.filter((step) => step.may_fail);
    expect(failing.map((step) => step.job).sort()).toEqual(
      allowed.map((step) => step.job).sort(),
    );
  });

  test("what was read by hand belongs to the measured version", () => {
    expect(rasp).toBe(readIn);
  });

  test("every step has a time on both sides", () => {
    for (const step of steps)
      for (const side of ["tool_s", "rasp_s", "tool_run_s", "rasp_run_s"])
        expect(step[side]).toBeGreaterThan(0);
  });

  test("every job of the survey has one verdict", () => {
    const { whole, part, keep, unclear, setup } = survey.kinds;
    expect(whole + part + keep + unclear + setup).toBe(survey.jobs);
    expect(known).toBe(whole + part);
  });
});
