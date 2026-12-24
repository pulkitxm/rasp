import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import {
  commands,
  describeCase,
  measured,
  paired,
  unmeasured,
  runners,
  slower,
  speed,
} from "../src/data/wide.ts";

const manifest = readFileSync(
  new URL("../../eval/repos.toml", import.meta.url),
  "utf8",
);

describe("wide benchmark data", () => {
  test("measures only pinned public repositories, each once", () => {
    for (const runner of runners) {
      expect(runner.repos.length).toBeGreaterThan(0);
      expect(new Set(runner.repos.map((repo) => repo.name)).size).toBe(
        runner.repos.length,
      );
      for (const repo of runner.repos) {
        expect(repo.url).toBe(`https://github.com/${repo.name}`);
        expect(manifest).toContain(`commit = "${repo.commit}"`);
      }
    }
  });

  test("puts at least ten timed runs behind every number", () => {
    for (const runner of runners) {
      expect(runner.runs).toBeGreaterThanOrEqual(10);
      expect(runner.timed_runs).toBe(runner.medians * runner.runs);
      for (const row of measured(runner))
        expect(row.runs).toBeGreaterThanOrEqual(10);
    }
  });

  test("lists every slower comparison, worst first", () => {
    for (const runner of runners) {
      const rows = slower(runner);
      const speeds = rows.map((row) => row.speedup);
      expect(speeds).toEqual(speeds.toSorted((a, b) => a - b));
      expect(rows.length).toBe(
        runner.comparisons.filter(
          (row) => row.repos > 0 && speed(row.speedup) < "1",
        ).length,
      );
    }
  });

  test("shows every measured comparison in exactly one scope table", () => {
    for (const runner of runners) {
      const shown = ["repo", "package", "file"].flatMap((scope) =>
        paired(runner, scope),
      );
      expect(shown.length).toBe(
        measured(runner).filter((row) => row.cache !== "warm").length,
      );
      for (const row of shown) {
        const { command, subject } = describeCase(row.case);
        expect(command).toStartWith("rasp ");
        expect(subject).not.toBeUndefined();
        expect(row.faster + row.same + row.slower).toBe(row.repos);
        expect(row.speedup_q1).toBeLessThanOrEqual(row.speedup);
        expect(row.speedup_q3).toBeGreaterThanOrEqual(row.speedup);
      }
    }
  });

  test("times every command that has no tool to compare with", () => {
    for (const runner of runners) {
      const names = commands(runner).map((row) => row.case);
      for (const name of [
        "check",
        "fmt",
        "lint",
        "spell",
        "doctor",
        "deadcode",
      ])
        expect(names).toContain(name);
    }
  });

  test("shows or names every comparison, however few repositories it has", () => {
    for (const runner of runners) {
      const cold = runner.comparisons.filter((row) => row.cache !== "warm");
      const shown = ["repo", "package", "file"].flatMap((scope) =>
        paired(runner, scope),
      );
      expect(shown.length + unmeasured(runner).length).toBe(cold.length);
      for (const row of unmeasured(runner))
        expect(Object.keys(row.left_out).length).toBeGreaterThan(0);
    }
  });

  test("tells every row of the whole repository table apart", () => {
    for (const runner of runners) {
      const names = commands(runner).map((row) => {
        const { command, subject } = describeCase(row.case);
        return `${command} ${subject}`;
      });
      expect(new Set(names).size).toBe(names.length);
    }
  });
});
