#!/usr/bin/env bash
set -euo pipefail
repo=$(pwd); rasp=$1; out=$2
start=$repo/tests/fixtures/docs/i18n-start/files/bakery
bun eval/docs_try/snip.mjs "$repo/site/src/data/translations" "$out/pages"
app() {
  mkdir -p "$out/$1/src/components"
  cp "$start/package.json" "$start/tsconfig.json" "$out/$1/"
  cp -R "$start/messages" "$out/$1/"
  cp "$start/src/components/basket.tsx" "$out/$1/src/components/"
}
app paths
mkdir -p "$out/paths/src/app/[locale]/bread/[name]" "$out/paths/src/app/[locale]/prices"
cp "$start/src/app/[locale]/"*.tsx "$out/paths/src/app/[locale]/"
cp "$out/pages/paths/src/components/"*.tsx "$out/pages/routing/src/components/footer.tsx" "$out/paths/src/components/"
cp "$out/pages/nextjs/src/app/[locale]/prices/page.tsx" "$out/paths/src/app/[locale]/prices/"
cat > "$out/paths/src/app/[locale]/bread/[name]/page.tsx" <<'P'
import { Languages } from "@/components/languages";
import { Offers } from "@/components/offers";

export default async function Bread({ params }: { params: Promise<{ name: string }> }) {
  return (
    <main>
      <h1>{(await params).name}</h1>
      <Languages />
      <Offers />
    </main>
  );
}
P
printf '[i18n.generate.pathnames]\n"/" = "/"\n"/prices" = { de = "/preise" }\n"/bread/[name]" = { de = "/brot/[name]" }\n' > "$out/paths/rasp.toml"
app plain
mkdir -p "$out/plain/src/app"
cp "$out/pages/routing/src/components/languages.tsx" "$out/plain/src/components/"
cp "$start/src/app/[locale]/page.tsx" "$out/plain/src/app/page.tsx"
sed -e '/generateStaticParams/,/^}/d' -e '/i18n\/routing/d' \
  -e 's|<I18nProvider>{children}</I18nProvider>|<I18nProvider><Languages />{children}</I18nProvider>|' \
  -e '1i import { Languages } from "@/components/languages";' \
  "$start/src/app/[locale]/layout.tsx" > "$out/plain/src/app/layout.tsx"
for name in paths plain; do
  cd "$out/$name"
  git init -q
  "$rasp" i18n generate
  npm install --no-audit --no-fund --silent
  npm install --no-audit --no-fund --silent --save-dev typescript @types/react @types/node
  npx next build 2>&1 | tee build.log
done
