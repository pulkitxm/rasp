import { spawn, spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readlinkSync,
  rmSync,
} from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";

const [home, chromePath, scratch, holder] = process.argv.slice(1);
let chrome;
let stopping = false;
let isGivenUp = false;
const CLEANUP_MS = 10000;
const LISTING_MS = 2000;
const GONE_FOR = 5;

const endChrome = () => {
  if (chrome?.exitCode !== null || chrome.signalCode !== null) return;
  chrome.kill("SIGKILL");
};
const clear = () => {
  try {
    rmSync(scratch, { recursive: true, force: true });
  } catch {}
};
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const endNow = (target) => {
  try {
    process.kill(target, "SIGKILL");
  } catch {}
};

const isInOwnGroup = (other) => {
  if (process.platform !== "linux") return true;
  try {
    const stat = readFileSync(`/proc/${other}/stat`, "latin1");
    const group = Number(stat.slice(stat.lastIndexOf(")") + 2).split(" ")[2]);
    return (
      readlinkSync("/proc/self") === `${process.pid}` && group === process.pid
    );
  } catch {
    return false;
  }
};

const othersNameTheFolder = () => {
  if (process.platform === "win32") return false;
  const { pid, stdout } = spawnSync("ps", ["-axww", "-o", "pid=,pgid=,args="], {
    encoding: "utf8",
    maxBuffer: Number.POSITIVE_INFINITY,
    timeout: LISTING_MS,
    killSignal: "SIGKILL",
  });
  const others = (stdout ?? "")
    .split("\n")
    .filter((line) => line.includes(scratch))
    .map((line) => line.trim().split(/\s+/, 2).map(Number))
    .filter(([other]) => other !== process.pid && other !== pid);
  for (const [other, group] of others) {
    if (group === process.pid && isInOwnGroup(other)) endNow(other);
  }
  return others.length > 0;
};

const stop = async () => {
  if (stopping) return;
  stopping = true;
  endChrome();
  const end = Date.now() + CLEANUP_MS;
  for (let gone = 0; gone < GONE_FOR && Date.now() < end; gone++) {
    if (existsSync(scratch)) gone = 0;
    clear();
    if (othersNameTheFolder()) gone = 0;
    await pause(50);
  }
  if (process.platform !== "win32") endNow(-process.pid);
  process.exit(0);
};

for (const signal of ["SIGINT", "SIGBREAK"]) process.on(signal, () => {});
process.on("SIGTERM", stop);
process.on("unhandledRejection", (error) => {
  if (!isGivenUp) throw error;
});
process.on("exit", () => {
  endChrome();
  clear();
});
mkdirSync(scratch, { mode: 0o700 });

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

const PICTURES = [
  "full-page-screenshot",
  "final-screenshot",
  "screenshot-thumbnails",
];
const SETTINGS = {
  logLevel: "silent",
  onlyCategories: ["performance", "accessibility", "best-practices", "seo"],
  skipAudits: PICTURES,
  disableFullPageScreenshot: true,
};
const UNUSED = [
  "i18n",
  "timing",
  "configSettings",
  "stackPacks",
  "categoryGroups",
  "entities",
];
const STARTUP_MS = 30000;
const WARM_UP_MS = 10000;
const PROBE_MS = 10000;
const ANSWER_MS = 3000;
const SILENT_MS = 60000;
const CLOSE_MS = 3000;
const MOST_LOADS = 20;
const LONGEST_TIMER_MS = 2 ** 31 - 1;
const UNREACHED = [
  "NO_FCP",
  "FAILED_DOCUMENT_REQUEST",
  "CHROME_INTERSTITIAL_ERROR",
  "INSECURE_DOCUMENT_REQUEST",
  "DNS_FAILURE",
  "NO_DOCUMENT_REQUEST",
];
const AT_ONCE = {
  pauseAfterFcpMs: 0,
  pauseAfterLoadMs: 0,
  networkQuietThresholdMs: 0,
  cpuQuietThresholdMs: 0,
};
const WARM_UP_PAGE = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>Warm-up</title>
<style>
h1 { font-family: serif }
p { font-family: sans-serif; padding: 4px; border-radius: 4px; box-shadow: 0 0 4px #888 }
pre { font-family: monospace }
</style>
</head>
<body>
<h1>Warm-up <em>of</em> <strong>the browser</strong></h1>
<pre>0123456789</pre>
<script>
for (let row = 0; row < 500; row++) {
  const line = document.createElement("p");
  line.textContent = "Line " + row + " " + Math.sqrt(row).toFixed(3);
  document.body.append(line);
}
document.body.dataset.height = document.body.offsetHeight;
</script>
</body>
</html>
`;

process.stdout.on("error", () => {});
const say = (message) =>
  new Promise((resolve) =>
    process.stdout.write(`${JSON.stringify(message)}\n`, resolve),
  );

const startChrome = async () => {
  if (stopping) throw new Error("the audit was stopped");
  const profile = mkdtempSync(join(scratch, "chrome-"));
  chrome = spawn(
    holder ?? chromePath,
    [
      ...(holder ? [chromePath] : []),
      ...Launcher.defaultFlags(),
      "--headless=new",
      "--no-sandbox",
      "--disable-dev-shm-usage",
      "--disable-gpu",
      "--remote-debugging-port=0",
      `--user-data-dir=${profile}`,
      "about:blank",
    ],
    {
      env: {
        ...process.env,
        ...(holder && { RASP_OWN_SESSION: "1" }),
        BREAKPAD_DUMP_LOCATION: scratch,
      },
      stdio: ["ignore", "ignore", "pipe"],
    },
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

const warmUp = async (browser) => {
  const server = createServer((_, answer) => {
    answer.setHeader("content-type", "text/html");
    answer.setHeader("connection", "close");
    answer.end(WARM_UP_PAGE);
  });
  let context;
  const visit = async () => {
    await new Promise((resolve, reject) => {
      server.once("error", reject);
      server.listen(0, "127.0.0.1", resolve);
    });
    context = await browser.createBrowserContext();
    const page = await context.newPage();
    const url = `http://127.0.0.1:${server.address().port}/`;
    await lighthouse.default(url, { ...SETTINGS, ...AT_ONCE }, undefined, page);
  };
  await Promise.race([visit().catch(() => {}), pause(WARM_UP_MS)]);
  await Promise.race([context?.close().catch(() => {}), pause(WARM_UP_MS)]);
  server.close();
  server.closeAllConnections();
};

const originOf = (url) => {
  try {
    return new URL(url).origin;
  } catch {
    return "";
  }
};

const { Fetcher } = await import(
  pathToFileURL(join(dirname(entry), "gather/fetcher.js"))
);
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

const why = async (context, url) => {
  const probe = await context.newPage();
  const session = await probe.createCDPSession();
  const found = {};
  session.on("Network.responseReceived", ({ response }) => {
    found.type ??= response.mimeType;
    found.status ??= response.status;
  });
  await session.send("Network.enable");
  const silent = pause(PROBE_MS).then(() => ({ silent: PROBE_MS / 1000 }));
  const answer = session
    .send("Page.navigate", { url })
    .then(({ errorText, isDownload }) => ({
      error: errorText,
      download: isDownload,
    }));
  return Object.assign(found, await Promise.race([answer, silent]));
};

const stuck = async (session, limit, loaded) => {
  const answers = session
    .send("Runtime.evaluate", { expression: "document.readyState" })
    .then(({ result }) => result?.value);
  const state = await Promise.race([answers, pause(ANSWER_MS)]);
  const after = `it timed out after ${limit}s`;
  if (!loaded) {
    return { unfinished: `${after}, because the server did not answer` };
  }
  if (!state) {
    return {
      unfinished: `${after}, because a script of the page never stops`,
      final: true,
    };
  }
  const reason =
    state === "complete"
      ? "was loaded but did not come to rest"
      : "was still loading";
  return { unfinished: `${after}, and the page ${reason}` };
};

const audit = async (browser, { url, desktop, headers, origins, within }) => {
  const context = await browser.createBrowserContext();
  fetchWithHeaders(origins, headers);
  const guard = headers && (await sendHeadersOnlyTo(browser, origins, headers));
  let limit;
  let patience;
  try {
    const page = await context.newPage();
    let last = "";
    page.on("framenavigated", (frame) => {
      const shown = frame.url();
      if (frame !== page.mainFrame() || shown.startsWith("chrome://")) return;
      if (last || /^https?:/.test(shown)) last = shown;
    });
    let loaded;
    let measured = false;
    let loads = 0;
    const started = Date.now();
    const documents = await page.createCDPSession();
    const restless = new Promise((resolve) => {
      documents.on("Page.frameNavigated", ({ frame }) => {
        if (frame.parentId || !/^https?:/.test(frame.url)) return;
        if (++loads <= MOST_LOADS) return;
        const seconds = Math.ceil((Date.now() - started) / 1000);
        resolve({
          unfinished: `the page does not stay, it loaded ${MOST_LOADS} times in ${seconds} seconds and then ${frame.url}`,
          final: true,
        });
      });
    });
    documents.on("Page.frameNavigated", ({ frame }) => {
      if (frame.parentId) return;
      measured ||= loaded !== undefined && frame.url.startsWith("chrome://");
      if (!measured && /^https?:/.test(frame.url)) loaded = frame.url;
    });
    await documents.send("Page.enable");
    const measuring = lighthouse.default(
      url,
      SETTINGS,
      desktop ? lighthouse.desktopConfig : undefined,
      page,
    );
    measuring.catch(() => {});
    const late = new Promise((resolve, reject) => {
      limit = setTimeout(
        () => stuck(documents, within, loaded).then(resolve, reject),
        Math.min(within * 1000, LONGEST_TIMER_MS),
      );
    });
    const silent = new Promise((resolve) => {
      patience = setTimeout(() => {
        if (loaded) return;
        resolve({
          unfinished: `the server did not answer within ${SILENT_MS / 1000} seconds`,
        });
      }, SILENT_MS);
    });
    const { lhr, ...left } = await Promise.race([
      measuring,
      restless,
      late,
      silent,
    ]);
    if (!lhr) {
      isGivenUp = true;
      return left;
    }
    if (UNREACHED.includes(lhr.runtimeError?.code)) {
      lhr.unreached = await why(context, url).catch(() => undefined);
    }
    if (last) lhr.finalDisplayedUrl = last;
    if (loaded) lhr.loadedUrl = loaded;
    for (const name of UNUSED) delete lhr[name];
    return { report: lhr };
  } finally {
    clearTimeout(limit);
    clearTimeout(patience);
    await Promise.race([context.close().catch(() => {}), pause(CLOSE_MS)]);
    await guard?.detach().catch(() => {});
  }
};

let browser;
const lines = createInterface({ input: process.stdin });
let last = Promise.resolve();
lines.on("line", (line) => {
  last = last.then(async () => {
    try {
      const request = JSON.parse(line);
      browser ??= await startChrome();
      if (request.warmUp) await warmUp(browser);
      await say(
        request.warmUp ? { report: {} } : await audit(browser, request),
      );
    } catch (error) {
      await say({
        error: String(error?.friendlyMessage ?? error?.message ?? error),
      });
    }
  });
});
lines.on("close", stop);
