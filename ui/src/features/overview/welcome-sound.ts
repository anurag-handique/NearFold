// The sound of the start page: a felt piano. It is worked out here from plain waves, so there is no file and nobody
// else's recording. The tune draws the mark: an N goes up, down and up again, and so do its four notes. The second chord is home.

const RATE = 48_000;
const SECONDS = 6;
/** The loudest point. It leaves room, because it comes unasked. */
const PEAK = 0.45;

type Key = readonly [note: number, start: number, loud: number, pan: number];
/** Notes as in MIDI, where 60 is the middle C. The keys of a chord are not struck at quite the same time. */
const KEYS: readonly Key[] = [
  // F major with its ninth.
  [41, 0.05, 0.3, -0.3],
  [48, 0.072, 0.2, -0.15],
  [57, 0.094, 0.2, 0.05],
  // C major with its ninth.
  [36, 1.28, 0.34, -0.3],
  [43, 1.31, 0.24, -0.2],
  [52, 1.34, 0.2, 0],
  [62, 1.37, 0.17, 0.1],
  // The tune.
  [67, 0.1, 0.24, 0.1],
  [74, 0.46, 0.3, 0.2],
  [72, 0.82, 0.25, 0.15],
  [79, 1.42, 0.36, 0.25],
];
/** A quiet chord that comes up under the second one. */
const UNDER = [48, 55, 64, 74] as const;

const hertz = (note: number) => 440 * 2 ** ((note - 69) / 12);

/** Noise that is the same each time. */
function noise(seed: number): () => number {
  let state = seed;
  return () => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) | 0;
    return state / 2 ** 31;
  };
}

/** A soft room: sound that fades, and loses its high tones first. */
async function room(context: BaseAudioContext, seconds: number, pause: () => Promise<void>): Promise<AudioBuffer> {
  const buffer = context.createBuffer(2, RATE * seconds, RATE);
  for (const side of [0, 1]) {
    const next = noise(11 + side * 97);
    const data = buffer.getChannelData(side);
    let soft = 0;
    for (let at = 0; at < data.length; at += 1) {
      const part = at / data.length;
      soft += (next() - soft) * (0.4 * (1 - part) ** 2 + 0.03);
      data[at] = soft * Math.min(1, at / 900) * (1 - part) * Math.exp(-4.2 * part);
      if (at % 20_000 === 0) await pause();
    }
  }
  return buffer;
}

/** Gives the page its turn when this has worked for a few milliseconds, so that the picture keeps moving. */
function breaks(): () => Promise<void> {
  let since = performance.now();
  return async () => {
    if (performance.now() - since < 6) return;
    await new Promise((done) => setTimeout(done));
    since = performance.now();
  };
}

/** One wave that starts at once and fades, added to the others. */
function ring(data: Float32Array, high: number, top: number, attack: number, fade: number) {
  const turn = (2 * Math.PI * high) / RATE;
  const rise = Math.round(attack * RATE);
  for (let at = 0; at < rise; at += 1) data[at]! += Math.sin(turn * at) * top * (at / rise);
  // A point that goes round and inwards, which costs far less than a sine for each sample.
  const less = Math.exp(-1 / (fade * RATE));
  const across = Math.cos(turn) * less;
  const along = Math.sin(turn) * less;
  let x = Math.cos(turn * rise) * top;
  let y = Math.sin(turn * rise) * top;
  // By the end it cannot be heard.
  const end = Math.min(data.length, rise + Math.round(7 * fade * RATE));
  for (let at = rise; at < end; at += 1) {
    data[at]! += y;
    const next = x * across - y * along;
    y = x * along + y * across;
    x = next;
  }
}

/** The strings of one key. The browser could add up its own waves, but takes more than a second for this many. */
async function strings(context: BaseAudioContext, base: number, loud: number, seconds: number, pause: () => Promise<void>): Promise<AudioBuffer> {
  const buffer = context.createBuffer(1, Math.ceil(seconds * RATE), RATE);
  const data = buffer.getChannelData(0);
  for (let tone = 1; tone <= 9 && base * tone < 7000; tone += 1) {
    // A stiff string is a little sharp in its high tones, and felt takes most of them away.
    const high = base * tone * Math.sqrt(1 + 0.00035 * tone * tone);
    const share = loud * tone ** -1.5 * Math.exp((-base * tone) / 2600);
    const fade = (1.5 / (1 + 0.42 * (tone - 1))) * (220 / base) ** 0.3;
    // Two strings that differ a little, each with a quick part and one that stays.
    for (const cents of [-0.9, 0.9]) {
      ring(data, high * 2 ** (cents / 1200), share * 0.5, 0.007, fade * 0.35);
      ring(data, high * 2 ** ((cents * 1.6) / 1200), share * 0.22, 0.012, fade * 1.1);
      await pause();
    }
  }
  return buffer;
}

export async function renderWelcome(): Promise<AudioBuffer> {
  const pause = breaks();
  const context = new OfflineAudioContext(2, RATE * SECONDS, RATE);
  const out = context.createGain();
  out.gain.setValueAtTime(1, SECONDS - 1.2);
  out.gain.linearRampToValueAtTime(0, SECONDS - 0.02);
  out.connect(context.destination);

  const hall = context.createConvolver();
  hall.buffer = await room(context, 3, pause);
  const wet = context.createGain();
  wet.gain.value = 0.5;
  hall.connect(wet).connect(out);
  /** To the listener, and to the room. */
  const place = (node: AudioNode, pan: number, far: number) => {
    const side = context.createStereoPanner();
    side.pan.value = pan;
    const send = context.createGain();
    send.gain.value = far;
    node.connect(side).connect(out);
    side.connect(send).connect(hall);
  };
  /** A level that jumps up and then fades. */
  const struck = (start: number, attack: number, top: number, fade: number) => {
    const level = context.createGain();
    level.gain.setValueAtTime(0, start);
    level.gain.linearRampToValueAtTime(top, start + attack);
    level.gain.setTargetAtTime(0, start + attack, fade);
    return level;
  };

  const hiss = context.createBuffer(1, RATE * 2, RATE);
  const next = noise(5);
  const data = hiss.getChannelData(0);
  for (let at = 0; at < data.length; at += 1) data[at] = next();

  for (const [note, start, loud, pan] of KEYS) {
    const sum = context.createGain();
    place(sum, pan, 0.45);
    const string = context.createBufferSource();
    string.buffer = await strings(context, hertz(note), loud, SECONDS - start, pause);
    string.connect(sum);
    string.start(start);
    // The hammer.
    const felt = context.createBufferSource();
    felt.buffer = hiss;
    const dull = context.createBiquadFilter();
    dull.type = "lowpass";
    dull.frequency.value = 320;
    felt.connect(dull).connect(struck(start, 0.004, loud * 0.35, 0.018)).connect(sum);
    felt.start(start, start % 1, 0.15);
  }

  const warm = context.createBiquadFilter();
  warm.type = "lowpass";
  warm.frequency.value = 900;
  const body = context.createGain();
  body.gain.setValueAtTime(0, 1.1);
  body.gain.linearRampToValueAtTime(1, 2.3);
  body.gain.setTargetAtTime(0, 2.7, 0.9);
  warm.connect(body);
  place(body, 0, 0.8);
  for (const note of UNDER) {
    for (const cents of [-8, 8]) {
      const wave = context.createOscillator();
      wave.type = "sawtooth";
      wave.frequency.value = hertz(note);
      wave.detune.value = cents;
      const level = context.createGain();
      level.gain.value = 0.011;
      wave.connect(level).connect(warm);
      wave.start(1);
    }
  }

  const sound = await context.startRendering();
  const sides = [sound.getChannelData(0), sound.getChannelData(1)];
  let loudest = 0;
  for (const side of sides) for (const value of side) loudest = Math.max(loudest, Math.abs(value));
  for (const side of sides) for (let at = 0; at < side.length; at += 1) side[at] = ((side[at] ?? 0) / loudest) * PEAK;
  return sound;
}

/** Whether the start page has opened with it since the app was opened. */
const heard = { yes: false };

export const welcomeIsOver = () => heard.yes;

/** Lets it play once more, for the test of the first run. */
export function forgetWelcome() {
  heard.yes = false;
}

/**
 * Plays it once each time the app is opened, and says when it begins. Where sound is missing or not allowed it stays silent
 * and begins all the same. Returns how to keep it from starting; once it plays it rings out, also on the next page.
 */
export function playWelcome(onBegin: () => void): () => void {
  if (heard.yes) return () => undefined;
  let ended = false;
  const begin = () => {
    if (ended || heard.yes) return;
    heard.yes = true;
    onBegin();
  };
  if (typeof OfflineAudioContext === "undefined" || typeof AudioContext === "undefined") {
    begin();
    return () => undefined;
  }
  let context: AudioContext | null = null;
  const close = () => {
    const open = context;
    context = null;
    void open?.close().catch(() => undefined);
  };
  const play = async () => {
    // React starts each page twice in development. The first one has ended by now.
    await new Promise((done) => setTimeout(done));
    if (ended) return;
    const sound = await renderWelcome();
    if (ended) return;
    context = new AudioContext();
    // A browser that waits for a click would play it much too late.
    if (context.state === "suspended") await Promise.race([context.resume(), new Promise((done) => setTimeout(done, 400))]);
    if (ended || context?.state !== "running") return close();
    const source = context.createBufferSource();
    source.buffer = sound;
    source.connect(context.destination);
    source.addEventListener("ended", close);
    source.start();
  };
  void play().catch(close).finally(begin);
  return () => {
    ended = true;
  };
}
