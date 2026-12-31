"""The shapes of the case and the earbuds, as distance functions: negative inside, positive outside.

Our own geometry, four families of it. The proportions of "pro" were measured on the real product, those
of the others follow the outer sizes in the makers' data sheets; no picture was traced. Unit: 1 = 100 px
of a 3x phone screen, about 14 mm. x to the viewer's right, y up, z to the viewer. All functions take
arrays (..., 3).
"""
import numpy as np


def length(v):
    return np.sqrt((v * v).sum(-1))


def smooth_union(a, b, k):
    h = np.maximum(k - np.abs(a - b), 0) / k
    return np.minimum(a, b) - h * h * h * k / 6


def smooth_cut(a, b, k):
    """a without b."""
    return -smooth_union(-a, b, k)


def frame(axis, up=(0, 1, 0)):
    """Rows: two directions across, then the axis."""
    w = np.asarray(axis, float) / np.linalg.norm(axis)
    u = np.cross(up, w)
    u /= np.linalg.norm(u)
    return np.stack([u, np.cross(w, u), w])


# ---------------------------------------------------------------- case

CASE = dict(
    w=2.157,
    h=1.638,
    d=0.757,
    corner=1.195,
    flat=2.424,
    cross=1.978,
)


def case(p, c):
    """A rounded rectangle from the front, a stadium from the side."""
    r = c["d"]
    x, y, z = np.abs(p[..., 0]), np.abs(p[..., 1]), np.abs(p[..., 2])
    k = c["corner"] - r
    qx, qy = x - (c["w"] - r - k), y - (c["h"] - r - k)
    n = c["flat"]
    out = (np.maximum(qx, 0) ** n + np.maximum(qy, 0) ** n) ** (1 / n)
    d2 = out + np.minimum(np.maximum(qx, qy), 0) - k
    m = c["cross"]
    return np.where(d2 > 0, (np.maximum(d2, 0) ** m + z**m) ** (1 / m), z) - r


# ---------------------------------------------------------------- left earbud
# The stem's axis is x = z = 0 and it ends at y = 0. The right one is its mirror image.

BUD = dict(
    stem_w=0.221,
    stem_d=0.234,
    bend=(0.037, 1.545, -0.019),
    into=(-0.004, 1.691, 0.486),
    into_r=0.381,
    head=(0.075, 1.548, 0.800),
    head_axis=(0.500, -0.300, 0.420),
    head_r=0.527,
    head_len=0.702,
    taper=0.065,
    blend=0.187,
    tip=(0.390, 1.380, 1.245),
    tip_axis=(0.460, 0.010, 0.878),
    tip_r=0.436,
    tip_len=0.330,
    lean=24.0,
    spread=0.926,
)
STRAIGHT = 0.95  # The stem starts to bend here.


def egg(p, center, axis, across, along, taper):
    """An egg: an ellipsoid that is thicker behind its middle than in front."""
    q = (p - np.asarray(center)) @ frame(axis).T
    t = np.clip(q[..., 2] / along, -1.2, 1.2)
    w = across * (1 - taper * t)
    r = np.stack([w, w, np.full_like(w, along)], -1)
    k0, k1 = length(q / r), length(q / (r * r))
    return np.where(k1 > 1e-9, k0 * (k0 - 1) / np.maximum(k1, 1e-9), -across)


def shorter(p, b):
    """A longer stem is the same one with a piece put in."""
    y, more = p[..., 1], b["longer"]
    return np.stack([p[..., 0], np.where(y > 0.5 + more, y - more, np.minimum(y, 0.5)), p[..., 2]], -1)


def stem(p, b):
    """Straight up, then bending into the head, growing thicker."""
    q = p * np.array([1, 1, b["stem_w"] / b["stem_d"]])
    P = [np.array([0, STRAIGHT, 0.0]), np.asarray(b["bend"]), np.asarray(b["into"])]
    r0 = b["stem_w"]

    def at(t):
        t = t[..., None]
        return (1 - t) ** 2 * P[0] + 2 * t * (1 - t) * P[1] + t * t * P[2]

    def far(t):
        grow = t * t * (3 - 2 * t)
        return length(q - at(t)) - r0 - (b["into_r"] - r0) * grow

    ts = np.linspace(0, 1, 12)
    all_ = np.stack([far(np.full(q.shape[:-1], t)) for t in ts])
    t = ts[all_.argmin(0)]
    step = ts[1]
    for _ in range(3):
        step /= 2.5
        opts = np.stack([np.clip(t + d * step, 0, 1) for d in (-1, 0, 1)])
        vals = np.stack([far(o) for o in opts])
        i = vals.argmin(0)[None]
        t = np.take_along_axis(opts, i, 0)[0]
    bent = far(t)
    # The straight part, with a softly rounded lower end.
    e = 0.125
    across = np.sqrt(q[..., 0] ** 2 + q[..., 2] ** 2) - r0 + e
    down = np.maximum(-q[..., 1] + e, q[..., 1] - STRAIGHT - e)
    straight = np.minimum(np.maximum(across, down), 0) + np.sqrt(np.maximum(across, 0) ** 2 + np.maximum(down, 0) ** 2) - e
    return np.where(q[..., 1] < STRAIGHT, np.minimum(straight, bent), bent)


def bud_body(p, b):
    if b["kind"] == "round":
        # The part in the ear, and a flat button outside.
        head = egg(p, b["head"], b["head_axis"], b["head_r"], b["head_len"], b["taper"])
        q = (p - np.asarray(b["button"])) @ frame(b["button_axis"]).T
        n, (wide, high, thick) = 2.3, b["button_size"]
        flat = (np.abs(q[..., 0] / wide) ** n + np.abs(q[..., 1] / high) ** n) ** (1 / n)
        e = 0.13
        a, c = (flat - 1) * min(wide, high) + e, np.abs(q[..., 2]) - thick + e
        plate = np.minimum(np.maximum(a, c), 0) + np.sqrt(np.maximum(a, 0) ** 2 + np.maximum(c, 0) ** 2) - e
        front = tip_coords(p, b)[1] + b["tip_len"] - 0.05
        return smooth_union(-smooth_union(-head, -front, 0.22), plate, b["blend"])
    p = shorter(p, b)
    head = egg(p, b["head"], b["head_axis"], b["head_r"], b["head_len"], b["taper"])
    if b["tip"]:
        # The head ends flat where the tip sits, with a round edge.
        front = tip_coords(p, b)[1] + b["tip_len"] - 0.05
        head = -smooth_union(-head, -front, 0.22)
    else:
        # Narrower towards the ear.
        nose = egg(p, b["nose"], b["nose_axis"], b["nose_r"], b["nose_len"], 0.10)
        head = smooth_union(head, nose, 0.34)
    return smooth_union(stem(p, b), head, b["blend"])


def tip_coords(p, b):
    """Distance from the tip's axis, and along it."""
    q = (p - np.asarray(b["tip"])) @ frame(b["tip_axis"]).T
    return np.sqrt(q[..., 0] ** 2 + q[..., 1] ** 2), q[..., 2]


def bud_tip(p, b):
    """The silicone tip: a short dome with an oval opening that leans outwards."""
    r, z = tip_coords(p, b)
    q = (p - np.asarray(b["tip"])) @ frame(b["tip_axis"]).T
    lean = np.radians(b["lean"])
    s = q[..., 0] * np.cos(lean) - q[..., 1] * np.sin(lean)
    t = q[..., 0] * np.sin(lean) + q[..., 1] * np.cos(lean)
    oval = (np.sqrt((s / 0.76) ** 2 + (t / 1.12) ** 2) - 0.140) * 0.8
    R, L = b["tip_r"], b["tip_len"]
    # Slightly conical, very round in front, a small edge at the back.
    R = R - 0.075 * np.clip((z + L) / (2 * L), 0, 1) ** 2
    e = np.where(z > 0, 0.29, 0.13)
    a, c = r - R + e, np.abs(z) - L + e
    outer = np.minimum(np.maximum(a, c), 0) + np.sqrt(np.maximum(a, 0) ** 2 + np.maximum(c, 0) ** 2) - e
    hole = np.maximum(oval, L - 0.26 - z)
    return smooth_cut(outer, hole, 0.20)


def bud(p, b):
    body = bud_body(p, b)
    return np.minimum(body, bud_tip(p, b)) if b["tip"] else body


# ---------------------------------------------------------------- the families
# `lid` and `base`: the holes for the earbuds, see build.py. `front`: the hollow for the thumb, its y,
# half its width and height, and the y of the light. `back`: the hinge, the same. `size`: on the card.

BUD.update(kind="pro", longer=0.0)
OPEN = dict(
    BUD,
    kind="open",
    tip=None,
    into=(-0.004, 1.700, 0.420),
    into_r=0.360,
    head=(0.050, 1.590, 0.610),
    head_axis=(0.420, -0.140, 0.780),
    head_r=0.560,
    head_len=0.640,
    taper=0.120,
    nose=(0.270, 1.530, 0.960),
    nose_axis=(0.560, -0.060, 0.800),
    nose_r=0.330,
    nose_len=0.400,
    blend=0.230,
)
ROUND = dict(
    BUD,
    kind="round",
    head=(0.060, 1.110, 0.640),
    head_axis=(0.440, -0.040, 0.840),
    head_r=0.560,
    head_len=0.660,
    taper=0.080,
    button=(-0.170, 1.110, 0.150),
    button_axis=(-0.420, 0.080, -0.900),
    button_size=(0.560, 0.720, 0.215),
    tip=(0.400, 1.070, 1.190),
    tip_axis=(0.500, -0.030, 0.860),
    tip_r=0.410,
    blend=0.260,
)
FAMILIES = dict(
    # AirPods Pro, all of them.
    pro=dict(
        case=CASE, seam=0.61, bud=BUD, size=1.0,
        lid=dict(at=0.905, wide=0.775, deep=0.545, power=2.6, depth=0.50, floor=0.17),
        base=dict(at=0.880, wide=0.640, deep=0.500, power=2.4, depth=0.42, floor=0.20),
        front=(0.603, 0.952, 0.112, 0.192), back=(0.668, 0.960, 0.194), loop=1,
    ),
    # AirPods 3, 4 and 5: 50 to 54 x 46 x 21 mm, earbuds of 30 mm.
    short=dict(
        case=dict(CASE, w=1.860, h=1.648), seam=0.60, bud=OPEN, size=1.0,
        lid=dict(at=0.775, wide=0.640, deep=0.540, power=2.5, depth=0.50, floor=0.17),
        base=dict(at=0.760, wide=0.550, deep=0.490, power=2.3, depth=0.42, floor=0.20),
        front=(0.0, 0.0, 0.0, 0.180), back=(0.655, 0.780, 0.180), loop=0,
    ),
    # AirPods 1 and 2: 44 x 54 x 21 mm, earbuds of 41 mm.
    tall=dict(
        case=dict(CASE, w=1.577, h=1.904, corner=1.130), seam=0.80, bud=dict(OPEN, longer=0.70), size=0.92,
        lid=dict(at=0.660, wide=0.530, deep=0.530, power=2.3, depth=0.52, floor=0.17),
        base=dict(at=0.640, wide=0.480, deep=0.480, power=2.2, depth=0.42, floor=0.20),
        front=(0.0, 0.0, 0.0, 0.300), back=(0.850, 0.640, 0.180), loop=0,
    ),
    # Beats earbuds, none of which has a stem: between 62 x 62 x 29 and 72 x 51 x 26 mm.
    round=dict(
        case=dict(CASE, w=2.340, h=1.800, d=0.880, corner=1.330), seam=0.50, bud=ROUND, size=0.92,
        lid=dict(at=1.000, wide=0.820, deep=0.630, power=2.5, depth=0.55, floor=0.20),
        base=dict(at=0.980, wide=0.700, deep=0.580, power=2.3, depth=0.42, floor=0.22),
        front=(0.488, 0.420, 0.085, 0.060), back=(0.560, 1.050, 0.160), loop=0,
    ),
)
