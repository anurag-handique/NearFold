// The moving picture behind the page that asks for folders: the mark as a folded strip, lit from the left, above waves
// that roll out of the screen.
// Plain WebGL 2. Everything is worked out on the graphics card, and nothing is loaded.

export type Colour = readonly [number, number, number];
type Spot = { x: number; y: number };
export type StageLook = {
  /** The accent colour, each part from 0 to 1. */
  accent: Colour;
  /** The darker one of the folded strip. */
  fold: Colour;
  dark: boolean;
};
/** Places on the canvas in CSS pixels. */
type Box = { x: number; y: number; width: number; height: number };
export type StageLayout = { mark: Box; text: Box };
export type StageScene = {
  /**
   * The pointer goes from -1 to 1 across and up, and is null when it is not on the page. The mark unfolds: `unfolding` is
   * how many seconds ago that began, and below 0 there is no mark yet.
   */
  draw(seconds: number, pointer: Spot | null, unfolding: number): void;
  resize(width: number, height: number, scale: number, layout: StageLayout): void;
  look(look: StageLook): void;
  dispose(): void;
};

const ROWS = 130;
const COLUMNS = 190;
/** How much the camera enlarges, and how far from it the mark hangs. */
const FOCAL = 1.9;
const MARK_AT = 5;
/** How high the camera is above the water. */
const ABOVE = 1.08;
/** Dots of the picture of the waves for each CSS pixel. The glass blurs them, so more would not show. */
const WAVE_SCALE = 0.8;

/** When the closed strip is there, when it starts to open and when it lies still, in seconds. The second chord is at 1.3. */
const CLOSED = 0.45;
const OPENS = 0.5;
const UNFOLDED = 1.85;

/** How far the mark is open, where 1 is the whole N. It goes a little too far and comes back, as paper does. */
function openness(seconds: number): number {
  const left = Math.min(1, Math.max(0, (seconds - OPENS) / (UNFOLDED - OPENS))) ** 1.6 - 1;
  return 1 + 2.2 * left ** 3 + 1.2 * left ** 2;
}

const PROJECT = `
uniform vec2 uCentre; uniform float uAspect;
vec4 project(vec3 p) { float w = max(-p.z, 1e-3); return vec4(${FOCAL} * p.x / uAspect + uCentre.x * w, ${FOCAL} * p.y + uCentre.y * w, (w - 1.0) * 0.1 - 0.5 * w, w); }`;

const WAVE_VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec2 aAt; // across from -1 to 1, and the row
uniform float uTime; uniform float uHeight; uniform float uPoints; uniform vec3 uTouch; // across, away, and how strongly
out float vShade; out float vAlpha; out float vBlur;
${PROJECT}
float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p); f = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y) * 2.0 - 1.0;
}
// Water: long swells with sharp crests, and smaller ones that ride on them. All of it travels towards the viewer.
float crest(float x) { return 1.0 - 2.0 * pow(abs(sin(x * 0.5)), 1.25); }
float swell(vec2 q) { return 0.20 * crest(q.y * 1.75 + q.x * 0.45) + 0.13 * crest(q.y * 2.5 - q.x * 1.05 + uTime * 0.35); }
// The height, and how steeply it rises towards the viewer. The large swells alone are near enough for the second.
vec2 water(vec2 p) {
  vec2 q = vec2(p.x, p.y - uTime * 0.95);
  q += 0.45 * vec2(noise(q * 0.45 + 7.0), noise(q * 0.45 - uTime * 0.07));
  float h = swell(q);
  float rise = swell(q + vec2(0.0, 0.12)) - h;
  return vec2(h + 0.17 * noise(q * vec2(0.75, 0.95) + vec2(0.0, uTime * 0.12)), rise);
}
void main() {
  float s = (aAt.y - fract(uTime * 5.0)) / ${ROWS}.0;
  float z = -0.55 - 17.0 * pow(max(s, 0.0), 1.6);
  float x = aAt.x * (2.1 + 1.35 * -z);
  vec2 sea = water(vec2(x, z)) * 1.3;
  float h = sea.x, slope = sea.y;
  // The water rises a little under the pointer, and slow rings run out from there.
  float far = length(vec2(x - uTouch.x, z + uTouch.y)) / (0.75 + 0.24 * uTouch.y);
  float rise = exp(-far * far) * 0.15 + sin(far * 4.0 - uTime * 1.8) * exp(-far * 1.1) * 0.022;
  h += rise * uTouch.z * (0.6 + 0.14 * uTouch.y);
  vec3 p = vec3(x, -${ABOVE} + h, z);
  gl_Position = project(p);
  float w = -z;
  float near = smoothstep(2.4, 0.9, w);
  vShade = clamp(0.50 + h * 0.95 + slope * 1.5 + 0.10 * uTouch.z * exp(-far * far), 0.0, 1.0);
  vAlpha = smoothstep(17.0, 7.0, w) * mix(1.0, 0.62, near) * smoothstep(0.55, 0.95, w);
  vBlur = mix(0.25, 1.0, near);
  gl_PointSize = uPoints * clamp((0.0095 + 0.011 * vShade + 0.012 * near) * ${FOCAL} * uHeight * 0.5 / w, 1.2, 30.0);
}`;

const WAVE_FRAGMENT = `#version 300 es
precision highp float;
in float vShade; in float vAlpha; in float vBlur;
uniform vec3 uAccent; uniform float uDark; uniform float uPoints; uniform float uStrength; uniform vec4 uText;
out vec4 colour;
void main() {
  float a = vAlpha * uStrength;
  if (uPoints > 0.0) {
    float d = length(gl_PointCoord - 0.5) * 2.0;
    a *= 1.0 - smoothstep(1.0 - 0.85 * vBlur, 1.0, d);
  }
  // Quiet behind the words.
  vec2 t = abs(gl_FragCoord.xy - uText.xy) / uText.zw;
  a *= mix(0.07, 1.0, smoothstep(0.92, 1.5, pow(pow(t.x, 4.0) + pow(t.y, 4.0), 0.25)));
  vec3 light = mix(uAccent * 1.15 + vec3(0.06, 0.16, 0.24), uAccent * 0.90 + 0.06, vShade);
  vec3 night = mix(uAccent * 0.50, uAccent * 0.85, vShade * vShade);
  vec3 c = mix(light, night, uDark);
  a *= mix(0.42 + 0.58 * vShade, 0.55 + 0.45 * vShade, uDark);
  colour = vec4(clamp(c, 0.0, 1.0) * a, a * mix(1.0, 0.45, uDark));
}`;

// The waves are drawn on a smaller picture of their own, and laid on the page through this: as water under frosted glass.
const GLASS_VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec2 aAt;
out vec2 vAt;
void main() { vAt = aAt * 0.5 + 0.5; gl_Position = vec4(aAt, 0.0, 1.0); }`;

const GLASS_FRAGMENT = `#version 300 es
precision highp float;
in vec2 vAt;
uniform sampler2D uWaves; uniform vec2 uStep;
out vec4 colour;
void main() {
  // Nearer water is less sharp.
  vec2 reach = uStep * mix(3.4, 1.5, smoothstep(0.0, 0.6, vAt.y));
  vec4 sum = texture(uWaves, vAt) * 0.20;
  for (int i = 0; i < 6; i++) {
    float turn = float(i) * 1.0472;
    vec2 way = vec2(cos(turn), sin(turn));
    sum += texture(uWaves, vAt + way * reach * 0.5) * 0.085;
    sum += texture(uWaves, vAt + vec2(way.y, -way.x) * reach) * 0.0483;
  }
  colour = sum * 1.25;
  colour.rgb = min(colour.rgb, vec3(1.0)); colour.a = min(colour.a, 1.0);
}`;

const MARK_VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec2 aAt;
uniform float uSize; uniform float uShown;
out vec2 vAt;
${PROJECT}
void main() { vAt = aAt * 0.56; gl_Position = project(vec3((vAt - vec2(0.0, 0.14 * (1.0 - uShown))) * uSize, -${MARK_AT}.0)); }`;

// The mark, one unit high with its middle at 0. The edges come from distances, so they are smooth at every size.
const MARK_FRAGMENT = `#version 300 es
precision highp float;
in vec2 vAt;
uniform vec3 uAccent; uniform vec3 uFold; uniform float uOpen; uniform float uShown;
out vec4 colour;
// The one lamp: on the left, a little above and in front.
const vec3 LAMP = vec3(-0.760, 0.380, 0.527);
// How far the diagonal stands off the two strips in the middle.
const float LIFT = 0.04;
// From the middle to each strip.
#define APART (uOpen / 3.0)
float strip(vec2 p, float middle) { vec2 d = abs(p - vec2(middle, 0.0)) - vec2(1.0 / 6.0, 0.5); return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0); }
float fold(vec2 p) {
  const float wide = 1.0 / 6.0; vec2 e = vec2(-APART, 0.5);
  p = p.y < 0.0 ? -p : p;
  vec2 w = p - e; w.x -= clamp(w.x, -wide, wide);
  vec2 d = vec2(dot(w, w), -w.y);
  float s = p.x * e.y - p.y * e.x;
  p = s < 0.0 ? -p : p;
  vec2 v = p - vec2(wide, 0.0); v -= e * clamp(dot(v, e) / dot(e, e), -1.0, 1.0);
  d = min(d, vec2(dot(v, v), wide * e.y - abs(s)));
  return sqrt(d.x) * sign(-d.y);
}
void main() {
  float dot_ = fwidth(vAt.y);
  float folded = fold(vAt), strips = min(strip(vAt, -APART), strip(vAt, APART));
  float onFold = clamp(0.5 - folded / dot_, 0.0, 1.0);
  float inside = clamp(0.5 - min(folded, strips) / dot_, 0.0, 1.0);

  // Nothing at the two creases, most in the middle.
  float y = clamp(vAt.y, -0.5, 0.5);
  float high = 0.006 + LIFT * pow(cos(3.14159 * y), 2.0);
  // What the diagonal keeps from the strips: the light of the lamp, and close to it the light of the room.
  float lit = smoothstep(-0.01 - 0.8 * high, 0.012 + 1.1 * high, fold(vAt + LAMP.xy / LAMP.z * high));
  float near = 1.0 - 0.45 * exp(-max(folded, 0.0) / (0.012 + 0.9 * high));
  float shade = mix(0.40, 1.0, lit) * near;

  float fall = 0.40 * clamp(0.5 - 0.62 * vAt.x + 0.30 * vAt.y, 0.0, 1.0);
  vec3 bowed = normalize(vec3(0.0, LIFT * 3.14159 * sin(6.28318 * y), 1.0));
  vec3 low = pow(uAccent, vec3(2.2)) * (0.30 + 0.92 * LAMP.z + fall) * shade;
  vec3 top = pow(uFold, vec3(2.2)) * (0.30 + 0.92 * dot(bowed, LAMP) + fall);
  vec3 c = pow(clamp(mix(low, top, onFold), 0.0, 1.0), vec3(1.0 / 2.2));
  // Less than one step of colour, so that the soft shades have no bands.
  c += (fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715)))) - 0.5) / 255.0;
  colour = vec4(clamp(c, 0.0, 1.0), 1.0) * inside * uShown;
}`;

/** Null when the PC cannot draw it. */
export function createStage(canvas: HTMLCanvasElement): StageScene | null {
  const gl = canvas.getContext("webgl2", { alpha: true, antialias: false, depth: false, premultipliedAlpha: true, powerPreference: "low-power" });
  if (!gl) return null;

  const program = (vertex: string, fragment: string) => {
    const made = gl.createProgram();
    for (const [type, source] of [
      [gl.VERTEX_SHADER, vertex],
      [gl.FRAGMENT_SHADER, fragment],
    ] as const) {
      const shader = gl.createShader(type);
      if (!shader) return null;
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(made, shader);
      gl.deleteShader(shader);
    }
    gl.linkProgram(made);
    if (!gl.getProgramParameter(made, gl.LINK_STATUS)) {
      const reasons = (gl.getAttachedShaders(made) ?? []).map((shader) => gl.getShaderInfoLog(shader));
      console.warn("The start page picture could not be made.", gl.getProgramInfoLog(made), ...reasons);
      return null;
    }
    const places = new Map<string, WebGLUniformLocation | null>();
    const place = (name: string) => {
      if (!places.has(name)) places.set(name, gl.getUniformLocation(made, name));
      return places.get(name) ?? null;
    };
    return { made, place };
  };
  const wave = program(WAVE_VERTEX, WAVE_FRAGMENT);
  const mark = program(MARK_VERTEX, MARK_FRAGMENT);
  const glass = program(GLASS_VERTEX, GLASS_FRAGMENT);
  if (!wave || !mark || !glass) return null;
  type Program = typeof wave;

  const shape = (data: Float32Array, sizes: readonly number[]) => {
    const array = gl.createVertexArray();
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    const stride = sizes.reduce((sum, size) => sum + size, 0);
    let offset = 0;
    for (const [index, size] of sizes.entries()) {
      gl.enableVertexAttribArray(index);
      gl.vertexAttribPointer(index, size, gl.FLOAT, false, stride * 4, offset * 4);
      offset += size;
    }
    return { array, count: data.length / stride };
  };

  const grid = new Float32Array(ROWS * COLUMNS * 2);
  for (let row = 0; row < ROWS; row += 1) {
    for (let column = 0; column < COLUMNS; column += 1) {
      const first = (row * COLUMNS + column) * 2;
      grid[first] = (column / (COLUMNS - 1)) * 2 - 1;
      grid[first + 1] = row;
    }
  }
  const field = shape(grid, [2]);
  // The net between the points. It belongs to the same array.
  const net = new Uint16Array((ROWS * (COLUMNS - 1) + (ROWS - 1) * COLUMNS) * 2);
  let end = 0;
  for (let row = 0; row < ROWS; row += 1) {
    for (let column = 0; column < COLUMNS; column += 1) {
      const here = row * COLUMNS + column;
      if (column + 1 < COLUMNS) {
        net[end++] = here;
        net[end++] = here + 1;
      }
      if (row + 1 < ROWS) {
        net[end++] = here;
        net[end++] = here + COLUMNS;
      }
    }
  }
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, net, gl.STATIC_DRAW);
  const square = shape(new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), [2]);
  gl.bindVertexArray(null);

  const waves = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, waves);
  for (const [name, value] of [
    [gl.TEXTURE_MIN_FILTER, gl.LINEAR],
    [gl.TEXTURE_MAG_FILTER, gl.LINEAR],
    [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE],
    [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
  ] as const) {
    gl.texParameteri(gl.TEXTURE_2D, name, value);
  }
  const under = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, under);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, waves, 0);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  let wavesWide = 1;
  let wavesHigh = 1;
  /** Follows the pointer with a little delay, as water would. */
  const touch = { x: 0, y: 0, strength: 0 };

  let size = { width: 1, height: 1 };
  let centre: readonly [number, number] = [0, 0];
  let text: readonly [number, number, number, number] = [0, 0, 1, 1];
  let markSize = 1;
  let colours: StageLook = { accent: [0.17, 0.37, 0.56], fold: [0.11, 0.25, 0.38], dark: false };

  const use = ({ made, place }: Program, seconds: number) => {
    gl.useProgram(made);
    gl.uniform2f(place("uCentre"), centre[0], centre[1]);
    gl.uniform1f(place("uAspect"), size.width / size.height);
    gl.uniform1f(place("uTime"), seconds);
    gl.uniform1f(place("uHeight"), wavesHigh);
    gl.uniform3f(place("uAccent"), ...colours.accent);
    gl.uniform1f(place("uDark"), colours.dark ? 1 : 0);
    gl.uniform4f(place("uText"), ...text);
  };

  return {
    look: (next) => {
      colours = next;
    },
    resize: (width, height, scale, layout) => {
      size = { width, height };
      wavesWide = Math.max(1, Math.round(width * WAVE_SCALE));
      wavesHigh = Math.max(1, Math.round(height * WAVE_SCALE));
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, wavesWide, wavesHigh, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      canvas.width = Math.max(1, Math.round(width * scale));
      canvas.height = Math.max(1, Math.round(height * scale));
      const { mark: box, text: words } = layout;
      centre = [((box.x + box.width / 2) / width) * 2 - 1, 1 - ((box.y + box.height / 2) / height) * 2];
      markSize = (2 * box.height * MARK_AT) / (FOCAL * height);
      text = [words.x + words.width / 2, height - words.y - words.height / 2, words.width / 2, words.height / 2].map(
        (value) => value * WAVE_SCALE,
      ) as unknown as typeof text;
    },
    draw: (seconds, pointer, unfolding) => {
      // Where the pointer meets the water. Above the horizon it meets none.
      const drop = pointer ? centre[1] - pointer.y : 0;
      const away = drop > 0 ? (ABOVE * FOCAL) / drop : Number.POSITIVE_INFINITY;
      if (pointer && away < 11) {
        const y = Math.max(1, away);
        const x = ((pointer.x - centre[0]) * (size.width / size.height) * y) / FOCAL;
        // It starts where the pointer comes in, and does not slide there from the last place.
        const follow = touch.strength < 0.02 ? 1 : 0.045;
        touch.x += (x - touch.x) * follow;
        touch.y += (y - touch.y) * follow;
        touch.strength += (1 - touch.strength) * 0.025;
      } else touch.strength *= 0.97;

      gl.clearColor(0, 0, 0, 0);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);

      gl.bindFramebuffer(gl.FRAMEBUFFER, under);
      gl.viewport(0, 0, wavesWide, wavesHigh);
      gl.clear(gl.COLOR_BUFFER_BIT);
      use(wave, seconds);
      gl.uniform3f(wave.place("uTouch"), touch.x, touch.y, touch.strength);
      gl.bindVertexArray(field.array);
      gl.uniform1f(wave.place("uPoints"), 0);
      gl.uniform1f(wave.place("uStrength"), colours.dark ? 0.15 : 0.13);
      gl.drawElements(gl.LINES, net.length, gl.UNSIGNED_SHORT, 0);
      gl.uniform1f(wave.place("uPoints"), 1);
      gl.uniform1f(wave.place("uStrength"), colours.dark ? 0.55 : 0.58);
      gl.drawArrays(gl.POINTS, 0, field.count);

      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clear(gl.COLOR_BUFFER_BIT);
      use(glass, seconds);
      gl.uniform2f(glass.place("uStep"), 1 / size.width, 1 / size.height);
      gl.bindVertexArray(square.array);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, square.count);

      if (unfolding < 0) return;
      const shown = 1 - (1 - Math.min(1, unfolding / CLOSED)) ** 3;
      use(mark, seconds);
      gl.uniform1f(mark.place("uOpen"), openness(unfolding));
      gl.uniform1f(mark.place("uShown"), shown);
      gl.uniform1f(mark.place("uSize"), markSize);
      gl.uniform3f(mark.place("uFold"), ...colours.fold);
      gl.bindVertexArray(square.array);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, square.count);
      gl.bindVertexArray(null);
    },
    // Gives back everything at once.
    dispose: () => gl.getExtension("WEBGL_lose_context")?.loseContext(),
  };
}
