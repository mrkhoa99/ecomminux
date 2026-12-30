/** How an app of one's own is built, with our sign-in and components. Its `vite.config.ts` has one line, see docs/guides/new-admin-ui.md. */
import { join } from "node:path";
import react from "@vitejs/plugin-react";
import type { UserConfig } from "vite";
import { headers, licences, proxy } from "./vite.config.ts";

const admin = import.meta.dirname;
const src = (file: string) => join(admin, "src", file);

export function ownApp(folder: string, port: number): UserConfig {
  return {
    root: folder,
    plugins: [react(), licences()],
    resolve: {
      alias: [
        { find: /^@ecomminux\/admin\/app$/, replacement: src("app.ts") },
        { find: /^@ecomminux\/admin\/style\.css$/, replacement: src("style.css") },
      ],
      // Two copies of these would not know of each other.
      dedupe: ["react", "react-dom", "@tanstack/react-query", "@tanstack/react-router"],
    },
    server: { host: "127.0.0.1", port, strictPort: true, proxy, fs: { allow: [folder, admin, join(admin, "../clients/typescript")] } },
    preview: { port, strictPort: true, proxy, headers },
  };
}
