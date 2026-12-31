import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { randomFrom } from "./cases.mjs";
import { resolveFrom } from "./hooks.mjs";
import { writeProject } from "./project.mjs";

const print = (text) => process.stdout.write(`${text}\n`);
const { values: options } = parseArgs({
  options: {
    packages: { type: "string", default: "." },
    count: { type: "string", default: "50000" },
    seed: { type: "string", default: "1" },
    show: { type: "string", default: "10" },
  },
});
await resolveFrom(resolve(options.packages));
const { NextRequest } = await import("next/server");
const { default: createMiddleware } = await import("next-intl/middleware");
const work = mkdtempSync(join(tmpdir(), "languages-"));
writeProject(work, {
  locales: ["en"],
  defaultLocale: "en",
  localePrefix: { mode: "always" },
  localeDetection: true,
  localeCookie: true,
  alternateLinks: true,
});
const { acceptedLocale } = await import(
  pathToFileURL(join(work, "detect.ts")).href
);

const { pick, isChosen, next } = randomFrom(Number(options.seed));
const some = (least, most, choose) =>
  Array.from(
    { length: least + Math.floor(next() * (most - least + 1)) },
    choose,
  );
const codes =
  "aa ab af ak am ar ars arz as az ay be bg bn bo br bs ca ceb ckb co cs cy da de ee el en eo es et eu fa ff fi fil fo fr fy ga gan gd gl gn gsw gu ha haw he hi hr ht hu hy ia id ig is it iw ja jv ka kk km kn ko ku ky la lb lg ln lo lt lv mai mg mi mk ml mn mr ms mt my nan nb ne nl nn no ny oc om or pa pl ps pt qu rm rn ro ru rw sa scn sd sh si sk sl sn so sq sr st su sv sw ta te tg th ti tk tn to tr tt ug uk ur uz vi vro wo wuu xh yi yo yue za zh zu".split(
    " ",
  );
const common =
  "en en-US en-GB en-AU en-CA en-IN en-ZA en-001 en-150 en-PR es es-ES es-419 es-MX es-AR es-US pt pt-BR pt-PT pt-AO fr fr-FR fr-CA fr-CH de de-AT de-CH de-DE zh zh-CN zh-TW zh-HK zh-MO zh-Hans zh-Hant zh-Hant-HK zh-Hans-SG sr sr-Latn sr-Cyrl sr-RS sr-Latn-ME ar ar-EG ar-MA ar-SA ar-DZ nb nn no da sv it nl nl-BE ja ko ru uk hi hi-Latn ta-Latn uz-Cyrl az-Cyrl pa-Arab en-u-hc-h23 de-DE-1996 en-US-x-shop iw in".split(
    " ",
  );
const regions =
  "US GB DE FR IN CN TW HK BR MX ES MA EG CA PH AU AT NG RS JP".split(" ");
const tag = () =>
  isChosen(0.6)
    ? pick(common)
    : isChosen(0.7)
      ? pick(codes)
      : `${pick(codes)}-${pick(regions)}`;
const header = () =>
  some(1, 5, tag)
    .map(
      (each) =>
        `${isChosen(0.1) ? each.toLowerCase() : each}${isChosen(0.6) ? `;q=${pick(["1", "0.9", "0.8", "0.5", "0.1", "0"])}` : ""}`,
    )
    .join(pick([",", ", "]));

const totals = { compared: 0, equal: 0, different: 0 };
for (let at = 0; at < Number(options.count); at += 1) {
  const locales = [...new Set(some(1, 6, tag))].filter(
    (each) => each !== "en-US-x-shop" || isChosen(0.3),
  );
  if (locales.length === 0) continue;
  const defaultLocale = pick(locales);
  const accepted = header();
  const middleware = createMiddleware({
    locales,
    defaultLocale,
    localePrefix: "always",
  });
  const theirs = middleware(
    new NextRequest("http://one.example/", {
      headers: { "accept-language": accepted },
    }),
  )
    .headers.get("location")
    .split("/")
    .pop();
  const ours =
    acceptedLocale(accepted, locales, defaultLocale) ?? defaultLocale;
  totals.compared += 1;
  if (theirs === ours) totals.equal += 1;
  else if ((totals.different += 1) <= Number(options.show))
    print(
      JSON.stringify({
        locales,
        defaultLocale,
        accepted,
        nextIntl: theirs,
        rasp: ours,
      }),
    );
}
rmSync(work, { recursive: true, force: true });
print(JSON.stringify({ seed: Number(options.seed), ...totals }));
process.exitCode = totals.different > 0 ? 1 : 0;
