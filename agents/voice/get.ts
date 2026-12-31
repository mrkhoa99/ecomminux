/** `npm run voice` gets TinyASR (https://github.com/dkaraush/tinyasr, Apache-2.0) and its English model, 36 MB. Without them, the pages have no microphone. */
import { createHash } from "node:crypto";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const from = "https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84";
/** Always exactly the files that were tried here. */
const files = {
  "tinyasr.wasm": ["web/tinyasr.wasm", "feaf674f85b66ff80243397f3c10f103d5eef92ffae277490601ea45af2eb0e7"],
  "silero_vad.onnx.gz": ["models/silero_vad.onnx.gz", "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13"],
  "en.tzf.gz": ["models/en-ru-uk.tzf.gz", "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53"],
} as const;
const folder = join(import.meta.dirname, "files");
mkdirSync(folder, { recursive: true });
for (const [name, [path, hash]] of Object.entries(files)) {
  const answer = await fetch(`${from}/${path}`);
  if (!answer.ok) throw new Error(`${path}: ${answer.status}`);
  const bytes = Buffer.from(await answer.arrayBuffer());
  if (createHash("sha256").update(bytes).digest("hex") !== hash) throw new Error(`${path} is not the file that was tried`);
  writeFileSync(join(folder, name), bytes);
  console.log(`${name}: ${(bytes.length / 1e6).toFixed(1)} MB`);
}
