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
await serve("newest", async (origin) => {
  await show(origin, "/", { "accept-language": "de-AT,de;q=0.9" });
  await show(origin, "/", { "accept-language": "fr" });
  for (const path of ["/en", "/de", "/en/prices", "/de/prices", "/de/story", "/de/basket"]) await show(origin, path);
  const german = await show(origin, "/de/switch");
  console.log("links", [...german.matchAll(/<a[^>]*href="([^"]*)"/g)].map((match) => match[1]));
  for (const path of ["/de", "/de/basket"]) {
    const text = await show(origin, path);
    console.log("sent to the browser", path, "add", text.includes("Brot hinzuf"), "title in data", /"title\\?":/.test(text));
  }
  const context = await browser.newContext({ locale: "en-US" });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
  await page.goto(`${origin}/en/switch`, { waitUntil: "networkidle" });
  await page.click("nav a:has-text('de')");
  await page.waitForURL("**/de/switch");
  await wait(500);
  console.log("after the click", page.url(), (await context.cookies()).map((cookie) => [cookie.name, cookie.value, cookie.expires]));
  await page.goto(`${origin}/`, { waitUntil: "networkidle" });
  console.log("next visit", page.url());
  await page.click("button");
  console.log("basket", await page.locator("section p").innerText(), errors);
  await context.close();
});
for (const name of ["fifteen", "fifteen-told"]) await serve(name, async (origin) => {
  await show(origin, "/", { "accept-language": "de" });
  for (const path of ["/de/story", "/de/story", "/en/story"]) await show(origin, path);
});
await serve("plain", async (origin) => {
  await show(origin, "/", { "accept-language": "de" });
  await show(origin, "/", { "accept-language": "de", cookie: "NEXT_LOCALE=en" });
  const context = await browser.newContext({ locale: "en-US" });
  const page = await context.newPage();
  await page.goto(origin, { waitUntil: "networkidle" });
  console.log("before", await page.locator("h1").innerText());
  await page.click("button:text-is('de')");
  await wait(2000);
  console.log("after", await page.locator("h1").innerText(), await page.getAttribute("html", "lang"), "basket", await page.locator("section p").innerText());
  await context.close();
});
await browser.close();
