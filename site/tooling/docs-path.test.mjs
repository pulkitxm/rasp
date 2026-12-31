import { describe, expect, test } from "bun:test";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import reference from "../src/generated/reference.json";

const at = (path) => new URL(path, import.meta.url);
const read = (path) => readFileSync(at(path), "utf8");
const nav = read("../src/lib/nav.ts");
const functions = read("../src/data/functions.ts");
const examples = read("../src/pages/docs/examples.astro");

describe("the path through the docs", () => {
  test("the menu has every page of the docs", () => {
    const pages = readdirSync(at("../src/pages/docs/"))
      .filter((file) => file.endsWith(".astro"))
      .map((file) => file.replace(".astro", ""))
      .map((name) => (name === "index" ? "/docs/" : `/docs/${name}/`));
    expect(pages).toContain("/docs/start/");
    expect(pages.filter((href) => !nav.includes(`"${href}"`))).toEqual([]);
  });

  test("the table of functions names every command", () => {
    const missing = reference.commands
      .map((command) => command.name)
      .filter((name) => !functions.includes(`"rasp ${name}`));
    expect(missing).toEqual([]);
  });

  test("every proof in the table is a test that exists", () => {
    const named = [...functions.matchAll(/tests: \[([^\]]*)\]/g)].flatMap(
      ([, list]) => [...list.matchAll(/"([^"]+)"/g)].map(([, name]) => name),
    );
    expect(named.length).toBeGreaterThan(50);
    expect(
      named.filter((name) => !existsSync(at(`../../tests/${name}.rs`))),
    ).toEqual([]);
  });

  test("every complete example is on the page", () => {
    const fixtures = readdirSync(at("../../tests/fixtures/docs/")).filter(
      (name) => name.startsWith("use-"),
    );
    expect(fixtures).toHaveLength(8);
    for (const name of fixtures) {
      expect(examples).toContain(`docs/${name}/output.txt?raw`);
      expect(examples).toContain(`docs/${name}/files/`);
    }
  });
});
