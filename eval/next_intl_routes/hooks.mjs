import { existsSync, readFileSync } from "node:fs";
import { createRequire, registerHooks } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

export async function resolveFrom(packages, stubs = {}) {
  const hasNext = existsSync(`${packages}/node_modules/next`);
  const swc =
    hasNext && createRequire(`${packages}/package.json`)("next/dist/build/swc");
  if (swc) await swc.loadBindings();
  const above = pathToFileURL(`${packages}/package.json`).href;
  registerHooks({
    resolve(name, context, next) {
      if (name.startsWith("./") && /\.tsx?$/.test(context.parentURL ?? "")) {
        const files = [".ts", ".tsx", "/index.ts"].map(
          (end) => new URL(`${name}${end}`, context.parentURL),
        );
        const file = files.find((each) => existsSync(fileURLToPath(each)));
        if (file) return next(file.href, context);
      }
      const plainName = name.replace(/\.js$/, "");
      if (Object.hasOwn(stubs, plainName))
        return { url: stubs[plainName], shortCircuit: true };
      if (/^(node:|file:|[./])/.test(name)) return next(name, context);
      const full = /^next\/[a-z-]+$/.test(name) ? `${name}.js` : name;
      return next(full, {
        ...context,
        parentURL: context.parentURL?.includes("node_modules")
          ? context.parentURL
          : above,
      });
    },
    load(url, context, next) {
      if (!url.endsWith(".tsx")) return next(url, context);
      const { code } = swc.transformSync(
        readFileSync(fileURLToPath(url), "utf8"),
        {
          jsc: {
            parser: { syntax: "typescript", tsx: true },
            target: "es2022",
            transform: { react: { runtime: "automatic" } },
          },
          module: { type: "es6" },
        },
      );
      return { format: "module", shortCircuit: true, source: code };
    },
  });
}
