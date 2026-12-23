// The page's side of fangsound's web.rs: what the program hands over is played through an AudioWorklet (sound-worklet.js) at 44100
// samples a second, and queued() says how much of it has not been played. A browser lets the sound start only after a click or a
// key; until it runs, what is handed over goes by at the pace it would have played, so that nothing old is heard later.

const RATE = 44100;
const MOST = RATE; // never more than a second waits
const EXTRAPOLATE = 2048; // samples at most past the worklet's last report

// now: seconds; createContext: makes the AudioContext (null: there is none, as under node)
export function createSound({ now = () => performance.now() / 1000, createContext = null } = {}) {
  let context = null, node = null;
  let sent = 0, played = 0, playedAt = 0; // while the context runs
  let waiting = 0, waitingAt = now(); // while it does not

  const running = () => node !== null && context.state === 'running';
  const queued = () => {
    if (running()) {
      const since = Math.min(EXTRAPOLATE, Math.max(0, (context.currentTime - playedAt) * RATE));
      return Math.max(0, Math.round(sent - played - since));
    }
    return Math.max(0, Math.round(waiting - (now() - waitingAt) * RATE));
  };

  if (createContext) {
    context = createContext();
    context.audioWorklet.addModule(new URL('./sound-worklet.js', import.meta.url)).then(() => {
      const made = new AudioWorkletNode(context, 'fang-sound', { numberOfInputs: 0, outputChannelCount: [2] });
      made.port.onmessage = (e) => ({ played, time: playedAt } = e.data);
      made.connect(context.destination);
      node = made;
    }).catch((e) => console.warn('no sound:', e));
  }

  return {
    queued,
    // samples: an Int16Array of `frames * channels`, which is given away
    push(samples, frames, channels) {
      if (running()) {
        if (queued() + frames > MOST) return;
        sent += frames;
        node.port.postMessage({ samples, channels }, [samples.buffer]);
      } else {
        waiting = Math.min(MOST, queued() + frames);
        waitingAt = now();
      }
    },
    // on a click or a key
    start() {
      if (context && context.state === 'suspended') context.resume();
    },
  };
}
