/** Draws the case and the earbuds with plain WebGL 2. Knows nothing about the app. */
import type { Shape } from "../state";
import pro from "./models/pro.bin?url";
import round from "./models/round.bin?url";
import short from "./models/short.bin?url";
import tall from "./models/tall.bin?url";
import { BUD, CASE, VERTEX } from "./shaders";

const FILES: Record<Shape, string> = { pro, short, tall, round };

type Program = { program: WebGLProgram; at: (name: string) => WebGLUniformLocation | null };
type Mesh = { array: WebGLVertexArrayObject; count: number };
/** Written by models/build.py. */
interface Table {
  scale: number;
  /** On the card, next to the others. */
  size: number;
  meshes: { name: string; vertices: number; triangles: number }[];
  case: { seam: number; hinge: [number, number]; front: number[]; back: number[]; loop: number };
  bud: { kind: number; longer: number } & Record<"tip" | "tip_frame" | "tip_size" | "vents", number[]> & Record<"low_vent" | "top_vent", number[][]>;
}
type Family = Table & { parts: Record<string, Mesh> };

/** All angles in radians, all places in points from the canvas' top left. */
export interface Pose {
  turn: number;
  tilt: number;
  /** 0 closed, 1 open. */
  lid: number;
  /** Middle of the pair, bottom of the stems. `gap` is the distance between the two stems. */
  pair: { x: number; y: number; gap: number; size: number; left: number; right: number };
  /** The case's middle, with the lid closed. */
  case: { x: number; y: number; size: number; alpha: number };
  led: { color: [number, number, number]; glow: number };
}

const OPENING = 1.83; // 105 degrees
/** Half the bud's depth lies in front of its stem. The pair turns around its middle. */
const PAIR_Z = -0.204;

export interface Stage {
  canvas: HTMLCanvasElement;
  /** Another kind of earbuds and case from the next drawing on. */
  wear(shape: Shape): Promise<void>;
  resize(width: number, height: number, ratio: number): void;
  draw(p: Pose): void;
  /** Waits until everything drawn so far is really drawn. */
  finish(): void;
  /** The graphics chip that draws. */
  by: string;
}

export async function createStage(font: string, shape: Shape = "pro"): Promise<Stage> {
  const canvas = document.createElement("canvas");
  const gl = canvas.getContext("webgl2", {
    alpha: true,
    antialias: true,
    premultipliedAlpha: true,
    powerPreference: "low-power",
    stencil: false,
    // The desktop's window manager shows the last picture for as long as nothing moves.
    preserveDrawingBuffer: false,
  });
  if (!gl) throw new Error("no WebGL 2");

  const load = async (shape: Shape): Promise<Family> => {
    const data = await (await fetch(FILES[shape])).arrayBuffer();
    const head = new DataView(data).getUint32(0, true);
    const table = JSON.parse(new TextDecoder().decode(new Uint8Array(data, 4, head))) as Table;
    const parts: Record<string, Mesh> = {};
    let offset = 4 + head;
    for (const m of table.meshes) {
      const array = gl.createVertexArray()!;
      gl.bindVertexArray(array);
      gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
      gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(data, offset, m.vertices * 16), gl.STATIC_DRAW);
      offset += m.vertices * 16;
      for (const i of [0, 1]) {
        gl.enableVertexAttribArray(i);
        gl.vertexAttribPointer(i, 4, gl.SHORT, true, 16, i * 8);
    }
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array(data, offset, m.triangles * 6), gl.STATIC_DRAW);
      offset += m.triangles * 6;
      offset += -(offset - 4 - head) & 3;
      parts[m.name] = { array, count: m.triangles * 3 };
    }
    return { ...table, parts };
  };

  const compile = (fragment: string): Program => {
    const program = gl.createProgram();
    for (const [kind, text] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, fragment]] as const) {
      const shader = gl.createShader(kind)!;
      gl.shaderSource(shader, text);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? "shader");
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? "link");
    const known = new Map<string, WebGLUniformLocation | null>();
    return {
      program,
      at: (name) => {
        if (!known.has(name)) known.set(name, gl.getUniformLocation(program, name));
        return known.get(name)!;
      },
    };
  };
  const forCase = compile(CASE);
  const forBud = compile(BUD);

  const letter = (text: string) => {
    const c = new OffscreenCanvas(64, 64);
    const ctx = c.getContext("2d")!;
    ctx.font = `400 46px ${font}`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(text, 32, 34);
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, c);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return t;
  };
  const letters = { left: letter("L"), right: letter("R") };

  const known: Partial<Record<Shape, Family>> = {};
  let now: Family;
  let wanted = shape;
  const wear = async (shape: Shape) => {
    wanted = shape;
    const family = (known[shape] ??= await load(shape));
    // Meanwhile it can be yet another one.
    if (wanted !== shape) return;
    now = family;
    const [d, c] = [family.bud, family.case];
    gl.useProgram(forBud.program);
    gl.uniform1i(forBud.at("u_kind"), d.kind);
    gl.uniform1f(forBud.at("u_longer"), d.longer);
    gl.uniform3fv(forBud.at("u_tip"), d.tip);
    // Stored row by row, and WebGL reads column by column.
    gl.uniformMatrix3fv(forBud.at("u_tip_frame"), true, d.tip_frame);
    gl.uniform2fv(forBud.at("u_tip_size"), d.tip_size);
    gl.uniform2fv(forBud.at("u_vents"), d.vents);
    for (const [name, at] of [["u_low", d.low_vent], ["u_top", d.top_vent]] as const) {
      gl.uniform3fv(forBud.at(`${name}_a`), at[0]!);
      gl.uniform3fv(forBud.at(`${name}_b`), at[1]!);
    }
    gl.useProgram(forCase.program);
    gl.uniform1f(forCase.at("u_seam_at"), c.seam);
    gl.uniform4fv(forCase.at("u_front"), c.front);
    gl.uniform3fv(forCase.at("u_back"), c.back);
    gl.uniform1i(forCase.at("u_loop"), c.loop);
    for (const p of [forCase, forBud]) {
      gl.useProgram(p.program);
      gl.uniform1f(p.at("u_scale"), family.scale);
    }
  };
  await wear(shape);
  gl.enable(gl.DEPTH_TEST);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);

  let [w, h] = [1, 1];
  const show = (m: string) => {
    const part = now.parts[m];
    if (!part) return;
    gl.bindVertexArray(part.array);
    gl.drawElements(gl.TRIANGLES, part.count, gl.UNSIGNED_SHORT, 0);
  };
  /** Puts the origin of the object at x, y; `size` is points per unit. */
  const place = (p: Program, x: number, y: number, size: number, pose: Pose) => {
    size *= now.size;
    gl.useProgram(p.program);
    gl.uniform4f(p.at("u_view"), (2 * size) / w, (2 * size) / h, (2 * x) / w - 1, 1 - (2 * y) / h);
    gl.uniform2f(p.at("u_turn"), Math.cos(pose.turn), Math.sin(pose.turn));
    gl.uniform2f(p.at("u_tilt"), Math.cos(pose.tilt), Math.sin(pose.tilt));
    gl.uniform4f(p.at("u_lid"), 1, 0, 0, 0);
    gl.uniform4f(p.at("u_mirror"), 1, 0, 0, 0);
  };

  return {
    canvas,
    wear,
    finish() {
      gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
    },
    by: String(gl.getParameter(gl.getExtension("WEBGL_debug_renderer_info")?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER)),
    resize(width, height, ratio) {
      [w, h] = [width, height];
      canvas.width = Math.round(w * ratio);
      canvas.height = Math.round(h * ratio);
      gl.viewport(0, 0, canvas.width, canvas.height);
    },
    draw(pose) {
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.disable(gl.BLEND);

      const c = pose.case;
      if (c.alpha > 0) {
        place(forCase, c.x, c.y, c.size, pose);
        gl.uniform1f(forCase.at("u_seam"), 1 - Math.min(1, pose.lid * 8));
        gl.uniform4f(forCase.at("u_led"), ...pose.led.color, pose.led.glow);
        const part = forCase.at("u_part");
        gl.uniform1i(part, 0);
        show("shell");
        const open = pose.lid > 0.001;
        if (open) {
          gl.uniform1i(part, 2);
          show("base");
          const a = -pose.lid * OPENING;
          gl.uniform4f(forCase.at("u_lid"), Math.cos(a), Math.sin(a), ...now.case.hinge);
          show("lid");
        }
        gl.uniform1i(part, 1);
        show("shell");
      }

      const p = pose.pair;
      place(forBud, p.x, p.y, p.size, pose);
      for (const side of ["left", "right"] as const) {
        const alpha = p[side];
        if (alpha <= 0) continue;
        const sign = side === "left" ? 1 : -1;
        if (alpha < 1) {
          gl.enable(gl.BLEND);
          // Only the front of a fading earbud may show.
          gl.colorMask(false, false, false, false);
        }
        gl.frontFace(sign === 1 ? gl.CCW : gl.CW);
        gl.uniform4f(forBud.at("u_mirror"), sign, (-sign * p.gap) / 2 / (p.size * now.size), 0, PAIR_Z);
        gl.uniform1f(forBud.at("u_alpha"), alpha);
        gl.uniform1f(forBud.at("u_mark"), now.bud.kind === 2 ? 0 : 1);
        gl.uniform1f(forBud.at("u_flip"), sign);
        gl.bindTexture(gl.TEXTURE_2D, letters[side]);
        const both = () => {
          gl.uniform1i(forBud.at("u_part"), 0);
          show("body");
          gl.uniform1i(forBud.at("u_part"), 1);
          show("tip");
        };
        if (alpha < 1) {
          both();
          gl.colorMask(true, true, true, true);
          gl.depthFunc(gl.EQUAL);
        }
        both();
        gl.depthFunc(gl.LESS);
        gl.disable(gl.BLEND);
      }
      gl.frontFace(gl.CCW);
    },
  };
}
