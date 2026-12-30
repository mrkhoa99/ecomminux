import { defineConfig } from "vite";
import { ownApp } from "../../own-app.ts";

export default defineConfig(ownApp(import.meta.dirname, 4120));
