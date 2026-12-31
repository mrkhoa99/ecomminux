/**
 * Records both conversations of a running demo, see `start.ts`: `node demo/record.ts <folder>`, or only one with `shopper` or `staff` behind it. The browser gives its own pictures, so nothing else
 * of the screen is in the video. Needs `ffmpeg` and the file of `DEMO_FILE`.
 *
 * With `DEMO_VOICE`, a folder, the questions are spoken: the pages hear `shopper-1.wav`, `staff-1.wav` and so on in the place of a
 * microphone, and they are the sound of the video. With `DEMO_SOUND`, another folder with the same names and lengths, the video has these instead, such
 * as the same recordings with an even volume.
 */
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { chromium, type Locator, type Page } from "@playwright/test";
import { enterPassword } from "../tests/people.ts";

const folder = process.argv[2] ?? "video";
/** `DEMO_TALL=1` is for phones: the page looks as on a phone, so the letters are much larger. */
const isTall = process.env["DEMO_TALL"] === "1";
const size = isTall ? { width: 1080, height: 1350 } : { width: 1920, height: 1080 };
const wait = (seconds: number) => new Promise((go) => setTimeout(go, seconds * 1000));
const voices = process.env["DEMO_VOICE"] && resolve(process.env["DEMO_VOICE"]);
mkdirSync(folder, { recursive: true });
const browser = await chromium.launch({ channel: "chrome" });
/** In the page: the next recording in the place of the microphone. Everything after it is as with a real one. */
const microphone = () => {
  navigator.mediaDevices.getUserMedia = async () => {
    const context = new AudioContext();
    const bytes = Uint8Array.from(atob((globalThis as unknown as { nextSound: string }).nextSound), (one) => one.charCodeAt(0));
    const [source, target] = [context.createBufferSource(), context.createMediaStreamDestination()];
    source.buffer = await context.decodeAudioData(bytes.buffer);
    source.connect(target);
    source.start();
    return target.stream;
  };
};
/** What was spoken in this video, and when. */
let spoken: { file: string; at: number }[] = [];

/** `prepare` is not in the video. */
async function record(name: string, prepare: (page: Page) => Promise<void>, act: (page: Page) => Promise<void>) {
  // Larger letters, because many people look at it on a phone.
  if ((process.argv[3] ?? name) !== name) return;
  spoken = [];
  const page = await browser.newPage({ ...(isTall ? { viewport: { width: 480, height: 600 }, deviceScaleFactor: 2.25 } : { viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1.5 }), colorScheme: "light", locale: "en-US" });
  if (voices) await page.addInitScript(microphone);
  await prepare(page);
  const frames = join(folder, `${name}-frames`);
  mkdirSync(frames, { recursive: true });
  const times: number[] = [];
  const session = await page.context().newCDPSession(page);
  session.on("Page.screencastFrame", ({ data, metadata, sessionId }) => {
    writeFileSync(join(frames, `${times.length}.jpg`), Buffer.from(data, "base64"));
    times.push(metadata.timestamp ?? Date.now() / 1000);
    void session.send("Page.screencastFrameAck", { sessionId }).catch(() => undefined);
  });
  await session.send("Page.startScreencast", { format: "jpeg", quality: 95, maxWidth: size.width, maxHeight: size.height });
  await act(page);
  await wait(2.5);
  await session.send("Page.stopScreencast");
  const end = Date.now() / 1000;
  // A picture comes only when something changes, so each one stays until the next.
  const list = times.map((time, n) => `file '${n}.jpg'\nduration ${Math.max((times[n + 1] ?? end) - time, 0.001).toFixed(4)}`);
  writeFileSync(join(frames, "list.txt"), `${list.join("\n")}\nfile '${times.length - 1}.jpg'\n`);
  const filter = `fps=30,scale=${size.width}:${size.height}:force_original_aspect_ratio=decrease:flags=lanczos,pad=${size.width}:${size.height}:-1:-1:white,format=yuv420p`;
  const words = ["-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", "list.txt", "-vf", filter, "-c:v", "libx264", "-crf", "18", "-preset", "medium", "-threads", "3", "-movflags", "+faststart"];
  const sounds = spoken.flatMap(({ file }) => ["-i", file]);
  const begin = times[0] ?? 0;
  const delays = spoken.map(({ at }, n) => `[${n + 1}:a]aresample=48000,adelay=${Math.max(0, Math.round((at - begin) * 1000))}:all=1[s${n}]`);
  const mixed = `${delays.join(";")};${spoken.map((_, n) => `[s${n}]`).join("")}amix=inputs=${spoken.length}:normalize=0,apad[a]`;
  const withSound = spoken.length > 0 ? ["-filter_complex", mixed, "-map", "0:v", "-map", "[a]", "-c:a", "aac", "-b:a", "160k", "-shortest"] : [];
  const at = words.indexOf("-vf");
  execFileSync("ffmpeg", [...words.slice(0, at), ...sounds, ...words.slice(at), ...withSound, join("..", `${name}.mp4`)], { cwd: frames, stdio: "inherit" });
  await page.screenshot({ path: join(folder, `${name}-end.png`) });
  rmSync(frames, { recursive: true });
  await page.close();
}
/** Until the agent has said everything, whatever that is. */
const answered = async (page: Page) => {
  await page.locator("ol[aria-busy=true]").waitFor({ timeout: 5_000 }).catch(() => undefined);
  await page.locator("ol[aria-busy=false]").waitFor({ timeout: 90_000 });
  if ((await page.locator("ol [role=alert]").count()) > 0) throw new Error(await page.locator("ol [role=alert]").first().innerText());
};
const type = async (field: Locator, text: string) => {
  await field.click();
  await field.pressSequentially(text, { delay: 45 });
  await wait(0.5);
};

/** Speaks the question of this number, or types it. */
async function put(page: Page, field: Locator, name: string, number: number, text: string) {
  const file = voices ? join(voices, `${name}-${number}.wav`) : "";
  if (!file || !existsSync(file)) {
    await type(field, text);
    return page.keyboard.press("Enter");
  }
  await page.evaluate((sound) => Object.assign(globalThis, { nextSound: sound }), readFileSync(file).toString("base64"));
  const questions = page.locator(".question, .assistant-question");
  const before = await questions.count();
  await page.getByRole("button", { name: "Speak" }).click();
  const sound = process.env["DEMO_SOUND"];
  spoken.push({ file: sound ? resolve(sound, `${name}-${number}.wav`) : file, at: Date.now() / 1000 });
  await questions.nth(before).waitFor({ timeout: 60_000 });
  console.log(`${name} ${number}: ${await questions.last().innerText()}`);
}
const person = JSON.parse(readFileSync(process.env["DEMO_FILE"] ?? "demo.json", "utf8")) as { email: string };

await record(
  "shopper",
  async (page) => {
    await page.goto("http://127.0.0.1:4300/");
    await page.getByRole("link", { name: /Stoneware mug/ }).first().waitFor();
    await page.waitForLoadState("networkidle");
    await wait(1);
  },
  async (page) => {
    const message = page.getByLabel("Your message");
    let number = 0;
    const send = (text: string) => put(page, message, "shopper", ++number, text);
    await wait(2);
    if (isTall) {
      await page.getByRole("button", { name: "Ask our agent" }).click();
      await wait(1.5);
    }
    const order = page.getByRole("button", { name: "Place order for" });
    for (const text of ["I need a gift for a friend, under 40 dollars", "I'll take two stoneware mugs in blue", "Yes, please", "Deliver to the United States, 10001"]) {
      await send(text);
      await answered(page);
      await wait(2.5);
    }
    // A real agent can ask once more.
    for (let tries = 0; tries < 2 && !(await order.isVisible()); tries++) {
      await send("Yes, please prepare the order");
      await answered(page);
      await wait(2);
    }
    for (const [label, text] of [["Name", "Grace Example"], ["Email address", "grace@example.com"], ["Street", "1 Long Road"], ["City", "New York"]] as const) {
      await type(page.getByLabel(label, { exact: true }), text);
    }
    await wait(1);
    await order.click();
    await page.getByText("your order is confirmed").waitFor();
    await wait(2);
  },
);

await record(
  "staff",
  async (page) => {
    await page.goto("http://127.0.0.1:4100/assistant");
    await enterPassword(page, person);
    await page.getByText("What do you want to know").waitFor();
    await wait(1);
  },
  async (page) => {
    const question = page.getByLabel("Your question");
    let number = 0;
    await wait(2);
    for (const text of ["How are the orders today?", "How are the orders this week?", "How are the orders in December?"]) {
      await put(page, question, "staff", ++number, text);
      await answered(page);
      await wait(1);
      // The whole report, from its beginning to its end.
      const last = page.locator(".assistant-question").last();
      await last.evaluate((one) => scrollTo({ top: one.getBoundingClientRect().top + scrollY - 24, behavior: "smooth" }));
      await wait(4);
      await page.evaluate(() => scrollTo({ top: document.documentElement.scrollHeight, behavior: "smooth" }));
      await wait(4);
    }
  },
);
await browser.close();
