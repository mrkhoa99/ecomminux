/**
 * Finds the parts of the admin in the modules of the shop, and checks that they fit together. The build uses it, and
 * `npm run places` lists what there is.
 */
import { existsSync, readFileSync, statSync } from "node:fs";
import { basename, join, relative, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import type { Module } from "./src/places.ts";

const admin = import.meta.dirname;
const project = join(admin, "..");

export interface Found {
  name: string;
  /** With the description of the module for the admin. */
  file: string;
  module: Module;
}

/** The modules that the shop uses, as Rust does. A folder that is only there is not enough. */
export function namesInShop(cargo: string): string[] {
  const section = cargo.split(/^\[dependencies\]\s*$/m)[1]?.split(/^\[/m)[0] ?? "";
  return [...section.matchAll(/^([a-z0-9_]+)\s*[.=]/gm)].flatMap((one) => one[1] ?? []);
}

/** `ADMIN_MODULES` adds folders that are not in the shop, for the tests and to try something. */
export async function find(more = process.env["ADMIN_MODULES"] ?? ""): Promise<Found[]> {
  const inShop = namesInShop(readFileSync(join(project, "shop/Cargo.toml"), "utf8"));
  const files = inShop.map((name) => ({ name, file: join(project, "modules", name, "admin/index.ts") }));
  const added = more.split(",").filter(Boolean).map((folder) => ({ name: basename(folder), file: resolve(admin, folder, "index.ts") }));
  const own = { name: "admin", file: join(admin, "src/module.ts") };
  const others = [...files.filter(({ file }) => existsSync(file)), ...added];
  // The order of the parts in a place depends on this one.
  const all = [own, ...others.sort((a, b) => (a.name < b.name ? -1 : 1))];
  return Promise.all(
    all.map(async ({ name, file }) => {
      try {
        // With the time, because the same name would give the old text again while somebody works on it.
        const { default: module } = await import(`${pathToFileURL(file)}?${statSync(file).mtimeMs}`);
        if (!module) throw new Error("it has no `export default`");
        return { name, file, module };
      } catch (error) {
        const why = error instanceof Error ? error.message : String(error);
        throw new Error(`${relative(project, file)} cannot be read: ${why}\nIt may import only types and its own files, and loads pages with import().`);
      }
    }),
  );
}

/** What the types cannot say, or say with fewer words. `wrong` stops the build. */
export function check(all: readonly Found[]): { wrong: string[]; soon: string[] } {
  const wrong: string[] = [];
  const soon: string[] = [];
  const places = new Map<string, { ended?: string }>();
  for (const { name, module } of all) {
    for (const [place, about] of Object.entries(module.places ?? {})) {
      if (!place.startsWith(`${name}.`)) wrong.push(`${name}: the name of the place "${place}" must begin with "${name}."`);
      places.set(place, about);
    }
  }
  // They are outside of the menu, for people who are not signed in.
  const addresses = new Map([["/password", "admin"], ["/forgotten", "admin"]]);
  for (const { name, module } of all) {
    for (const { address } of module.pages ?? []) {
      // `/a/$id` and `/a/$number` are the same address.
      const same = address.replace(/\$\w+/g, "$");
      const other = addresses.get(same);
      if (other) wrong.push(`${name}: the page "${address}" has the same address as a page of ${other}`);
      addresses.set(same, name);
      const isBelow = address === `/${name}` || address.startsWith(`/${name}/`);
      if (name !== "admin" && !isBelow) wrong.push(`${name}: the address "${address}" must begin with "/${name}"`);
    }
    for (const { place } of module.parts ?? []) {
      const known = places.get(place);
      if (!known) wrong.push(`${name}: there is no place "${place}". "npm run places" lists all`);
      else if (known.ended) soon.push(`${name}: the place "${place}" will end. Use "${known.ended}"`);
    }
  }
  for (const [place, { ended }] of places) {
    if (ended && !places.has(ended)) wrong.push(`the place "${place}" names "${ended}" as the new one, which does not exist`);
  }
  return { wrong, soon };
}

/** The checked modules of this shop. */
export async function ready(tell: (warning: string) => void): Promise<Found[]> {
  const all = await find();
  const { wrong, soon } = check(all);
  soon.forEach(tell);
  if (wrong.length > 0) throw new Error(`The parts of the admin do not fit together:\n  ${wrong.join("\n  ")}`);
  return all;
}

export function list(all: readonly Found[]): string {
  const lines = all.flatMap(({ module }) =>
    Object.entries(module.places ?? {}).flatMap(([place, { kind, about, ended }]) => {
      const inIt = all.flatMap(({ name, module }) => (module.parts ?? []).filter((part) => part.place === place).map(() => name));
      const end = ended ? [`  will end, use ${ended}`] : [];
      return [`${place} (${kind})`, `  ${about}`, ...end, `  in it: ${inIt.join(", ") || "nothing"}`];
    }),
  );
  return lines.join("\n");
}

if (import.meta.main ?? process.argv[1] === import.meta.filename) {
  try {
    const all = await ready((warning) => console.warn(`Warning: ${warning}`));
    if (!process.argv.includes("--check")) console.log(list(all));
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}
