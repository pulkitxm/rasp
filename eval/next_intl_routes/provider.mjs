import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { resolveFrom } from "./hooks.mjs";
import { writeProject } from "./project.mjs";

const print = (text) => process.stdout.write(`${text}\n`);
const { values: options } = parseArgs({
  options: { packages: { type: "string", default: "." } },
});
const navigation = new URL("./next-stubs.mjs", import.meta.url).href;
const headers = new URL("./headers-stub.mjs", import.meta.url).href;
await resolveFrom(resolve(options.packages), {
  "next/navigation": navigation,
  "next/link": navigation,
  "next/headers": headers,
});
const { createElement } = await import("react");
const { renderToStaticMarkup } = await import("react-dom/server");
const { sent } = await import(headers);
const { calls } = await import(navigation);
const work = mkdtempSync(join(tmpdir(), "provider-"));
const routing = {
  locales: ["en", "de"],
  defaultLocale: "en",
  localePrefix: { mode: "never" },
  localeDetection: true,
  localeCookie: true,
  alternateLinks: true,
};
globalThis.document = { cookie: "" };

async function project(name, isRouted) {
  const folder = join(work, name);
  writeProject(folder, routing);
  const settings = join(folder, "settings.ts");
  writeFileSync(
    settings,
    readFileSync(settings, "utf8").replace(
      "isRouted: boolean = true",
      `isRouted: boolean = ${isRouted}`,
    ),
  );
  return {
    client: await import(pathToFileURL(join(folder, "client.tsx")).href),
    server: await import(pathToFileURL(join(folder, "server.tsx")).href),
  };
}

try {
  const routed = await project("routed", true);
  const free = await project("free", false);
  for (const [app, given, expected] of [
    [routed, { headers: { "x-i18n-locale": "de" } }, "de"],
    [routed, { headers: { "accept-language": "de" } }, "en"],
    [routed, { headers: { "x-i18n-locale": "xx" } }, "en"],
    [free, { headers: { "accept-language": "de-AT,en;q=0.5" } }, "de"],
    [
      free,
      { headers: { "accept-language": "de" }, cookies: { NEXT_LOCALE: "en" } },
      "en",
    ],
    [free, { cookies: { NEXT_LOCALE: "xx" } }, "en"],
    [free, {}, "en"],
  ]) {
    Object.assign(sent, { headers: {}, cookies: {} }, given);
    assert.equal(await app.server.getLocale(), expected, JSON.stringify(given));
  }

  const { I18nProvider, Link, useFormatter, useNow, useRouter, useTimeZone } =
    free.client;
  const now = new Date("2030-03-31T00:30:00Z");
  let router;
  const Clock = () => {
    router = useRouter();
    return `${useNow().toISOString()} ${useTimeZone()} ${useFormatter().dateTime(useNow(), { hour: "numeric", minute: "numeric", hour12: false })}`;
  };
  const page = (props) =>
    renderToStaticMarkup(
      createElement(
        I18nProvider,
        { locale: "de", messages: {}, ...props },
        createElement(Clock),
      ),
    );
  const shown = ["UTC", "Asia/Tokyo"].map((zone) => {
    process.env.TZ = zone;
    return page({ now, timeZone: "Europe/Vienna" });
  });
  assert.equal(shown[0], shown[1]);
  assert.equal(shown[0], "2030-03-31T00:30:00.000Z Europe/Vienna 01:30");
  const element = await free.server.I18nProvider({
    locale: "de",
    now,
    children: null,
  });
  assert.equal(element.props.now, now);
  assert.equal(element.props.timeZone, "UTC");

  calls.length = 0;
  router.push("/prices", { locale: "en" });
  assert.deepEqual(calls, [["push", "/prices", {}], ["refresh"]]);
  assert.equal(document.cookie, "NEXT_LOCALE=en; Path=/; SameSite=lax");
  calls.length = 0;
  renderToStaticMarkup(
    createElement(
      I18nProvider,
      { locale: "de", messages: {} },
      createElement(Link, { href: "/prices", locale: "en" }),
    ),
  );
  const [[, link]] = calls;
  assert.equal(link.href, "/prices");
  document.cookie = "";
  link.onClick({});
  calls.push(["navigation"]);
  await new Promise((done) => setTimeout(done, 5));
  assert.deepEqual(calls.slice(1), [["navigation"], ["refresh"]]);
  assert.equal(document.cookie, "NEXT_LOCALE=en; Path=/; SameSite=lax");
  print("the language, the time and the switch are right");
} finally {
  rmSync(work, { recursive: true, force: true });
}
