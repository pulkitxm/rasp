#!/usr/bin/env bash
set -euo pipefail
repo=$(pwd)
rasp=$1
out=$2
start=$repo/tests/fixtures/docs/i18n-start/files/bakery
bun eval/docs_try/snip.mjs "$repo/site/src/data/translations" "$out/pages"

app() {
  mkdir -p "$out/$1"
  cp "$start/package.json" "$start/tsconfig.json" "$out/$1/"
  cp -R "$start/messages" "$out/$1/"
}

app newest
cp -R "$out/pages/nextjs/src" "$out/newest/"
mkdir -p "$out/newest/src/components"
cp "$out/pages/routing/src/components/"*.tsx "$out/newest/src/components/"
mkdir -p "$out/newest/src/app/[locale]/switch"
cat > "$out/newest/src/app/[locale]/switch/page.tsx" <<'P'
import { Footer } from "@/components/footer";
import { Languages } from "@/components/languages";

export default function Switch() {
  return (
    <main>
      <Languages />
      <Footer />
    </main>
  );
}
P

for name in fifteen fifteen-told; do
  app $name
  cp -R "$out/pages/nextjs/src" "$out/$name/"
  sed -i 's/"next": "[^"]*"/"next": "15.5.31"/' "$out/$name/package.json"
done
python3 - "$out/fifteen/src/app/[locale]/story/page.tsx" "$out/fifteen-told/src/app/[locale]/layout.tsx" <<'P'
import sys
story, layout = sys.argv[1:]
text = open(story).read()
new = text.replace("  setRequestLocale(use(params).locale);\n", "")
assert new != text
open(story, "w").write(new)
text = open(layout).read()
new = text.replace("{ getLocale, I18nProvider }", "{ getLocale, I18nProvider, setRequestLocale }")
new = new.replace("Layout({ children }: { children: ReactNode }) {\n", "Layout({ children, params }: { children: ReactNode; params: Promise<{ locale: string }> }) {\n  setRequestLocale((await params).locale);\n")
assert new.count("setRequestLocale") == 2, new
open(layout, "w").write(new)
P

app plain
cp -R "$out/pages/plain/src" "$out/plain/"
cp "$start/src/components/basket.tsx" "$out/plain/src/components/"
cp "$start/src/app/[locale]/page.tsx" "$out/plain/src/app/page.tsx"
sed -e '/generateStaticParams/,/^}/d' -e '/i18n\/routing/d' \
  -e 's|<I18nProvider>{children}</I18nProvider>|<I18nProvider><Languages />{children}</I18nProvider>|' \
  -e '1i import { Languages } from "@/components/languages";' \
  "$start/src/app/[locale]/layout.tsx" > "$out/plain/src/app/layout.tsx"

for name in newest fifteen fifteen-told plain; do
  cd "$out/$name"
  git init -q
  "$rasp" i18n generate
  npm install --no-audit --no-fund --silent
  types=typescript
  case $name in fifteen*) types=typescript@5 ;; esac
  npm install --no-audit --no-fund --silent --save-dev $types @types/react @types/node
  npx next build 2>&1 | tee build.log
done
