import { readFileSync } from "node:fs";
import { join } from "node:path";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";
import { ready } from "./modules.ts";

/** The program of the shop. Browsers see one address for the admin and the API, as behind the proxy of a real shop. */
const shop = process.env["SHOP_ADDRESS"] ?? "http://127.0.0.1:4000";
export const proxy = {
  "/v1": { target: shop },
  "/files": { target: shop },
  // Only for the module `assistant`.
  "/agent/": { target: process.env["AGENT_ADDRESS"] ?? "http://127.0.0.1:4200" },
};

/** The same rules as in the guide for a real shop. The tests use them, so a page that breaks one is found. */
export const headers = {
  "Content-Security-Policy":
    "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; connect-src 'self'; " +
    "form-action 'self'; base-uri 'none'; frame-ancestors 'none'",
  "Referrer-Policy": "no-referrer",
  "X-Content-Type-Options": "nosniff",
};

/** The licences of the libraries in the admin ask that their text goes with it. */
export function licences(): Plugin {
  return {
    name: "licences",
    generateBundle(_options, bundle) {
      const packages = new Set<string>();
      for (const file of Object.values(bundle)) {
        if (file.type !== "chunk") continue;
        for (const id of file.moduleIds) {
          const found = id.match(/^\0?(.*\/node_modules\/(?:@[^/]+\/)?[^/]+)\//);
          if (found?.[1]) packages.add(found[1]);
        }
      }
      const texts = [...packages].sort().map((folder) => {
        const { name, version, license } = JSON.parse(readFileSync(`${folder}/package.json`, "utf8"));
        const text = ["LICENSE", "LICENSE.md", "license"].flatMap((file) => {
          try {
            return [readFileSync(`${folder}/${file}`, "utf8").trim()];
          } catch {
            return [];
          }
        })[0];
        return `${name} ${version} (${license})\n\n${text ?? "The package has no text of its licence."}\n`;
      });
      this.emitFile({ type: "asset", fileName: "licences.txt", source: texts.join(`\n${"-".repeat(80)}\n\n`) });
    },
  };
}

/** Puts the modules of the shop into the admin. */
function modules(): Plugin {
  const list = "virtual:modules";
  return {
    name: "modules",
    enforce: "pre",
    resolveId(source) {
      if (source === list) return `\0${list}`;
      if (source === "@ecomminux/admin") return join(import.meta.dirname, "src/kit.ts");
      return null;
    },
    async load(id) {
      if (id !== `\0${list}`) return null;
      const all = await ready((warning) => this.warn(warning));
      const imports = all.map(({ file }, number) => `import m${number} from ${JSON.stringify(file)};`);
      const entries = all.map(({ name }, number) => `{ name: ${JSON.stringify(name)}, module: m${number} }`);
      return `${imports.join("\n")}\nexport const modules = [${entries.join(", ")}];`;
    },
    configureServer(server) {
      server.watcher.on("change", (file) => {
        if (/\/(modules|examples)\/[^/]+\/index\.ts$/.test(file)) void server.restart();
      });
    },
  };
}

export default defineConfig({
  plugins: [modules(), react(), licences()],
  server: { host: "127.0.0.1", port: 4100, strictPort: true, proxy, fs: { allow: [".", "../clients/typescript"] } },
  preview: { port: 4100, strictPort: true, proxy, headers },
  build: { manifest: true },
});
