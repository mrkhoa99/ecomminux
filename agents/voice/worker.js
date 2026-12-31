// TinyASR in WebAssembly, beside the page, so that the page does not wait for it. Its interface: include/tinyasr.h of the project.
const get = async (name) => {
  const answer = await fetch(`/agent/voice/${name}`);
  if (!answer.ok) throw new Error(`${name}: ${answer.status}`);
  return new Uint8Array(await answer.arrayBuffer());
};
let asr;
let models = 0;
let session = 0;

const memory = () => new Uint8Array(asr.memory.buffer);
const read = (at) => {
  const all = memory();
  return new TextDecoder().decode(all.slice(at, all.indexOf(0, at)));
};
/** Gives bytes to the program while `use` runs. */
function lend(bytes, use) {
  const at = asr.tinyasr_alloc(bytes.length);
  memory().set(bytes, at);
  try {
    return use(at, bytes.length);
  } finally {
    asr.tinyasr_dealloc(at, bytes.length);
  }
}
/** Something new of the program, or its reason why not. */
function create(make) {
  return lend(new Uint8Array(512), (reason, size) => {
    const made = make(reason, size);
    if (!made) throw new Error(read(reason));
    return made;
  });
}
const ready = (async () => {
  const [program, voice, language] = await Promise.all(["tinyasr.wasm", "silero_vad.onnx", "en.tzf"].map(get));
  const { instance } = await WebAssembly.instantiate(program, { env: { now: () => performance.now() / 1000 } });
  asr = instance.exports;
  models = create((reason, size) => lend(language, (a, an) => lend(voice, (v, vn) => asr.tinyasr_load(a, an, v, vn, reason, size))));
})();

function end() {
  if (!session) return;
  const events = JSON.parse(read(asr.tinyasr_session_finish(session)));
  asr.tinyasr_session_free(session);
  session = 0;
  return events;
}
const does = {
  begin({ about }) {
    end();
    session = create((reason, size) => lend(new TextEncoder().encode("en\0"), (language) => asr.tinyasr_session_new(models, language, asr.tinyasr_clock(), 0, 0, reason, size)));
    if (about) lend(new TextEncoder().encode(`${about}\0`), (words) => asr.tinyasr_session_set_context(session, words, 0, 0, 0));
    return [];
  },
  sound: ({ sound }) => session && JSON.parse(read(lend(new Uint8Array(sound.buffer), (at) => asr.tinyasr_session_push(session, at, sound.length)))),
  end,
};
// One after the other, also while the model still comes: so the first words are not lost.
let last = ready;
onmessage = ({ data }) => {
  last = last
    .then(() => postMessage({ did: data.do, turn: data.turn, events: does[data.do](data) || [] }))
    .catch((error) => postMessage({ did: "fail", turn: data.turn, reason: String(error) }));
};
