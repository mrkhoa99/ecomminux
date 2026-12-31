/** Speech to text happens in the browser. This server only gives out the files for it. */
import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { join } from "node:path";

const folder = join(import.meta.dirname, "../voice");
const script = "text/javascript; charset=utf-8";
const files: Record<string, { file: string; type: string; isPacked?: boolean }> = {
  "voice.js": { file: "voice.js", type: script },
  "worker.js": { file: "worker.js", type: script },
  "microphone.js": { file: "microphone.js", type: script },
  "tinyasr.wasm": { file: "files/tinyasr.wasm", type: "application/wasm" },
  "silero_vad.onnx": { file: "files/silero_vad.onnx.gz", type: "application/octet-stream", isPacked: true },
  "en.tzf": { file: "files/en.tzf.gz", type: "application/octet-stream", isPacked: true },
};

/** After `npm run voice`. */
export const hasVoice = () => Object.values(files).every(({ file }) => existsSync(join(folder, file)));

export async function voiceFile(name: string): Promise<{ headers: Record<string, string>; body: Buffer } | undefined> {
  const found = Object.hasOwn(files, name) ? files[name] : undefined;
  // Each file by itself. The pages do not ask for any before `hasVoice` is true, and tests need the small ones without the model.
  if (!found || !existsSync(join(folder, found.file))) return undefined;
  const headers = {
    "Content-Type": found.type,
    "X-Content-Type-Options": "nosniff",
    // The worker has its own rules. So the pages do not have to allow WebAssembly.
    "Content-Security-Policy": "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'",
    "Cache-Control": found.type === script ? "no-cache" : "public, max-age=604800",
    ...(found.isPacked ? { "Content-Encoding": "gzip" } : {}),
  };
  return { headers, body: await readFile(join(folder, found.file)) };
}
