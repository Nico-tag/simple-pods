/**
 * How the case and the earbuds look.
 *
 * The camera is at eye level with a very long lens, and the light belongs to the camera. So the
 * colour of a spot depends only on where its surface faces: `n` below is that direction as the
 * viewer sees it, x to the right, y up. The numbers were tuned against a recording of the iPhone.
 */
export const VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec4 a_place; // position, light
layout(location = 1) in vec4 a_normal;
uniform float u_scale;    // of the stored numbers
uniform vec4 u_mirror;    // x: -1 for the right earbud, yzw: offset of the part
uniform vec2 u_turn;      // cos, sin
uniform vec4 u_lid;       // cos, sin of the opening; y and z of the hinge
uniform vec2 u_tilt;      // cos, sin
uniform vec4 u_view;      // units to clip space: scale x, y, offset x, y
// Light at the outline: only values from inside the triangle.
out vec3 v_pos;
centroid out vec3 v_normal;
centroid out vec3 v_facing;
centroid out float v_light;
void main() {
  vec3 p = a_place.xyz * u_scale, n = a_normal.xyz;
  v_pos = p;
  v_facing = n;
  v_light = a_place.w;
  vec2 q = p.yz - u_lid.zw;
  p.yz = vec2(q.x * u_lid.x - q.y * u_lid.y, q.x * u_lid.y + q.y * u_lid.x) + u_lid.zw;
  n.yz = vec2(n.y * u_lid.x - n.z * u_lid.y, n.y * u_lid.y + n.z * u_lid.x);
  p = vec3(p.x * u_mirror.x, p.yz) + u_mirror.yzw;
  n.x *= u_mirror.x;
  p.xz = vec2(p.x * u_turn.x + p.z * u_turn.y, p.z * u_turn.x - p.x * u_turn.y);
  n.xz = vec2(n.x * u_turn.x + n.z * u_turn.y, n.z * u_turn.x - n.x * u_turn.y);
  p.yz = vec2(p.y * u_tilt.x - p.z * u_tilt.y, p.y * u_tilt.y + p.z * u_tilt.x);
  n.yz = vec2(n.y * u_tilt.x - n.z * u_tilt.y, n.y * u_tilt.y + n.z * u_tilt.x);
  v_normal = n;
  gl_Position = vec4(p.xy * u_view.xy + u_view.zw, -p.z * 0.15, 1.0);
}`;

const COMMON = `#version 300 es
precision highp float;
in vec3 v_pos;
centroid in vec3 v_normal;
centroid in vec3 v_facing;
centroid in float v_light;
out vec4 color;

/** 1 inside, 0 outside, with an edge of one pixel. \`d\` is a distance. */
float inside(float d) { return clamp(0.5 - d / max(fwidth(d), 1e-5), 0.0, 1.0); }
/** Inner faces only show through pinholes at the edges, where they must not stand out. */
vec3 closed(vec3 c) { return gl_FrontFacing ? c : vec3(0.885, 0.890, 0.902); }
float line(float d, float w) { return inside(abs(d) - w); }
float pill(vec2 p, vec2 half_size, float r) {
  vec2 q = abs(p) - half_size + r;
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
float segment(vec3 p, vec3 a, vec3 b) {
  vec3 ab = b - a;
  return length(p - a - ab * clamp(dot(p - a, ab) / dot(ab, ab), 0.0, 1.0));
}
/** A soft box: how much of it is seen in direction x, y. */
float box(vec2 n, vec4 edges, float inner, float outer, float ends) {
  float x = abs(n.x);
  return smoothstep(edges.x - inner, edges.x + inner, x) * (1.0 - smoothstep(edges.y - outer, edges.y + outer, x))
    * (1.0 - smoothstep(edges.z - ends, edges.z + ends, n.y)) * smoothstep(edges.w - ends, edges.w + ends, n.y);
}
`;

export const CASE = `${COMMON}
uniform int u_part;       // 0 base, 1 lid, 2 inside
uniform float u_seam;     // how visible the closed seam is
uniform vec4 u_led;       // colour, brightness
uniform float u_seam_at;  // where the lid begins
uniform vec4 u_front;     // the hollow for the thumb: y, half its width and height; y of the light
uniform vec3 u_back;      // the hinge: the same
uniform bool u_loop;      // for a strap

/** A soft box as a rounded window: x and y in from its middle, 0 to 1. */
float window(vec2 n, vec2 middle, vec2 half_size, float r, float inner, float outer) {
  vec2 q = vec2(abs(n.x), n.y) - middle;
  float d = pill(q, half_size, r);
  // Crisp towards the middle of the picture, soft towards the sides and the ends.
  float soft = mix(inner, outer, smoothstep(-0.6, 0.4, q.x / half_size.x));
  soft = mix(soft, 0.10, smoothstep(0.55, 1.0, abs(q.y) / half_size.y));
  return 1.0 - smoothstep(-soft, soft, d);
}

vec3 plastic(vec3 n) {
  float up = n.y;
  vec3 c = mix(vec3(0.897, 0.902, 0.913), vec3(0.945, 0.949, 0.955), smoothstep(0.24, 0.86, up));
  c = mix(c, vec3(0.910, 0.914, 0.921), smoothstep(-0.02, -0.42, up));
  c = mix(c, vec3(0.800, 0.811, 0.836), smoothstep(-0.60, -1.03, up));
  // Around the sides everything is a little lighter.
  c += vec3(0.040, 0.040, 0.038) * smoothstep(0.42, 0.75, abs(n.x)) * smoothstep(-0.80, 0.15, up);
  float wide = window(n.xy, vec2(0.395, -0.030), vec2(0.128, 0.405), 0.125, 0.022, 0.060);
  float thin = window(n.xy, vec2(0.775, 0.050), vec2(0.105, 0.300), 0.10, 0.055, 0.055);
  // Two lights in one: the lower half is weaker and warmer.
  c = mix(c, mix(vec3(0.950, 0.956, 0.963), vec3(0.976, 0.985, 0.995), smoothstep(-0.30, 0.05, up)), wide * 0.96);
  c += vec3(0.002, 0.008, 0.018) * thin;
  // The outline: grazing light gets lost.
  float edge = 1.0 - smoothstep(0.0, 0.30, n.z);
  return c * (1.0 - 0.115 * edge * edge);
}

/** Matt metal of the hinge: the same lights, blurred. */
vec3 satin(vec3 n) {
  vec3 c = mix(vec3(0.738, 0.750, 0.795), vec3(0.835, 0.845, 0.872), smoothstep(-0.25, 0.75, n.y));
  float side = abs(n.x);
  return mix(c, vec3(0.924, 0.930, 0.944), smoothstep(0.16, 0.36, side) * (1.0 - smoothstep(0.56, 0.82, side)));
}

void main() {
  vec3 p = v_pos;
  vec3 n = normalize(v_normal);
  if (u_part == 2) {
    // Inside the case: matt, lit from the front, dark where it is deep.
    float open = pow(v_light, 1.35);
    vec3 c = mix(vec3(0.835, 0.845, 0.868), vec3(0.965, 0.968, 0.974), smoothstep(-0.75, 1.0, n.y * 0.75 + n.z * 0.55));
    c *= mix(vec3(0.57, 0.585, 0.625), vec3(0.955, 0.957, 0.962), open);
    color = vec4(closed(c), 1.0);
    return;
  }
  // The shell is one piece; each pass keeps its half.
  if (u_part == 0 ? p.y > u_seam_at : p.y < u_seam_at) discard;

  // The front is not perfectly flat, and the lights are not infinitely far.
  vec3 m = normalize(n + vec3(p.x * 0.012, (p.y) * 0.030, 0.0));
  vec3 c = plastic(m);

  float seam = abs(p.y - u_seam_at);
  bool front = p.z > 0.0;
  if (front) {
    vec2 q = p.xy - vec2(0.0, u_front.x);
    float d = u_front.z > 0.0 ? pill(q, u_front.yz, u_front.z - 0.004) : 9.0 + p.x;
    float hollow = inside(d);
    float t = q.y / max(u_front.z, 0.01);
    vec3 floor_ = mix(vec3(0.925, 0.929, 0.940), vec3(0.838, 0.844, 0.862), smoothstep(-0.5, 0.95, t));
    floor_ += 0.030 * smoothstep(0.22, 0.45, abs(m.x));
    c = mix(c, floor_, hollow);
    c *= 1.0 - 0.030 * line(d, 0.006);

    float r = length(p.xy - vec2(0.0, u_front.w));
    c = mix(c, u_led.rgb, 0.42 * u_led.a * (1.0 - smoothstep(0.030, 0.088, r)));
    c = mix(c, u_led.rgb, u_led.a * (1.0 - smoothstep(0.026, 0.048, r)));
    c = mix(c, vec3(0.86, 0.87, 0.88), (1.0 - u_led.a) * (1.0 - smoothstep(0.018, 0.034, r)));
  }
  // The seam stops at the hinge.
  vec2 h = p.xy - vec2(0.0, u_back.x);
  float plate = front ? 1.0 : pill(h, u_back.yz, 0.085);
  float joint = u_back.y * 0.573;
  float on_plate = front ? 0.0 : inside(plate);
  c = mix(c, satin(normalize(m + vec3(0.0, h.y * 1.6, 0.0))), on_plate);
  float gap = line(seam, 0.0065);
  if (!front && abs(p.x) < joint) gap = 0.0;
  c *= 1.0 - vec3(0.125, 0.112, 0.098) * gap * u_seam;
  if (!front) {
    float step_ = p.y > u_seam_at && p.y < u_back.x + u_back.z ? line(abs(p.x) - joint, 0.006) : 0.0;
    c *= 1.0 - 0.13 * max(line(plate, 0.009), step_);
  }
  // The loop for a strap, on the right side: a metal plate with two holes.
  if (u_loop && p.x > 1.9) {
    float d = pill(p.yz, vec2(0.300, 0.148), 0.146);
    float on = inside(d);
    vec3 steel = mix(vec3(0.610, 0.625, 0.670), vec3(0.912, 0.918, 0.938), smoothstep(0.22, 0.70, abs(p.z) / 0.148 * 0.42 + abs(m.x) * 0.62 + 0.12 * p.y));
    vec2 hole = vec2(min(abs(p.y - 0.158), abs(p.y + 0.158)), p.z);
    float e = length(hole) - 0.110;
    float across = clamp(0.5 + (p.z + (p.y > 0.0 ? p.y - 0.158 : p.y + 0.158)) / 0.26, 0.0, 1.0);
    vec3 dark = mix(vec3(0.375, 0.390, 0.440), vec3(0.690, 0.705, 0.750), smoothstep(0.25, 0.95, across));
    steel = mix(steel, dark, inside(e));
    c = mix(c, steel, on);
    c *= 1.0 - 0.16 * line(d, 0.012);
  }
  color = vec4(closed(c), 1.0);
}`;

export const BUD = `${COMMON}
uniform int u_part;       // 0 body, 1 tip
uniform int u_kind;       // 0 with a tip and a stem, 1 without a tip, 2 without a stem
uniform float u_longer;   // the piece put into the stem
uniform vec2 u_vents;     // how wide
uniform float u_alpha;
uniform vec3 u_tip;       // where the silicone tip is, which way it points, how big it is
uniform mat3 u_tip_frame;
uniform vec2 u_tip_size;
uniform vec3 u_low_a, u_low_b, u_top_a, u_top_b;
uniform sampler2D u_letter;
uniform float u_mark;     // the letter's strength
uniform float u_flip;     // -1 on the mirrored earbud, or its letter would read backwards

vec3 dim(vec3 c, float open) {
  // Shadows are cool, never grey.
  return c * mix(vec3(0.58, 0.600, 0.655), vec3(1.0), open);
}

vec3 mesh(vec2 p, vec3 dark, vec3 light) {
  vec2 q = abs(fract(p * 42.0) - 0.5);
  float fine = clamp(1.0 - fwidth(p.x) * 60.0, 0.0, 1.0);
  return mix(dark, light, fine * smoothstep(0.30, 0.45, max(q.x, q.y)));
}

void main() {
  vec3 p = v_pos;
  vec3 n = normalize(v_normal);
  float open = v_light;
  vec3 c;
  if (u_part == 1) {
    vec3 q = u_tip_frame * (p - u_tip);
    float r = length(q.xy);
    c = mix(vec3(0.828, 0.838, 0.862), vec3(0.925, 0.930, 0.942), smoothstep(-0.55, 0.75, n.y));
    c = mix(c, vec3(0.735, 0.748, 0.785), smoothstep(-0.25, -0.95, n.y));
    c += 0.030 * smoothstep(0.55, 0.0, length(n.xy - vec2(0.05, 0.25)));
    c = dim(c, pow(smoothstep(0.02, 0.92, open), 1.15));
    float edge = 1.0 - smoothstep(0.0, 0.34, n.z);
    c *= 1.0 - 0.050 * edge * edge;
    // The seat behind the tip, and the grille deep inside it.
    float behind = smoothstep(-0.35, -0.80, (u_tip_frame * v_facing).z);
    c = mix(c, vec3(0.470, 0.488, 0.545), smoothstep(0.075, 0.035, q.z + u_tip_size.y) * behind * 0.92);
    float deep = u_tip_size.y - 0.205 - q.z;
    if (r < 0.2 && deep > 0.0) c = mesh(q.xy, vec3(0.330, 0.365, 0.415), vec3(0.44, 0.475, 0.525));
  } else {
    // As if the stem had the usual length.
    p.y = p.y > 0.5 + u_longer ? p.y - u_longer : min(p.y, 0.5 + 0.0001 * p.y);
    float up = n.y;
    c = mix(vec3(0.908, 0.918, 0.932), vec3(0.972, 0.978, 0.984), smoothstep(-0.10, 0.85, up));
    c = mix(c, vec3(0.565, 0.582, 0.628), smoothstep(-0.10, -1.05, up) * (0.25 + 0.75 * smoothstep(0.10, 0.30, p.y)));
    // The straight stem shows the lights as long bands at its sides.
    float band = box(n.xy, vec4(0.70, 0.93, 0.62, -0.42), 0.075, 0.04, 0.22);
    float straight = u_kind == 2 ? 0.0 : 1.0 - smoothstep(0.85, 1.35, p.y);
    c -= vec3(0.052, 0.051, 0.043) * straight;
    c += vec3(0.092, 0.087, 0.078) * band * straight;
    float middle = box(n.xy, vec4(-1.0, 0.24, 0.70, -0.20), 0.1, 0.16, 0.30);
    c += vec3(0.026, 0.023, 0.016) * middle * straight;
    c = dim(c, pow(smoothstep(0.0, 0.90, open), 1.35));
    float edge = 1.0 - smoothstep(0.0, 0.26, n.z);
    c *= 1.0 - 0.060 * edge * edge;

    vec3 black = vec3(0.062, 0.066, 0.074);
    float d;
    // In front, up and outside.
    if (u_kind == 0 && p.z > 0.6) {
      vec2 q = p.xy - vec2(-0.243, 1.822);
      q = vec2(q.x * 0.868 - q.y * 0.497, q.x * 0.497 + q.y * 0.868);
      d = pill(q, vec2(0.114, 0.082), 0.080);
      vec3 grille = mix(black, vec3(0.235, 0.247, 0.268), smoothstep(-0.10, 0.12, q.x + q.y));
      c = mix(c, grille, inside(d));
    } else if (u_kind == 0 && v_facing.z < 0.15 && p.y > 1.3) {
      // On the back, where the stem bends.
      vec2 q = p.xy - vec2(0.004, 1.700);
      d = pill(q, vec2(0.118, 0.246), 0.085);
      vec3 grille = mix(vec3(0.175, 0.185, 0.205), vec3(0.270, 0.280, 0.302), smoothstep(-0.25, 0.25, q.y));
      c = mix(c, mesh(p.xy, grille, grille * 1.30), inside(d));
    }
    vec3 low = u_kind == 1 ? mesh(v_pos.xy, vec3(0.150, 0.158, 0.175), vec3(0.250, 0.262, 0.285)) : black;
    d = segment(v_pos, u_low_a, u_low_b) - u_vents.x;
    c = mix(c, low, inside(d));
    d = segment(v_pos, u_top_a, u_top_b) - u_vents.y;
    c = mix(c, vec3(0.180, 0.188, 0.205), inside(d) * smoothstep(0.03, 0.10, n.z));

    if (u_kind != 2 && p.y < 1.05) {
      // The pressure sensor: a shallow pill on the side.
      if (u_longer == 0.0 && v_facing.x > 0.0) {
        d = pill(p.yz - vec2(0.675, 0.0), vec2(0.295, 0.077), 0.077);
        c = mix(c, c * mix(0.955, 1.020, smoothstep(-0.07, 0.07, p.z)), inside(d));
        c *= 1.0 - 0.060 * line(d, 0.007);
      }
      // The metal end of the stem.
      if (abs(v_facing.z) > 0.12) {
        d = pill(p.xy - vec2(0.0, 0.086), vec2(0.166, 0.043), 0.036);
        float s = p.x / 0.166;
        vec3 chrome = mix(vec3(0.300, 0.315, 0.355), vec3(0.840, 0.850, 0.880), smoothstep(-0.2, 0.9, abs(s + 0.25 * n.x) * 0.8 + (p.y - 0.080) * 6.0));
        c = mix(c, chrome, inside(d));
        if (p.z < 0.0) c = mix(c, black, inside(pill(p.xy - vec2(0.0, 0.080), vec2(0.070, 0.019), 0.018)));
      }
      if (p.z > 0.0) {
        vec2 t = (v_pos.xy - vec2(0.0, 0.452)) / 0.24 + 0.5;
        if (all(greaterThan(t, vec2(0.0))) && all(lessThan(t, vec2(1.0))))
          c *= 1.0 - 0.145 * u_mark * texture(u_letter, vec2(u_flip > 0.0 ? t.x : 1.0 - t.x, 1.0 - t.y)).a;
      }
    }
  }
  color = vec4(closed(c), 1.0) * u_alpha;
}`;
