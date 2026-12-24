// Plays the pieces sound.mjs sends, one after another, and reports how many samples have gone (web/sound.mjs).
class FangSound extends AudioWorkletProcessor {
  constructor() {
    super();
    this.pieces = [];
    this.at = 0; // samples of the first piece already played
    this.played = 0;
    this.blocks = 0;
    this.port.onmessage = (e) => this.pieces.push(e.data);
  }

  process(_inputs, outputs) {
    const [left, right = left] = outputs[0];
    for (let i = 0; i < left.length && this.pieces.length > 0; i++) {
      const { samples, channels } = this.pieces[0];
      left[i] = samples[this.at * channels] / 32768;
      right[i] = samples[this.at * channels + channels - 1] / 32768;
      this.at++;
      this.played++;
      if (this.at * channels >= samples.length) {
        this.pieces.shift();
        this.at = 0;
      }
    }
    if (++this.blocks % 4 === 0) this.port.postMessage({ played: this.played, time: currentTime + left.length / sampleRate });
    return true;
  }
}

registerProcessor('fang-sound', FangSound);
