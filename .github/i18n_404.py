import json, re, shutil, subprocess, sys, time, urllib.error, urllib.request
from pathlib import Path

rasp, work = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
fixture = Path("tests/fixtures/next-intl-app").resolve()
work.mkdir(parents=True, exist_ok=True)
HEAD = 'import { hasLocale } from "next-intl";\nimport { getRequestConfig } from "next-intl/server";\nimport { notFound } from "next/navigation";\nimport { routing } from "./routing";\n'
LOAD = "messages: (await import(`../../messages/${locale}.json`)).default"
ROOT = 'import * as rootParams from "next/root-params";\n' + HEAD + "\nexport default getRequestConfig(async ({ locale }) => {\n  if (!locale) {\n    const asked = await rootParams.locale();\n    if (hasLocale(routing.locales, asked)) {\n      locale = asked;\n    } else {\n      notFound();\n    }\n  }\n  return { locale, " + LOAD + " };\n});\n"
ASKED = HEAD + "\nexport default getRequestConfig(async ({ requestLocale }) => {\n  const locale = await requestLocale;\n  if (!hasLocale(routing.locales, locale)) notFound();\n  return { locale, " + LOAD + " };\n});\n"
CATCH = HEAD + '\nexport default getRequestConfig(async ({ requestLocale }) => {\n  const locale = (await requestLocale) as "en";\n  let messages;\n  try {\n    messages = (await import(`../../messages/${locale}.json`)).default;\n  } catch {\n    notFound();\n  }\n  return { locale, messages };\n});\n'
OLD = 'import { getRequestConfig } from "next-intl/server";\n\nexport default getRequestConfig(async ({ locale }) => ({\n  ' + LOAD + ",\n}));\n"
CHECK = "  if (!hasLocale(routing.locales, locale)) notFound();\n"
LAYOUT, REQUEST = "src/app/[locale]/layout.tsx", "src/i18n/request.ts"
CART = "src/app/[locale]/cart/page.tsx"
TOP = {"src/app/layout.tsx": 'import type { ReactNode } from "react";\n\nexport default function Top({ children }: { children: ReactNode }) {\n  return <html><body>{children}</body></html>;\n}\n'}
LOST = {
    "src/app/not-found.tsx": 'import { getLocale } from "next-intl/server";\n\nexport default async function Lost() {\n  const locale = await getLocale();\n  return <html><body><p>nowhere {locale}</p></body></html>;\n}\n',
    "src/app/[locale]/not-found.tsx": 'import { getLocale, getTranslations } from "next-intl/server";\n\nexport default async function Lost() {\n  const t = await getTranslations("Nav");\n  return <p>lost {await getLocale()} {t("home")}</p>;\n}\n',
    "src/app/[locale]/[...rest]/page.tsx": 'import { notFound } from "next/navigation";\n\nexport default function Rest() {\n  notFound();\n}\n',
}
FORMS = {
    "root-params": {REQUEST: ROOT},
    "root-params-not-found": {REQUEST: ROOT, **LOST},
    "request-locale": {REQUEST: ASKED},
    "request-locale-nested": {REQUEST: ASKED, **TOP},
    "request-locale-not-found": {REQUEST: ASKED, **LOST},
    "caught-import": {REQUEST: CATCH},
    "layout": {},
    "page": {CART: None},
    "default-language": {"no": "check"},
    "version-3": {REQUEST: OLD},
}
ADDRESSES = ["/", "/de", "/about", "/de/about", "/xx", "/xx/about", "/xx.html", "/sitemap.xml", "/x.x/about", "/x.x/cart", "/de/no-such", "/x.x/no-such"]


class Stay(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_):
        return None


def run(args, folder):
    done = subprocess.run(args, cwd=folder, capture_output=True, text=True)
    if done.returncode:
        print(done.stdout[-1800:], done.stderr[-1800:], flush=True)
    return done


def asked(port):
    opener, answers = urllib.request.build_opener(Stay), {}
    for address in ADDRESSES:
        steps, at = [], address
        for _ in range(5):
            request = urllib.request.Request(f"http://localhost:{port}{at}", headers={"accept-language": "en", "accept": "text/html"})
            try:
                answer = opener.open(request, timeout=30)
            except urllib.error.HTTPError as error:
                answer = error
            body = answer.read().decode("utf-8", "replace")
            body = re.sub(r"(?s)<(script|style|title)\b.*?</\1>", " ", body)
            text = " ".join(re.sub(r"<[^>]+>", " ", body).split())
            to = answer.headers.get("location")
            steps.append([answer.status, to or text[:160]])
            if not to:
                break
            at = to.removeprefix(f"http://localhost:{port}")
        answers[address] = steps
    return answers


def pages(folder, port):
    if run(["npx", "next", "build"], folder).returncode:
        return None
    log = open(folder / "server.log", "w")
    server = subprocess.Popen(["npx", "next", "start", "-p", str(port)], cwd=folder, stdout=log, stderr=log, start_new_session=True)
    try:
        for _ in range(60):
            try:
                urllib.request.urlopen(f"http://localhost:{port}/de", timeout=5)
                break
            except urllib.error.HTTPError:
                break
            except OSError:
                time.sleep(0.5)
        return asked(port)
    finally:
        import os, signal
        os.killpg(server.pid, signal.SIGTERM)
        server.wait()


bad, port = [], 4100
for name, files in FORMS.items():
    folder = work / name
    shutil.copytree(fixture, folder)
    if name != "layout":
        text = (folder / LAYOUT).read_text()
        assert CHECK in text
        text = text.replace(CHECK, "")
        if name.startswith("root-params"):
            text = text.replace("  setRequestLocale(locale);\n", "").replace(", setRequestLocale", "")
        else:
            text = text.replace("setRequestLocale(locale)", 'setRequestLocale(locale as "en")')
        if name == "request-locale-nested":
            text = text.replace("<html lang={locale}>\n      <body>", "<div>").replace("</body>\n    </html>", "</div>")
        (folder / LAYOUT).write_text(text)
    for path, text in files.items():
        if text is None:
            (folder / path).write_text('import { hasLocale } from "next-intl";\nimport { notFound } from "next/navigation";\nimport { routing } from "@/i18n/routing";\n\nexport default async function Cart({ params }: { params: Promise<{ locale: string }> }) {\n  const { locale } = await params;\n' + CHECK + "  return <p>cart {locale}</p>;\n}\n")
        elif path != "no":
            (folder / path).parent.mkdir(parents=True, exist_ok=True)
            (folder / path).write_text(text)
    if name == "version-3":
        package = json.loads((folder / "package.json").read_text())
        package["dependencies"] = {"next": "14.2.35", "next-intl": "3.26.5", "react": "18.3.1", "react-dom": "18.3.1"}
        package["devDependencies"] = {"@types/node": "20.19.9", "@types/react": "18.3.23", "typescript": "5.9.2"}
        (folder / "package.json").write_text(json.dumps(package, indent=2) + "\n")
        (folder / "next.config.ts").unlink()
        (folder / "next.config.mjs").write_text('import createNextIntlPlugin from "next-intl/plugin";\n\nexport default createNextIntlPlugin()({ typescript: { ignoreBuildErrors: true } });\n')
        (folder / "src/proxy.ts").rename(folder / "src/middleware.ts")
        text = (folder / LAYOUT).read_text().replace("hasLocale, ", "").replace("setRequestLocale", "unstable_setRequestLocale")
        (folder / LAYOUT).write_text(text)
        for page in folder.glob("src/app/**/page.tsx"):
            page.write_text(re.sub(r"\bsetRequestLocale", "unstable_setRequestLocale", page.read_text()))
    print(f"\n## {name}", flush=True)
    installed = work / "installed"
    if name == "version-3" or not installed.exists():
        if run(["npm", "install", "--no-audit", "--no-fund", "--legacy-peer-deps"], folder).returncode:
            bad.append(f"{name}: install")
            continue
        if name != "version-3":
            shutil.copytree(folder / "node_modules", installed, symlinks=True)
    else:
        shutil.copytree(installed, folder / "node_modules", symlinks=True)
    before = pages(folder, port)
    if before is None:
        bad.append(f"{name}: does not build before")
        continue
    shutil.rmtree(folder / ".next")
    moved = run([str(rasp), "i18n", "migrate", "--write"], folder)
    print(moved.stdout, moved.stderr, (folder / "rasp.toml").read_text() if (folder / "rasp.toml").exists() else "", flush=True)
    if moved.returncode:
        bad.append(f"{name}: refused")
        continue
    shutil.rmtree(folder / "node_modules/next-intl", ignore_errors=True)
    after = pages(folder, port + 1)
    if after is None:
        bad.append(f"{name}: does not build after")
        continue
    port += 2
    for address in ADDRESSES:
        same = before[address] == after[address]
        print("same     " if same else "DIFFERENT", address, before[address], "" if same else after[address], flush=True)
        crashed = before[address][-1][0] == 500 and after[address][-1][0] == 404
        if not same and not crashed:
            bad.append(f"{name}: {address}")
    errors = [line for line in (folder / "server.log").read_text().splitlines() if "rror" in line]
    print("server errors after:", errors[:6], flush=True)
print("\n## Result\n" + ("\n".join(bad) or "all the same"))
sys.exit(bool(bad))
