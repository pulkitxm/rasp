import { describe, expect, test } from "bun:test";
import { readIn, steps } from "../src/data/ci-steps.ts";
import {
  again,
  byRule,
  clean,
  example,
  neverFixed,
  otherAgain,
  passing,
  passingBefore,
  rasp,
  repos,
  scored,
  strings,
} from "../src/data/upkeep.ts";

describe("repositories without a config", () => {
  test("covers every repository of the CI jobs", () => {
    const planned = new Map(steps.map((step) => [step.repo, step.commit]));
    expect(repos.length).toBe(planned.size);
    for (const row of repos) expect(row.commit).toBe(planned.get(row.repo));
  });

  test("a fix never adds a finding", () => {
    for (const row of repos)
      for (const [rule, count] of Object.entries(row.left))
        expect(count).toBeLessThanOrEqual(row.rules[rule] ?? 0);
    expect(passing.length).toBeGreaterThanOrEqual(passingBefore.length);
    for (const row of clean) expect(passing).toContain(row);
  });

  test("the sentences about the fixes still hold", () => {
    expect(rasp).toBe(readIn);
    expect(again.length).toBeGreaterThan(otherAgain.length);
    expect(strings.length).toBeGreaterThan(1);
    expect(scored.length).toBeLessThan(repos.length);
    const secrets = byRule.find((row) => row.rule === "secrets");
    expect(neverFixed).toContain(secrets);
  });

  test("the example ends as the text says", () => {
    expect(example.steps.map((step) => step.exit)).toEqual([
      1, 0, 0, 0, 1, 1, 2,
    ]);
  });
});
