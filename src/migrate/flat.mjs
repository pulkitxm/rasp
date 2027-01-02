import { pathToFileURL } from "node:url";

const own = await import(pathToFileURL(process.env.RASP_ESLINT_CONFIG).href);
const config = "default" in own ? own.default : own;
const isText = (glob) => typeof glob === "string";

const split = (entry) => {
  if (!entry || typeof entry !== "object" || entry.ignores === undefined)
    return [entry];
  const { ignores, ...rest } = entry;
  const others = Object.keys(rest).filter(
    (key) => key !== "name" && key !== "basePath",
  );
  if (others.length === 0) return [entry];
  if (ignores.length === 0) return [rest];
  const globs = [rest.files ?? "**/*"].flat();
  const files = globs.map((glob) =>
    glob.length === 1 && isText(glob[0]) ? glob[0] : glob,
  );
  const scope = JSON.stringify({
    files: files.filter(isText),
    ignores: ignores.filter(isText),
  });
  const scoped = {
    ...rest,
    files: [`rasp-scope:${scope}`, ...files.filter((glob) => !isText(glob))],
  };
  if (rest.files || !rest.settings) return [scoped];
  const { settings, ...kept } = scoped;
  return [{ settings }, kept];
};

const scope = (configs) => [configs].flat(Infinity).flatMap(split);

export default typeof config?.renamePlugins === "function"
  ? { renamePlugins: async (names) => scope(await config.renamePlugins(names)) }
  : scope(await config);
