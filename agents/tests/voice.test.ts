/** The files for speech to text. The recognition itself needs `npm run voice` before, and is not tested without it. */
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { gunzipSync } from "node:zlib";
import { hasVoice, voiceFile } from "../src/voice.ts";

const folder = join(import.meta.dirname, "../voice");

test("only the files of the list are given out", async () => {
  for (const name of ["", "get.ts", "../src/claude.ts", "files/en.tzf.gz", "constructor", "__proto__"]) assert.equal(await voiceFile(name), undefined, name);
});

test("the pages hear that there is no microphone before the model is there", async () => {
  assert.equal(hasVoice(), existsSync(join(folder, "files/en.tzf.gz")));
  if (!hasVoice()) assert.equal(await voiceFile("en.tzf"), undefined);
  // The rest works without it. A browser asks the server for the microphone itself, so tests of the pages cannot answer in its place.
  assert.ok(await voiceFile("microphone.js"));
});

test("the worker may run WebAssembly, and the pages do not have to", async () => {
  const { headers } = (await voiceFile("worker.js")) ?? {};
  assert.match(headers?.["Content-Security-Policy"] ?? "", /'wasm-unsafe-eval'/);
  assert.match(headers?.["Content-Type"] ?? "", /javascript/);
});

test("TinyASR loads its model and hears nothing in silence", { skip: !hasVoice() }, async () => {
  const file = (name: string) => readFileSync(join(folder, "files", name));
  const { instance } = await WebAssembly.instantiate(file("tinyasr.wasm"), { env: { now: () => performance.now() / 1000 } });
  const asr = instance.exports as any;
  const give = (bytes: Uint8Array) => {
    const at = asr.tinyasr_alloc(bytes.length);
    new Uint8Array(asr.memory.buffer).set(bytes, at);
    return [at, bytes.length] as const;
  };
  const read = (at: number) => {
    const all = Buffer.from(asr.memory.buffer);
    return all.toString("utf8", at, all.indexOf(0, at));
  };
  const reason = give(new Uint8Array(512));
  const models = asr.tinyasr_load(...give(gunzipSync(file("en.tzf.gz"))), ...give(gunzipSync(file("silero_vad.onnx.gz"))), ...reason);
  assert.ok(models, read(reason[0]));
  const session = asr.tinyasr_session_new(models, give(Buffer.from("en\0"))[0], asr.tinyasr_clock(), 0, 0, ...reason);
  assert.ok(session, read(reason[0]));
  asr.tinyasr_session_push(session, give(new Uint8Array(16_000 * 4))[0], 16_000);
  const events = JSON.parse(read(asr.tinyasr_session_finish(session))) as { type: string; words?: unknown[] }[];
  assert.deepEqual(events.flatMap((one) => (one.type === "commit" ? (one.words ?? []) : [])), []);
});
