import { afterAll, expect, test } from "bun:test";
import { fileURLToPath } from "node:url";
import { Launcher } from "chrome-launcher";
import * as pagefind from "pagefind";
import { chromium } from "playwright-core";

const at = (path) => fileURLToPath(new URL(path, import.meta.url));
const { index } = await pagefind.createIndex({});
await index.addHTMLFile({
  url: "/alpha/",
  content:
    "<html lang=en><title>Alpha</title><body><h1>Alpha</h1><p>quick words</p></body></html>",
});
const files = new Map(
  (await index.getFiles()).files.map(({ path, content }) => [
    `/pagefind/${path}`,
    content,
  ]),
);
await pagefind.close();

const page = `<!doctype html><html lang="en"><title>fixture</title>
<dialog open><input><span role="status" data-search-status></span><div data-search-list></div></dialog>
<script type="module">import { startSearch } from "/search.js"; startSearch(document.querySelector("dialog"));</script></html>`;
const built = await Bun.build({
  entrypoints: [at("../src/scripts/search.ts")],
  define: { "import.meta.env.DEV": "false" },
});
const script = await built.outputs[0].text();
const types = {
  js: "text/javascript",
  html: "text/html",
};
let refused = () => false;
const server = Bun.serve({
  port: 0,
  fetch(request) {
    const { pathname } = new URL(request.url);
    const send = (body, kind) =>
      new Response(body, {
        headers: { "content-type": types[kind] ?? "application/octet-stream" },
      });
    if (pathname === "/") return send(page, "html");
    if (pathname === "/search.js") return send(script, "js");
    if (!files.has(pathname) || refused(pathname))
      return new Response("busy", { status: 503 });
    return send(files.get(pathname), pathname.split(".").at(-1));
  },
});
const browser = await chromium.launch({
  executablePath: Launcher.getInstallations()[0],
  timeout: 0,
});
afterAll(async () => {
  await browser.close();
  await server.stop(true);
}, 0);

const status = (tab, text) =>
  tab.waitForFunction(
    (wanted) => document.querySelector("[role=status]").textContent === wanted,
    text,
  );
const failure =
  "The search index could not be fetched. Press a key to try again.";
const open = async (refuse) => {
  refused = refuse;
  const tab = await browser.newPage();
  await tab.goto(server.url.href, { timeout: 0 });
  return tab;
};

test("finds pages and clears them with the text", async () => {
  const tab = await open(() => false);
  await tab.fill("input", "quick");
  await status(tab, "1 page");
  expect(await tab.getAttribute("a", "href")).toBe("/alpha/");
  await tab.fill("input", "");
  await status(tab, "");
  expect(await tab.locator("a").count()).toBe(0);
  await tab.close();
}, 60_000);

for (const [what, refuse, atFirst = ""] of [
  ["the program", (path) => path.endsWith("/pagefind.js"), failure],
  ["the list of indexes", (path) => path.endsWith("/pagefind-entry.json")],
  ["the index", (path) => path.endsWith(".pf_meta")],
  ["a page", (path) => path.includes("/fragment/")],
])
  test(`says when ${what} cannot be fetched, and tries again`, async () => {
    const tab = await open(refuse);
    await status(tab, atFirst);
    await tab.evaluate(() => {
      document.querySelector("[role=status]").textContent = "";
    });
    await tab.locator("input").pressSequentially("quic");
    await status(tab, failure);
    refused = () => false;
    await tab.locator("input").pressSequentially("k");
    await status(tab, "1 page");
    expect(await tab.getAttribute("a", "href")).toBe("/alpha/");
    await tab.close();
  }, 60_000);

test("enter tries the same text again", async () => {
  const tab = await open((path) => path.endsWith("/pagefind-entry.json"));
  await tab.fill("input", "quick");
  await status(tab, failure);
  refused = () => false;
  await tab.press("input", "Enter");
  await status(tab, "1 page");
  await tab.close();
}, 60_000);
