"""Turns the shapes into small meshes for the app: python3 build.py (needs numpy).

Writes ../src/art/models/<family>.bin. Per vertex 8 numbers of 16 bits: position (x, y, z), how open the
spot is to the light, normal (x, y, z), 0. Then the triangles. The table at the front says where
each mesh starts. Details such as vents, the seam and the metal parts are drawn by the shader, so
the meshes only need the big smooth forms.
"""
import json
import struct
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np

import shapes
from shapes import length

SCALE = 3.0  # No coordinate is larger.
OUT = Path(__file__).parent.parent / "src/art/models"


def gradient(f, p, e=0.004):
    axes = np.eye(3) * e
    g = np.stack([f(p + a) - f(p - a) for a in axes], -1)
    return g / np.maximum(length(g)[..., None], 1e-9)


def surface_nets(f, lo, hi, h):
    """One vertex per grid cell that the surface crosses, moved onto the surface afterwards."""
    lo, hi = np.asarray(lo, float), np.asarray(hi, float)
    n = np.ceil((hi - lo) / h).astype(int) + 1
    grid = np.stack(np.meshgrid(*[lo[i] + h * np.arange(n[i]) for i in range(3)], indexing="ij"), -1)
    d = f(grid)
    corners = [(i, j, k) for i in (0, 1) for j in (0, 1) for k in (0, 1)]
    cut = lambda c: tuple(slice(o, n[a] - 1 + o) for a, o in enumerate(c))
    inside = np.stack([d[cut(c)] < 0 for c in corners])
    active = inside.any(0) & ~inside.all(0)
    index = -np.ones(active.shape, int)
    index[active] = np.arange(active.sum())
    total, weight = np.zeros((active.sum(), 3)), np.zeros(active.sum())
    values = {c: d[cut(c)][active] for c in corners}
    for c in corners:
        for axis in range(3):
            if c[axis]:
                continue
            e = tuple(1 if a == axis else o for a, o in enumerate(c))
            v0, v1 = values[c], values[e]
            crosses = (v0 < 0) != (v1 < 0)
            t = np.where(crosses, v0 / np.where(crosses, v0 - v1, 1), 0)
            q = np.asarray(c, float) + np.eye(3)[axis] * t[:, None]
            total += q * crosses[:, None]
            weight += crosses
    p = lo + h * (np.argwhere(active) + total / weight[:, None])
    faces = []
    for axis in range(3):
        u, v = (axis + 1) % 3, (axis + 2) % 3
        sl0 = [slice(1, n[a] - 1) for a in range(3)]
        sl0[axis] = slice(0, n[axis] - 1)
        sl1 = list(sl0)
        sl1[axis] = slice(1, n[axis])
        s0, s1 = d[tuple(sl0)] < 0, d[tuple(sl1)] < 0
        at = np.argwhere(s0 != s1)
        flip = s1[tuple(at.T)]
        base = at + 1
        base[:, axis] -= 1
        du, dv = np.eye(3, dtype=int)[u], np.eye(3, dtype=int)[v]
        quad = np.stack([index[tuple((base - a * du - b * dv).T)] for a, b in ((0, 0), (1, 0), (1, 1), (0, 1))], 1)
        quad[flip] = quad[flip][:, ::-1]
        faces += [quad[:, [0, 1, 2]], quad[:, [0, 2, 3]]]
    for _ in range(4):
        p = p - gradient(f, p) * f(p)[:, None]
    return p, np.concatenate(faces)


def directions(n):
    """Evenly spread over a half sphere, more of them near its axis (cosine weighted)."""
    i = np.arange(n) + 0.5
    r, a = np.sqrt(i / n), np.pi * (1 + 5**0.5) * i
    return np.stack([r * np.cos(a), r * np.sin(a), np.sqrt(1 - r * r)], -1)


def _open_part(args):
    family, name, p, n, far = args
    f = occluder(shapes.FAMILIES[family], name)
    dirs = directions(72 if name == "bud" else 160)
    side = np.where(np.abs(n[:, :1]) > 0.8, [[0.0, 1, 0]], [[1.0, 0, 0]])
    u = np.cross(side, n)
    u /= length(u)[:, None]
    w = np.cross(n, u)
    total = np.zeros(len(p))
    for d in dirs:
        ray = d[0] * u + d[1] * w + d[2] * n
        t = np.full(len(p), 0.03)
        near = np.ones(len(p))
        for _ in range(12):
            s = f(p + n * 0.01 + ray * t[:, None])
            near = np.minimum(near, np.clip(s / (0.10 * t + 0.012), 0, 1))
            t = np.minimum(t + np.maximum(s, 0.03), far)
        total += near
    return total / len(dirs)


def openness(family, name, p, n, far=1.6):
    parts = [(family, name, a, b, far) for a, b in zip(np.array_split(p, 16), np.array_split(n, 16))]
    with ProcessPoolExecutor(4) as pool:
        return np.concatenate(list(pool.map(_open_part, parts)))


# ---------------------------------------------------------------- the inside of the case


# Two holes in a flat plate, for the heads of the earbuds: a crisp edge, steep walls and a floor. Per hole:
# where its middle is, half its width and depth, how square it is, how deep, how round at the floor.
PLATE = 0.05  # The plate lies this much below the shell's edge.
EDGE = 0.022  # How round the edge of a hole is.
MIDDLE = 0.004  # So much the two halves overlap.
SLOPE = 0.05  # The walls lean a little, as a mould needs it.


def smoothstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def to_shell(f, x, z):
    """From a spot on the plate to the shell's outside, at the seam."""
    return -shapes.case(np.stack([x, np.full_like(x, f["seam"]), z], -1), f["case"])


def reach(c, hole, inside):
    """How far from the middle of a hole in direction `c`, while `inside` holds."""
    lo, hi = np.zeros(len(c)), np.full(len(c), 2.5)
    for _ in range(40):
        r = (lo + hi) / 2
        ok = inside(hole["at"] + r * c[:, 0], r * c[:, 1])
        lo, hi = np.where(ok, r, lo), np.where(ok, hi, r)
    return lo


def half_sheet(f, hole, sign, n_around, n_plate=9):
    """The plate for x > 0 with its hole. Rings around the hole, from the outside to its middle."""
    def plate(x, z):
        """Its depth: the shell's own edge stands around it."""
        return PLATE * smoothstep(0.045, 0.075, to_shell(f, x, z))

    a = np.arange(n_around) / n_around * 2 * np.pi
    # Along the middle line the shell's edge and the step to the plate are crossed, not followed: more
    # rays there, and one exactly into the corner.
    z = np.linspace(0, 1, 4001)
    corner = z[to_shell(f, np.full_like(z, -MIDDLE), z) > 0][-1]
    near = np.pi - np.arctan2(corner - np.array([-0.02, 0, 0.02, 0.040, 0.048, 0.054, 0.060, 0.066, 0.072, 0.080, 0.1, 0.15]), hole["at"] + MIDDLE)
    a = np.unique(np.concatenate([a, near, 2 * np.pi - near]))
    n_around = len(a)
    d = np.stack([np.cos(a), np.sin(a)], -1)
    n = hole["power"]
    rim = (np.abs(d[:, 0] / hole["wide"]) ** n + np.abs(d[:, 1] / hole["deep"]) ** n) ** (-1 / n)
    # A hair past the shell's edge and past the middle line, or the background shines through.
    end = 1.002 * np.minimum(reach(d, hole, lambda x, z: to_shell(f, x, z) > 0), reach(d, hole, lambda x, z: x > -MIDDLE))
    # The hole's profile: how far in from its edge, and how deep.
    q = np.linspace(0, np.pi / 2, 6)
    lip = [(EDGE * np.sin(t), EDGE * (1 - np.cos(t))) for t in q]
    deep, r = hole["depth"], hole["floor"]
    wall = [(EDGE + SLOPE * t, EDGE + (deep - r - EDGE) * t) for t in np.linspace(0, 1, 7)[1:]]
    foot = [(EDGE + SLOPE + r * (1 - np.cos(t)), deep - r + r * np.sin(t)) for t in np.linspace(0, np.pi / 2, 8)[1:]]
    profile = np.array(lip + wall + foot)
    floor = np.linspace(0, 1, 6)[1:]
    # Over the plate, dense where the step to the shell's edge is.
    k = np.linspace(0, 1, n_plate + 8) ** 1.8
    out = end[:, None] + (rim - end)[:, None] * k[None, :-1]
    into = rim[:, None] - profile[None, :, 0]
    last = into[:, -1:]
    R = np.concatenate([out, into, last * (1 - floor[None])], 1)
    x, z = hole["at"] + R * d[:, :1], R * d[:, 1:]
    y = np.concatenate([plate(x[:, : out.shape[1]], z[:, : out.shape[1]]), np.tile(PLATE + profile[:, 1], (n_around, 1)), np.full((n_around, len(floor)), PLATE + deep)], 1)
    p = np.stack([x, y, z], -1)
    # Normals of the surface: across the rings, and around them.
    ring = np.roll(p, -1, 0) - np.roll(p, 1, 0)
    ring[:, -1] = ring[:, -2]
    along = np.gradient(p, axis=1)
    normal = np.cross(ring, along)
    normal /= np.maximum(length(normal)[..., None], 1e-12)
    normal *= np.where(normal[..., 1:2] > 0, -1, 1)
    normal[:, -1] = [0, -1, 0]
    # The plate's own, or its corners would show. Where a hole begins it is flat.
    px, pz, e = x[:, : out.shape[1]], z[:, : out.shape[1]], 1e-3
    lean = np.stack([(plate(px + e, pz) - plate(px - e, pz)) / (2 * e), np.full_like(px, -1.0), (plate(px, pz + e) - plate(px, pz - e)) / (2 * e)], -1)
    normal[:, : out.shape[1]] = lean / length(lean)[..., None]
    normal[:, out.shape[1]] = [0, -1, 0]
    p[..., 1], normal[..., 1] = f["seam"] + sign * p[..., 1], sign * normal[..., 1]
    return p, normal


def holes(f, hole, sign, n_around):
    """A sheet across the opening. `sign` +1: hollow upwards, seen from below (the lid)."""
    p, n = half_sheet(f, hole, sign, n_around)
    n_around, rings = p.shape[:2]
    i, j = np.meshgrid(np.arange(n_around), np.arange(rings - 1), indexing="ij")
    a, b = i * rings + j, ((i + 1) % n_around) * rings + j
    tri = np.concatenate([np.stack([a, b, a + 1], -1).reshape(-1, 3), np.stack([b, b + 1, a + 1], -1).reshape(-1, 3)])
    p, n = p.reshape(-1, 3), n.reshape(-1, 3)
    assert (shapes.case(p, f["case"]) < 0.004).all(), "a hole sticks out of the shell"
    mirror = np.array([-1, 1, 1])
    p, n, tri = np.concatenate([p, p * mirror]), np.concatenate([n, n * mirror]), np.concatenate([tri, tri + len(p)])
    side = np.cross(p[tri[:, 1]] - p[tri[:, 0]], p[tri[:, 2]] - p[tri[:, 0]])
    tri = tri[length(side) > 1e-12]
    side = np.cross(p[tri[:, 1]] - p[tri[:, 0]], p[tri[:, 2]] - p[tri[:, 0]])
    wrong = (side * n[tri].mean(1)).sum(-1) < 0
    tri[wrong] = tri[wrong][:, ::-1]
    return p, n, tri


def air(p, f, hole, sign):
    """Distance from a point in the open air to the walls, for the shading. Never too large."""
    x, z = np.abs(p[..., 0]) - hole["at"], p[..., 2]
    up = sign * (p[..., 1] - f["seam"])
    n = hole["power"]
    k = (np.abs(x / hole["wide"]) ** n + np.abs(z / hole["deep"]) ** n) ** (1 / n)
    in_hole = np.minimum((1 - k) * min(hole["wide"], hole["deep"]), PLATE + hole["depth"] - up)
    in_front = np.minimum(PLATE - up, to_shell(f, p[..., 0], z) - 0.045)
    return np.where(up < 0, 1.0, np.maximum(in_hole, in_front))


def occluder(f, name):
    if name == "bud":
        return lambda p: shapes.bud(p, f["bud"])
    return lambda p: air(p, f, f[name], 1 if name == "lid" else -1)


def on_surface(f, p, toward):
    """Moves a point along `toward` onto the surface."""
    p, d = np.asarray(p, float), np.asarray(toward, float)
    for _ in range(80):
        p = p + d * f(p[None])[0]
    return p.round(4).tolist()


def details(family):
    """Where the shader draws the small things on the left earbud: two vents, each a line and its width."""
    b, down = family["bud"], np.array([0, -1.0, 0])
    f = lambda p: shapes.bud_body(p, b)
    if b["kind"] == "open":
        # The opening for the sound, on the side of the nose, and a slim one on top.
        toward = np.array([-0.50, 0.04, -0.86])
        at = np.asarray(b["nose"]) + [0, b["longer"], 0]
        spot = lambda x, y: on_surface(f, at + np.array([x, y, 0]) - 1.6 * toward, toward)
        low, wide = [spot(0.030, 0.075), spot(0.030, -0.075)], [0.150, 0.045]
        top = [on_surface(f, (x, 2.6 + b["longer"], z), down) for x, z in ((-0.02, 0.56), (0.14, 0.50))]
        return dict(tip=[0, 0, 0], tip_frame=np.eye(3).flatten().tolist(), tip_size=[1, 1], low_vent=low, top_vent=top, vents=wide)
    u, v, w = shapes.frame(b["tip_axis"])

    def beside_tip(angle, behind):
        """On the head, just behind the tip; 0 degrees is towards the other earbud."""
        a = np.radians(angle)
        out = np.cos(a) * u + np.sin(a) * v
        middle = np.asarray(b["tip"]) - (b["tip_len"] + behind) * w
        return on_surface(f, middle + 0.9 * out, -out)

    top = [on_surface(f, (0.05, 2.6, 0.72), down), on_surface(f, (0.19, 2.6, 0.66), down)]
    return dict(
        tip=list(b["tip"]),
        tip_frame=shapes.frame(b["tip_axis"]).round(5).flatten().tolist(),
        tip_size=[b["tip_r"], b["tip_len"]],
        low_vent=[beside_tip(-12, 0.07), beside_tip(-48, 0.07)],
        top_vent=top,
        vents=[0.074, 0.052],
    )


def build(name):
    f = shapes.FAMILIES[name]
    parts = {}
    shell = lambda p: shapes.case(p, f["case"])
    end = np.array([f["case"][k] for k in "whd"]) + 0.15
    p, tri = surface_nets(shell, -end, end, 0.085)
    parts["shell"] = p, gradient(shell, p), np.ones(len(p)), tri
    b = f["bud"]
    for part, shape, h in (("body", shapes.bud_body, 0.042), ("tip", shapes.bud_tip, 0.030)):
        if part == "tip" and not b["tip"]:
            continue
        g = lambda p: shape(p, b)
        p, tri = surface_nets(g, (-0.95, -0.12, -0.52), (1.0, 2.3 + b["longer"], 1.75), h)
        n = gradient(g, p)
        parts[part] = p, n, openness(name, "bud", p, n), tri
    for part, sign, around in (("lid", 1, 96), ("base", -1, 72)):
        p, n, tri = holes(f, f[part], sign, around)
        parts[part] = p, n, openness(name, part, p, n), tri

    blob, table = b"", []
    for part, (p, n, light, tri) in parts.items():
        v = np.zeros((len(p), 8), "<i2")
        assert np.abs(p).max() < SCALE and len(p) < 65536
        v[:, :3] = np.round(p / SCALE * 32767)
        v[:, 3] = np.round(light.clip(0, 1) * 32767)
        v[:, 4:7] = np.round(n * 32767)
        table.append(dict(name=part, vertices=len(p), triangles=len(tri)))
        blob += v.tobytes() + tri.astype("<u2").tobytes()
        blob += b"\0" * (-len(blob) % 4)
        print(f"{name:6} {part:6}{len(p):6} vertices {len(tri):6} triangles, light {light.min():.2f} to {light.max():.2f}")
    c = f["case"]
    box = dict(seam=f["seam"], hinge=[f["seam"] + 0.04, 0.057 - c["d"]], front=f["front"], back=f["back"], loop=f["loop"])
    head = dict(scale=SCALE, size=f["size"], meshes=table, case=box, bud=dict(kind=["pro", "open", "round"].index(b["kind"]), longer=b["longer"], **details(f)))
    head = json.dumps(head).encode()
    head += b" " * (-len(head) % 4)
    OUT.mkdir(exist_ok=True)
    (OUT / f"{name}.bin").write_bytes(struct.pack("<I", len(head)) + head + blob)
    print(name, 4 + len(head) + len(blob), "bytes")


if __name__ == "__main__":
    for name in sys.argv[1:] or shapes.FAMILIES:
        build(name)
