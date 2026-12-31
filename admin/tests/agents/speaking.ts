/**
 * Speaking without the model for speech, which is a large download. The page, `voice.js` and `microphone.js` are the real ones, and so is the
 * sound from the browser. Only the worker is replaced: it "hears" the words of the test as soon as sound comes.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";

const folder = join(import.meta.dirname, "../../../agents/voice");

/** With `words` empty, nobody says anything. */
export async function speakable(page: Page, words: string) {
  const worker = `
    let pieces = 0;
    onmessage = ({ data }) => {
      const events = [];
      if (data.do === "begin") pieces = 0;
      // The real one needs pieces of this size.
      if (data.do === "sound" && data.sound.length < 640) throw new Error("a piece is too short");
      const words = ${JSON.stringify(words.split(" ").filter(Boolean).map((text) => ({ text })))};
      if (data.do === "sound" && words.length > 0 && ++pieces === 5) events.push({ type: "partial", open: words.slice(0, 2), tail: [] });
      if (data.do === "sound" && words.length > 0 && pieces === 25) events.push({ type: "commit", words }, { type: "eou", p: 0.9 });
      postMessage({ did: data.do, turn: data.turn, events });
    };`;
  await page.route("**/agent/about", (route) => route.fulfill({ json: { scripted: true, voice: true } }));
  await page.route("**/agent/voice/*", (route) => {
    const name = new URL(route.request().url()).pathname.split("/").at(-1) ?? "";
    const body = name === "worker.js" ? worker : readFileSync(join(folder, name), "utf8");
    return route.fulfill({ contentType: "text/javascript", body });
  });
}
