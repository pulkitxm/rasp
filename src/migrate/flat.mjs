import { writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const own = await import(pathToFileURL(process.env.RASP_ESLINT_CONFIG).href);
const config = "default" in own ? own.default : own;
const isText = (glob) => typeof glob === "string";

const lost = [];
const named = (entry, at) =>
  entry.name ? `the entry "${entry.name}"` : `entry ${at + 1}`;
const texts = (ignores, where) => {
  const others = ignores.filter((glob) => !isText(glob)).length;
  if (others > 0)
    lost.push([
      `${others === 1 ? "a function" : `${others} functions`} in ignores of ${where}`,
      "only Node can ask a function, so the files that it ignores are checked",
    ]);
  return ignores.filter(isText);
};

const split = (entry, at) => {
  if (!entry || typeof entry !== "object" || entry.ignores === undefined)
    return [entry];
  const { ignores, ...rest } = entry;
  const others = Object.keys(rest).filter(
    (key) => key !== "name" && key !== "basePath",
  );
  const where = named(entry, at);
  if (others.length === 0) {
    const ignored = texts(ignores, where);
    return ignored.length > 0 ? [{ ...entry, ignores: ignored }] : [];
  }
  if (ignores.length === 0) return [rest];
  const globs = [rest.files ?? "**/*"].flat();
  const files = globs.map((glob) =>
    glob.length === 1 && isText(glob[0]) ? glob[0] : glob,
  );
  const single = files.filter(isText);
  for (const glob of files.filter((glob) => !isText(glob)))
    lost.push([
      `files ${JSON.stringify(glob)} of ${where}`,
      "oxlint has no pattern for files that match every glob of a list",
    ]);
  const scope = JSON.stringify({
    files: single,
    ignores: texts(ignores, where),
  });
  if (single.length === 0) return [];
  const scoped = { ...rest, files: [`rasp-scope:${scope}`] };
  if (rest.files || !rest.settings) return [scoped];
  const { settings, ...kept } = scoped;
  return [{ settings }, kept];
};

const scope = (configs) => {
  const entries = [configs].flat(Infinity).flatMap(split);
  writeFileSync(new URL("lost.json", import.meta.url), JSON.stringify(lost));
  return entries;
};

export default typeof config?.renamePlugins === "function"
  ? { renamePlugins: async (names) => scope(await config.renamePlugins(names)) }
  : scope(await config);
