// The sound of the microphone in pieces of 40 ms with 16,000 values in a second, as TinyASR needs it.
class Microphone extends AudioWorkletProcessor {
  constructor() {
    super();
    this.step = sampleRate / 16_000;
    this.kept = [];
    this.at = 0;
    this.ready = [];
  }
  process([[sound] = []]) {
    if (!sound) return true;
    this.kept.push(...sound);
    // The middle of each step, so that high tones do not become wrong low ones.
    while (this.at + this.step <= this.kept.length) {
      const [begin, end] = [Math.floor(this.at), Math.max(Math.floor(this.at + this.step), Math.floor(this.at) + 1)];
      let sum = 0;
      for (let n = begin; n < end; n++) sum += this.kept[n];
      this.ready.push(sum / (end - begin));
      this.at += this.step;
    }
    const used = Math.floor(this.at);
    this.kept.splice(0, used);
    this.at -= used;
    if (this.ready.length >= 640) {
      const piece = Float32Array.from(this.ready);
      this.ready = [];
      this.port.postMessage(piece, [piece.buffer]);
    }
    return true;
  }
}
registerProcessor("microphone", Microphone);
