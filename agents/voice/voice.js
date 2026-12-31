// Speech becomes text in the browser. The sound never leaves the computer of the person.
let worker;
let turns = 0;
const LONGEST = 60_000;
const NOTHING_SAID = 10_000;
/** Somebody who goes on after a sentence is not cut off. */
const PAUSE = 2_000;
/** A short question does not always sound like a whole sentence. */
const LONG_PAUSE = 3_000;

/**
 * Listens to one question. `about` has words that are likely, such as the names of products. `ready` is called when the model is there, `heard`
 * gets all the words so far, and `ended` comes once at the end, with the text, or with a reason: "refused" without a microphone, or "broken".
 * The answer has `stop`, which ends it at once.
 */
export function listen({ about = "", ready, heard, ended }) {
  const turn = ++turns;
  let [sure, open] = [[], []];
  let [stream, context, pause, isOver] = [undefined, undefined, undefined, false];
  const text = () => [...sure, ...open].map((word) => word.text.trim()).join(" ").replace(/\s+/g, " ").trim();
  const off = () => {
    for (const track of stream?.getTracks() ?? []) track.stop();
    void context?.close();
    context = undefined;
    clearTimeout(pause);
    clearTimeout(silence);
    clearTimeout(longest);
  };
  const finish = (reason) => {
    if (isOver) return;
    isOver = true;
    off();
    worker?.removeEventListener("message", got);
    worker?.removeEventListener("error", broke);
    if (reason === "broken") {
      worker?.terminate();
      worker = undefined;
    }
    ended(reason ? "" : text(), reason);
  };
  const stop = () => {
    if (isOver) return;
    off();
    if (stream) worker.postMessage({ do: "end", turn });
    else finish();
  };
  const silence = setTimeout(() => !text() && stop(), NOTHING_SAID);
  const longest = setTimeout(stop, LONGEST);
  const broke = (error) => {
    console.error("voice:", error.message ?? error);
    finish("broken");
  };
  const got = ({ data }) => {
    if (data.turn !== turn) return;
    if (data.did === "fail") return broke(data.reason);
    if (data.did === "begin") ready();
    const before = text();
    let isSentence = false;
    for (const event of data.events) {
      if (event.type === "commit") [sure, open] = [[...sure, ...event.words], []];
      else if (event.type === "replace") [sure, open] = [event.words, []];
      else if (event.type === "partial") open = [...event.open, ...event.tail];
      else if (event.type === "eou" && event.p > 0.5) isSentence = true;
    }
    if (text() !== before) {
      heard(text());
      clearTimeout(pause);
      pause = setTimeout(stop, LONG_PAUSE);
    }
    if (data.did === "end") return finish();
    if (isSentence && text()) {
      clearTimeout(pause);
      pause = setTimeout(stop, PAUSE);
    }
  };
  (async () => {
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch {
      return finish("refused");
    }
    if (isOver) return off();
    worker ??= new Worker("/agent/voice/worker.js");
    worker.addEventListener("message", got);
    worker.addEventListener("error", broke);
    worker.postMessage({ do: "begin", turn, about });
    context = new AudioContext();
    const own = context;
    await own.audioWorklet.addModule("/agent/voice/microphone.js");
    if (own.state === "closed") return;
    const microphone = new AudioWorkletNode(own, "microphone");
    microphone.port.onmessage = ({ data }) => worker?.postMessage({ do: "sound", turn, sound: data }, [data.buffer]);
    own.createMediaStreamSource(stream).connect(microphone);
    await own.resume();
  })().catch(broke);
  return { stop };
}
