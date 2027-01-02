#!/usr/bin/env python3
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import next_intl

FIXTURE = next_intl.HERE.parent / "tests/fixtures/next-intl-app"
LAYOUT, REQUEST = "src/app/[locale]/layout.tsx", "src/i18n/request.ts"
CHECK = "  if (!hasLocale(routing.locales, locale)) notFound();\n"
IMPORTS = """import { hasLocale } from "next-intl";
import { getRequestConfig } from "next-intl/server";
import { notFound } from "next/navigation";
import { routing } from "./routing";
"""
MESSAGES = "messages: (await import(`../../messages/${locale}.json`)).default"
ROOT_PARAMS = f"""import * as rootParams from "next/root-params";
{IMPORTS}
export default getRequestConfig(async ({{ locale }}) => {{
  if (!locale) {{
    const asked = await rootParams.locale();
    if (hasLocale(routing.locales, asked)) {{
      locale = asked;
    }} else {{
      notFound();
    }}
  }}
  return {{ locale, {MESSAGES} }};
}});
"""
ASKED = f"""{IMPORTS}
export default getRequestConfig(async ({{ requestLocale }}) => {{
  const locale = await requestLocale;
  if (!hasLocale(routing.locales, locale)) notFound();
  return {{ locale, {MESSAGES} }};
}});
"""
CAUGHT = f"""{IMPORTS}
export default getRequestConfig(async ({{ requestLocale }}) => {{
  const locale = (await requestLocale) as "en";
  let messages;
  try {{
    messages = (await import(`../../messages/${{locale}}.json`)).default;
  }} catch {{
    notFound();
  }}
  return {{ locale, messages }};
}});
"""
VERSION_3 = f"""import {{ getRequestConfig }} from "next-intl/server";

export default getRequestConfig(async ({{ locale }}) => ({{
  {MESSAGES},
}}));
"""
CART = f"""import {{ hasLocale }} from "next-intl";
import {{ notFound }} from "next/navigation";
import {{ routing }} from "@/i18n/routing";

export default async function Cart({{ params }}: {{ params: Promise<{{ locale: string }}> }}) {{
  const {{ locale }} = await params;
{CHECK}  return <p>cart {{locale}}</p>;
}}
"""
TOP = """import type { ReactNode } from "react";

export default function Top({ children }: { children: ReactNode }) {
  return <html><body>{children}</body></html>;
}
"""
LOST = {
    "src/app/not-found.tsx": """import { getLocale } from "next-intl/server";

export default async function Lost() {
  const locale = await getLocale();
  return <html><body><p>nowhere {locale}</p></body></html>;
}
""",
    "src/app/[locale]/not-found.tsx": """import { getLocale, getTranslations } from "next-intl/server";

export default async function Lost() {
  const t = await getTranslations("Nav");
  return <p>lost {await getLocale()} {t("home")}</p>;
}
""",
    "src/app/[locale]/[...rest]/page.tsx": """import { notFound } from "next/navigation";

export default function Rest() {
  notFound();
}
""",
}
FORMS = {
    "root-params": {REQUEST: ROOT_PARAMS},
    "root-params-not-found": {REQUEST: ROOT_PARAMS, **LOST},
    "request-locale": {REQUEST: ASKED},
    "request-locale-nested": {REQUEST: ASKED, "src/app/layout.tsx": TOP},
    "request-locale-not-found": {REQUEST: ASKED, **LOST},
    "caught-import": {REQUEST: CAUGHT},
    "layout": {},
    "layout-not-found": LOST,
    "page": {"src/app/[locale]/cart/page.tsx": CART},
    "default-language": {},
    "version-3": {REQUEST: VERSION_3},
}
CHECKED_BY_LAYOUT = ("layout", "layout-not-found")
OLD_PACKAGES = {
    "dependencies": {"next": "14.2.35", "next-intl": "3.26.5", "react": "18.3.1", "react-dom": "18.3.1"},
    "devDependencies": {"@types/node": "20.19.9", "@types/react": "18.3.23", "typescript": "5.9.2"},
}
OLD_CONFIG = """import createNextIntlPlugin from "next-intl/plugin";

export default createNextIntlPlugin()({ typescript: { ignoreBuildErrors: true } });
"""
ADDRESSES = (
    "/", "/de", "/about", "/de/about", "/xx", "/xx/about", "/xx.html", "/sitemap.xml",
    "/x.x/about", "/x.x/cart", "/de/no-such", "/x.x/no-such",
)  # fmt: skip


def write(name, folder):
    shutil.copytree(FIXTURE, folder)
    layout = folder / LAYOUT
    text = layout.read_text("utf-8")
    if CHECK not in text:
        raise next_intl.Failed(f"{LAYOUT} of the example app has another check now")
    if name not in CHECKED_BY_LAYOUT:
        text = text.replace(CHECK, "")
        if name.startswith("root-params"):
            text = text.replace("  setRequestLocale(locale);\n", "").replace(", setRequestLocale", "")
        else:
            text = text.replace("setRequestLocale(locale)", 'setRequestLocale(locale as "en")')
    if name == "request-locale-nested":
        text = text.replace("<html lang={locale}>\n      <body>", "<div>").replace("</body>\n    </html>", "</div>")
    layout.write_text(text, "utf-8")
    for path, content in FORMS[name].items():
        (folder / path).parent.mkdir(parents=True, exist_ok=True)
        (folder / path).write_text(content, "utf-8")
    if name == "version-3":
        as_version_3(folder)


def as_version_3(folder):
    package = folder / "package.json"
    package.write_text(json.dumps({**json.loads(package.read_text("utf-8")), **OLD_PACKAGES}, indent=2) + "\n", "utf-8")
    (folder / "next.config.ts").unlink()
    (folder / "next.config.mjs").write_text(OLD_CONFIG, "utf-8")
    (folder / "src/proxy.ts").rename(folder / "src/middleware.ts")
    for path in [folder / LAYOUT, *folder.glob("src/app/**/page.tsx")]:
        text = path.read_text("utf-8").replace("hasLocale, ", "")
        path.write_text(re.sub(r"\bsetRequestLocale", "unstable_setRequestLocale", text), "utf-8")


def walked(origin, address):
    steps, path = [], address
    for _ in range(next_intl.MOST_REDIRECTS):
        seen = next_intl.request(origin, path, "en")
        steps.append([seen.status, seen.location or " ".join(seen.text)])
        path = next_intl.next_step(seen, path)
        if path is None:
            break
    return steps


def answers(folder, env, log):
    shutil.rmtree(folder / ".next", ignore_errors=True)
    next_intl.run("npx next build", folder, env, log)
    with next_intl.served({}, folder, env, log) as origin:
        return {address: walked(origin, address) for address in ADDRESSES}


def compare(name, rasp, work):
    place = work / name
    shutil.rmtree(place, ignore_errors=True)
    place.mkdir(parents=True)
    folder, log = place / "code", place / "log.txt"
    env = {**os.environ, "NEXT_TELEMETRY_DISABLED": "1", "TZ": "UTC"}
    try:
        write(name, folder)
        next_intl.run("npm install --no-audit --no-fund --legacy-peer-deps", folder, env, log)
        before = answers(folder, env, log)
        (place / "before.json").write_text(json.dumps(before, indent=2, ensure_ascii=False) + "\n", "utf-8")
        done = subprocess.run([rasp, "i18n", "migrate", "--write"], cwd=folder, capture_output=True, text=True, check=False)
        if done.returncode:
            return f"refused\n{done.stdout}{done.stderr}", {}
        shutil.rmtree(folder / "node_modules/next-intl")
        return None, {address: (steps, now) for (address, steps), now in zip(before.items(), answers(folder, env, log).values(), strict=True)}
    except next_intl.Failed as error:
        return str(error), {}


def is_kept(before, after):
    was_crash = before[-1][0] >= 500
    return before == after or (was_crash and after[-1][0] == 404)


def main():
    parser = argparse.ArgumentParser(description="Ask small next-intl apps for unknown languages before and after rasp i18n migrate")
    parser.add_argument("names", nargs="*", choices=[[], *FORMS], help="the apps to ask, all of them when empty")
    parser.add_argument("--rasp", default="rasp", help="the rasp to run")
    parser.add_argument("--work", type=Path, required=True, help="a folder for the apps")
    parser.add_argument("--jobs", type=int, default=2, help="how many apps to build at once")
    args = parser.parse_args()
    names = args.names or list(FORMS)
    bad = 0
    with ThreadPoolExecutor(args.jobs) as pool:
        for name, (stopped, found) in zip(names, pool.map(lambda name: compare(name, args.rasp, args.work.resolve()), names), strict=True):
            print(f"## {name}\n")
            if stopped:
                print(stopped)
                bad += 1
            for address, (before, after) in found.items():
                verdict = "same" if before == after else "404 in place of a crash" if is_kept(before, after) else "DIFFERENT"
                bad += not is_kept(before, after)
                print(f"- {address}: {verdict}, {before}" + ("" if before == after else f" became {after}"))
            print(flush=True)
    print(f"{bad} not as before" if bad else "every answer is as before")
    return int(bad > 0)


if __name__ == "__main__":
    sys.exit(main())
