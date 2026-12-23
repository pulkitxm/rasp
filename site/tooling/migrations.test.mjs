import { describe, expect, test } from "bun:test";
import {
  all,
  best,
  byTool,
  language,
  failed,
  longer,
  none,
  rasp,
  readIn,
  repos,
  same,
  shorter,
  shown,
  some,
  survey,
  weight,
  worst,
} from "../src/data/migrations.ts";

describe("imported configs", () => {
  test("covers at least fifteen repositories and shows three", () => {
    expect(repos.length).toBeGreaterThanOrEqual(15);
    expect(repos.length).toBeLessThanOrEqual(survey);
    expect(shown.length).toBe(3);
  });

  test("puts every repository in one group", () => {
    const groups = [...all, ...some, ...none, ...failed];
    expect(new Set(groups).size).toBe(repos.length);
    expect(groups.length).toBe(repos.length);
    expect(shorter + same + longer).toBe(repos.length);
  });

  test("shows one of each kind, not only the good ones", () => {
    const names = new Set(shown.map((row) => row.repo));
    expect(all.some((row) => names.has(row.repo))).toBe(true);
    expect(none.some((row) => names.has(row.repo))).toBe(true);
  });

  test("counts a tool as gone or left, never both", () => {
    for (const row of repos)
      expect(row.gone.filter((tool) => row.left.includes(tool))).toEqual([]);
    expect(byTool.reduce((sum, row) => sum + row.gone, 0)).toBe(
      repos.reduce((sum, row) => sum + row.gone.length, 0),
    );
  });

  test("names the shortest and the longest result", () => {
    const lines = repos.map((row) => row.lines);
    expect(best.lines).toBe(Math.min(...lines));
    expect(worst.lines).toBe(Math.max(...lines));
  });

  test("shows files on both sides, each in its own language", () => {
    for (const row of shown) {
      expect(row.before.length).toBeGreaterThan(0);
      expect(row.after.length).toBeGreaterThan(0);
    }
    expect(language({ name: "rasp.toml" })).toBe("toml");
    expect(language({ name: ".flake8" })).toBe("text");
    expect(language({ name: ".husky/pre-commit" })).toBe("text");
  });

  test("the faults on the page were read in the measured version", () => {
    expect(rasp).toBe(readIn);
  });

  test("the lock file loses no more lines than it has", () => {
    expect(weight.lock_most.gone).toBeLessThan(weight.lock_most.lines);
    expect(weight.lock_median).toBeLessThanOrEqual(weight.lock_most.gone);
  });
});
