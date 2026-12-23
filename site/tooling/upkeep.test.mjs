import { describe, expect, test } from "bun:test";
import { readIn, steps } from "../src/data/ci-steps.ts";
import {
  again,
  byRule,
  clean,
  example,
  found,
  left,
  median,
  neverFixed,
  passing,
  passingBefore,
  rasp,
  repos,
  strings,
  total,
} from "../src/data/upkeep.ts";

describe("repositories without a config", () => {
  test("covers every repository of the CI jobs at the same commit", () => {
    const planned = new Map(steps.map((step) => [step.repo, step.commit]));
    expect(repos.length).toBe(planned.size);
    for (const row of repos) expect(row.commit).toBe(planned.get(row.repo));
  });

  test("counts every finding once", () => {
    expect(found).toBe(repos.reduce((sum, row) => sum + total(row.rules), 0));
    expect(left).toBeLessThan(found);
    expect(clean.every((row) => passing.includes(row))).toBe(true);
    expect(passing.length).toBeGreaterThanOrEqual(passingBefore.length);
    for (const row of byRule) expect(row.left).toBeLessThanOrEqual(row.repos);
    for (const row of neverFixed) expect(row.left).toBe(row.repos);
  });

  test("takes the middle of an even and an odd number of values", () => {
    expect(median([3, 1, 2])).toBe(2);
    expect(median([4, 1, 2, 3])).toBe(2.5);
  });

  test("the text about the second fix and the strings still holds", () => {
    expect(rasp).toBe(readIn);
    expect(again.length).toBeGreaterThan(0);
    expect(strings.length).toBeGreaterThan(1);
    const most = strings[0].strings;
    for (const row of strings.slice(1))
      expect(row.strings).toBeLessThanOrEqual(most);
  });

  test("the example ends as the text says", () => {
    expect(example.steps.map((step) => step.exit)).toEqual([
      1, 0, 0, 0, 1, 1, 2,
    ]);
  });
});
