import { spawn } from "node:child_process";
import { chromium } from "playwright-core";

const out = process.argv[2];
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
let port = 4100;

async function serve(name, look) {
  port += 1;
  const origin = `http://localhost:${port}`;
  const server = spawn("node", ["node_modules/next/dist/bin/next", "start", "-p", String(port)], { cwd: `${out}/${name}`, stdio: "ignore" });
  try {
    for (let at = 0; at < 60; at += 1) {
      if (await fetch(origin).catch(() => null)) break;
      await wait(500);
    }
    console.log(`== ${name}`);
    await look(origin);
  } finally {
    server.kill();
  }
}

async function show(origin, path, headers = {}) {
  const answer = await fetch(origin + path, { headers, redirect: "manual" });
  const text = await answer.text();
  console.log(path, JSON.stringify(headers), answer.status, answer.headers.get("location") ?? "", "cache", answer.headers.get("x-nextjs-cache"), answer.headers.get("cache-control"), "cookie", answer.headers.get("set-cookie"), "lang", text.match(/<html lang="([^"]*)"/)?.[1], "h1", text.match(/<h1>(.*?)<\/h1>/)?.[1]);
  return text;
}

const browser = await chromium.launch({ channel: "chrome" });
const watch = async (origin, path) => {
  const context = await browser.newContext({ locale: "en-US" });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("response", (answer) => answer.status() >= 400 && console.log("not found", answer.status(), answer.url()));
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
  await page.goto(origin + path, { waitUntil: "networkidle" });
  return { context, page, errors };
};
await serve("paths", async (origin) => {
  for (const path of ["/de/preise", "/de/prices", "/en/prices", "/de/brot/rye", "/en/bread/rye"]) await show(origin, path);
  const { context, page, errors } = await watch(origin, "/en/bread/rye");
  console.log("links", await page.locator("nav a").evaluateAll((all) => all.map((a) => a.getAttribute("href"))));
  await page.click("button:text-is('de')");
  await wait(2000);
  console.log("after the click", page.url(), await page.getAttribute("html", "lang"), "links", await page.locator("nav a").evaluateAll((all) => all.map((a) => a.getAttribute("href"))));
  await page.click("nav a >> nth=0");
  await wait(2000);
  console.log("after the link", page.url(), await page.locator("h1").innerText(), errors);
  await context.close();
});
await serve("plain", async (origin) => {
  const { context, page, errors } = await watch(origin, "/");
  console.log("before", await page.locator("h1").innerText());
  await page.click("a:text-is('de')");
  await wait(2500);
  console.log("after", page.url(), await page.locator("h1").innerText(), await page.getAttribute("html", "lang"), "basket", await page.locator("section p").innerText(), (await context.cookies()).map((c) => [c.name, c.value]), errors);
  await page.reload({ waitUntil: "networkidle" });
  console.log("after a reload", await page.locator("h1").innerText());
  await context.close();
});
await browser.close();
