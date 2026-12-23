import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";

const [home, chromePath, scratch] = process.argv.slice(2);
const load = async (from, name) => {
  const require = createRequire(from);
  return [
    await import(pathToFileURL(require.resolve(name))),
    require.resolve(name),
  ];
};
const [lighthouse, entry] = await load(
  join(home, "package.json"),
  "lighthouse",
);
const [puppeteer] = await load(entry, "puppeteer-core");
const [{ Launcher }] = await load(entry, "chrome-launcher");

const CATEGORIES = ["performance", "accessibility", "best-practices", "seo"];
const UNSCORED =
  "full-page-screenshot final-screenshot screenshot-thumbnails bf-cache diagnostics interactive main-thread-tasks max-potential-fid metrics network-rtt network-server-latency script-treemap-data user-timings".split(
    " ",
  );
const UNUSED = [
  "i18n",
  "timing",
  "configSettings",
  "stackPacks",
  "categoryGroups",
  "entities",
];
const STARTUP_MS = 30000;
const CLEANUP_MS = 10000;

process.stdout.on("error", () => {});
const say = (message) =>
  new Promise((resolve) =>
    process.stdout.write(`${JSON.stringify(message)}\n`, resolve),
  );

let chrome;
const startChrome = async () => {
  const profile = mkdtempSync(join(scratch, "chrome-"));
  chrome = spawn(
    chromePath,
    [
      ...Launcher.defaultFlags(),
      "--headless=new",
      "--no-sandbox",
      "--disable-dev-shm-usage",
      "--disable-gpu",
      "--remote-debugging-port=0",
      `--user-data-dir=${profile}`,
      "about:blank",
    ],
    { stdio: ["ignore", "ignore", "pipe"] },
  );
  let said = "";
  chrome.stderr.on("data", (part) => {
    said = (said + part).slice(-4000);
  });
  const gone = new Promise((_, reject) => {
    chrome.once("error", (error) =>
      reject(new Error(`cannot start Chrome: ${error.message}`)),
    );
    chrome.once("exit", (code) =>
      reject(new Error(`Chrome ended with ${code}: ${said.trim()}`)),
    );
  });
  gone.catch(() => {});
  const address = async () => {
    for (const end = Date.now() + STARTUP_MS; Date.now() < end;) {
      try {
        const [port, path] = readFileSync(
          join(profile, "DevToolsActivePort"),
          "utf8",
        ).split("\n");
        if (path) return `ws://127.0.0.1:${port}${path.trim()}`;
      } catch {}
      await pause(20);
    }
    throw new Error(`Chrome did not start: ${said.trim()}`);
  };
  const browserWSEndpoint = await Promise.race([address(), gone]);
  return puppeteer.default.connect({
    browserWSEndpoint,
    defaultViewport: null,
  });
};

const internal = (file) => import(pathToFileURL(join(dirname(entry), file)));

const { pageFunctions } = await internal("lib/page-functions.js");

const keepAnswers = (owner, name) => {
  const original = owner[name].bind(owner);
  const known = new Map();
  owner[name] = (...given) => {
    const key = JSON.stringify(given);
    if (!known.has(key)) known.set(key, original(...given));
    return known.get(key);
  };
};

const saveWork = async () => {
  const { initializeConfig } = await internal("config/config.js");
  keepAnswers(Intl.NumberFormat, "supportedLocalesOf");
  const { resolvedConfig } = await initializeConfig("navigation");
  for (const { implementation } of resolvedConfig.audits) {
    Object.defineProperty(implementation, "meta", {
      value: implementation.meta,
    });
  }
  const { performance, ...others } = resolvedConfig.categories;
  const shown = new Set(performance.auditRefs.map(({ id }) => id));
  for (const { id, weight } of CATEGORIES.flatMap(
    (name) => others[name]?.auditRefs ?? [],
  )) {
    if (weight > 0) shown.add(id);
  }
  return [
    ...UNSCORED,
    ...Object.values(others)
      .flatMap(({ auditRefs }) => auditRefs.map(({ id }) => id))
      .filter((id) => !shown.has(id)),
  ];
};

const originOf = (url) => {
  try {
    return new URL(url).origin;
  } catch {
    return "";
  }
};

const { Fetcher } = await internal("gather/fetcher.js");
const fetchInChrome = Fetcher.prototype.fetchResource;

const fetchWithHeaders = (origins, headers) => {
  Fetcher.prototype.fetchResource = async function (url, options) {
    if (headers && origins.includes(originOf(url))) {
      try {
        const signal = AbortSignal.timeout(options?.timeout ?? 2000);
        const response = await fetch(url, {
          headers,
          redirect: "manual",
          signal,
        });
        if (response.status < 300 || response.status >= 400) {
          return {
            content: await response.text(),
            status: response.status,
            headers: Object.fromEntries(response.headers),
          };
        }
      } catch {}
    }
    return fetchInChrome.call(this, url, options);
  };
};

const sendHeadersOnlyTo = async (browser, origins, headers) => {
  const session = await browser.target().createCDPSession();
  const own = new Set(Object.keys(headers).map((name) => name.toLowerCase()));
  session.on("Fetch.requestPaused", ({ requestId, request }) => {
    const answer = { requestId };
    if (origins.includes(originOf(request.url))) {
      answer.headers = [
        ...Object.entries(request.headers).filter(
          ([name]) => !own.has(name.toLowerCase()),
        ),
        ...Object.entries(headers),
      ].map(([name, value]) => ({ name, value }));
    }
    session.send("Fetch.continueRequest", answer).catch(() => {});
  });
  await session.send("Fetch.enable", {
    patterns: origins.map((origin) => ({ urlPattern: `${origin}/*` })),
  });
  return session;
};

const audit = async (
  browser,
  skipAudits,
  { url, desktop, again, headers, origins },
) => {
  const context = await browser.createBrowserContext();
  fetchWithHeaders(origins, headers);
  const guard = headers && (await sendHeadersOnlyTo(browser, origins, headers));
  try {
    const page = await context.newPage();
    let last = "";
    page.on("framenavigated", (frame) => {
      const shown = frame.url();
      if (frame !== page.mainFrame() || shown.startsWith("chrome://")) return;
      if (last || /^https?:/.test(shown)) last = shown;
    });
    const { lhr } = await lighthouse.default(
      url,
      {
        logLevel: "silent",
        onlyCategories: again ? ["performance"] : CATEGORIES,
        skipAudits,
        disableFullPageScreenshot: true,
      },
      desktop ? lighthouse.desktopConfig : undefined,
      page,
    );
    pageFunctions.computeBenchmarkIndex = new Function(
      `return ${Number(lhr.environment.benchmarkIndex)}`,
    );
    if (last) lhr.finalDisplayedUrl = last;
    for (const name of UNUSED) delete lhr[name];
    return { report: lhr };
  } finally {
    await guard?.detach().catch(() => {});
    await context.close().catch(() => {});
  }
};

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const stop = async () => {
  chrome?.kill("SIGKILL");
  const end = Date.now() + CLEANUP_MS;
  for (let gone = 0; gone < 5 && Date.now() < end; gone++) {
    if (existsSync(scratch)) gone = 0;
    try {
      rmSync(scratch, { recursive: true, force: true });
    } catch {}
    await pause(100);
  }
  process.exit(0);
};

let browser;
let unneeded;
const lines = createInterface({ input: process.stdin });
let last = Promise.resolve();
lines.on("line", (line) => {
  last = last.then(async () => {
    try {
      unneeded ??= await saveWork();
      browser ??= await startChrome();
      await say(await audit(browser, unneeded, JSON.parse(line)));
    } catch (error) {
      await say({
        error: String(error?.friendlyMessage ?? error?.message ?? error),
      });
    }
  });
});
lines.on("close", stop);
