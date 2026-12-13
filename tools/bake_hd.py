"""Bake the supplied Gen 1 skinned GLBs into transparent PLF2 animations offline.

Requires numpy, scipy, Pillow, opencv-python-headless, moderngl and glcontext.
Only reads the local CSV and files under its parent. No downloads.
"""

import argparse
import csv
import json
import struct
import time
from io import BytesIO
from pathlib import Path

import cv2
import gen1_data
import moderngl as gl
import numpy as np
from PIL import Image
from scipy.spatial.transform import Rotation

# Default clips use the animated mesh for each view. See BDSP for exceptions.
# name, source motion, samples, directions, duration in milliseconds (0 = source)
CLIPS = [
    ("idle", "Idle", 32, 8, 0),
    ("walk", "Walk", 32, 8, 1100),
    ("run", "Run", 20, 8, 680),
    ("hop", "Hop", 27, 8, 1150),
    ("sleep", "Sleep", 32, 1, 0),
    ("eat", "Idle", 30, 1, 1200),
    ("wake", "IdleStretch", 30, 1, 1000),
    ("groom", "Idle", 32, 1, 1600),
]
VS = """
#version 330
in vec3 pos, normal;
in vec2 texcoord;
in vec4 joints, weights;
uniform mat4 bones[100];
uniform mat3 view;
uniform vec3 center;
uniform float span;
out vec2 uv;
out vec3 n;
void main() {
    mat4 m = bones[int(joints.x)] * weights.x + bones[int(joints.y)] * weights.y
           + bones[int(joints.z)] * weights.z + bones[int(joints.w)] * weights.w;
    vec3 v = view * ((m * vec4(pos, 1)).xyz - center) / span;
    gl_Position = vec4(v.xy, -v.z * 0.35, 1.);
    n = view * mat3(m) * normal;
    uv = texcoord;
}
"""
FS = """
#version 330
uniform sampler2D skin;
uniform vec2 expression;
uniform vec3 tint;
in vec2 uv;
in vec3 n;
out vec4 color;
void main() {
    vec4 base = texture(skin, uv + expression);
    if (base.a < 0.45) discard;
    vec3 N = normalize(n);
    float key = max(0., dot(N, normalize(vec3(-0.5,0.8,0.68))));
    float facing = abs(N.z);
    float rim = 1.0 - smoothstep(.0, .35, facing);
    float k = .83 + .23 * key - .16 * rim + .04 * N.y;
    color = vec4(min(vec3(1), base.rgb * tint * k + .02 * key), 1);
}
"""


def lerp_rotation(a, b, t):
    # Shortest arc, normalized linear interpolation between neighbouring keys.
    sign = np.where((a * b).sum(axis=-1, keepdims=True) < 0, -1.0, 1.0)
    q = a * (1 - t) + b * sign * t
    return q / np.linalg.norm(q, axis=-1, keepdims=True)


class Rig:
    def __init__(self, path):
        raw = path.read_bytes()
        magic, version, length, size, tag = struct.unpack_from("<4sIII4s", raw)
        if (magic, version, length, tag) != (b"glTF", 2, len(raw), b"JSON"):
            raise ValueError(f"Bad GLB: {path}")
        self.g = g = json.loads(raw[20 : 20 + size])
        self.data = memoryview(raw)[28 + size :]
        self.model = int(path.name.split("-")[0])
        self.nodes = g["nodes"]
        self.names = [n.get("name", "") for n in self.nodes]
        self.anim = {a["name"]: a for a in g["animations"]}
        self.skin = g["skins"][0]
        self.bind = (
            self.access(self.skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
        )
        self.order = []

        def visit(i, parent):
            self.order.append((i, parent))
            for child in self.nodes[i].get("children", []):
                visit(child, i)

        for root in g["scenes"][g["scene"]]["nodes"]:
            visit(root, None)
        self.defaults = {
            k: np.array([node.get(k, default) for node in self.nodes], dtype=float)
            for k, default in (
                ("translation", [0, 0, 0]),
                ("rotation", [0, 0, 0, 1]),
                ("scale", [1, 1, 1]),
            )
        }

    def access(self, index):
        a = self.g["accessors"][index]
        v = self.g["bufferViews"][a["bufferView"]]
        if "byteStride" in v:
            raise ValueError("Expected tightly packed GLB")
        dim = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}[a["type"]]
        dtype = {5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]]
        offset = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        return np.frombuffer(self.data, dtype, a["count"] * dim, offset).reshape(-1, dim)

    def sample(self, motion, t):
        a = self.anim[motion]
        pose = {k: np.repeat(v[None], len(t), axis=0) for k, v in self.defaults.items()}
        duration = max(self.access(s["input"])[-1, 0] for s in a["samplers"])
        for ch in a["channels"]:
            target = ch["target"]
            kind = target["path"]
            s = a["samplers"][ch["sampler"]]
            times = self.access(s["input"]).ravel()
            values = self.access(s["output"])
            ts = np.clip(t * duration, times[0], times[-1])
            ix = np.searchsorted(times, ts, side="right") - 1
            if s.get("interpolation") == "STEP" or len(times) == 1:
                val = values[ix]
            else:
                i = ix.clip(0, len(times) - 2)
                f = ((ts - times[i]) / (times[i + 1] - times[i]))[:, None]
                p, q = values[i], values[i + 1]
                val = lerp_rotation(p, q, f) if kind == "rotation" else p + (q - p) * f
            pose[kind][:, target["node"]] = val
        return pose, duration

    def clip(self, name, motion, count, directions, ms):
        t = np.arange(count) / count
        if name == "wake":
            t = np.linspace(0, 1, count)
        pose, duration = self.sample(motion, t)
        if name == "wake":
            asleep, _ = self.sample("Sleep", np.zeros(count))
            progress = np.minimum(t * 2.0, 1.0)
            u = (progress**2 * (3.0 - 2.0 * progress))[:, None, None]
            for k, end in pose.items():
                pose[k] = (
                    lerp_rotation(asleep[k], end, u)
                    if k == "rotation"
                    else asleep[k] * (1 - u) + end * u
                )
        rot = pose["rotation"]
        local = np.zeros((count, len(self.nodes), 4, 4))
        local[:, :, 3, 3] = 1
        local[:, :, :3, 3] = pose["translation"]
        local[:, :, :3, :3] = (
            Rotation.from_quat(rot.reshape(-1, 4)).as_matrix().reshape(count, -1, 3, 3)
            * pose["scale"][:, :, None]
        )
        world = np.empty_like(local)
        chew = np.sin(2 * np.pi * t) ** 2
        dip = np.sin(np.pi * t) ** 2
        for i, parent in self.order:
            world[:, i] = local[:, i] if parent is None else world[:, parent] @ local[:, i]
            if name in ("sleep", "wake") and self.names[i] == "Head":
                # Ease the chin up slightly on rigs whose head sinks into the torso.
                amount = np.ones(count) if name == "sleep" else 1.0 - progress
                world[:, i, :3, :3] = (
                    Rotation.from_euler(
                        "x", (-0.64 if self.model == 94 else -0.25) * amount[:, None]
                    ).as_matrix()
                    @ world[:, i, :3, :3]
                )
            if (
                self.model in (133, 134, 135)
                and self.names[i] == "Head"
                and name not in ("sleep", "wake")
            ):
                # Raise the gaze of the fox rigs, whose neutral heads point down into the chest.
                world[:, i, :3, :3] = (
                    Rotation.from_euler("x", -0.34).as_matrix() @ world[:, i, :3, :3]
                )
            if name not in ("eat", "groom"):
                continue
            # Articulate at the joint in model space. Descendants inherit the rotation.
            joint = self.names[i]
            pitch, turn = 0, 0
            if joint == "Jaw":
                pitch = 0.24 * chew
            elif joint == "Head":
                pitch = 0.32 * dip + 0.09 * chew
                if name == "groom":
                    turn = 0.74 * np.sin(2 * np.pi * t)
            elif joint == "Neck":
                pitch = 0.14 * dip
            elif joint in ("Body", "Hips", "Root") and "Head" not in self.names:
                pitch = 0.12 * chew
            else:
                continue
            angles = np.column_stack((pitch, np.broadcast_to(turn, t.shape), np.zeros(count)))
            world[:, i, :3, :3] = (
                Rotation.from_euler("xyz", angles).as_matrix() @ world[:, i, :3, :3]
            )
        palette = world[:, self.skin["joints"]] @ self.bind
        return palette.astype("f4"), round((ms or float(duration) * 1000) / count)

    def texture(self, material, uv):
        pbr = material["pbrMetallicRoughness"]
        tint = np.array(pbr.get("baseColorFactor", [1, 1, 1, 1])[:3]) ** (1 / 2.2)
        if "baseColorTexture" not in pbr:
            return Image.new("RGBA", (1, 1), "white"), False, tint
        tex = self.g["textures"][pbr["baseColorTexture"]["index"]]
        img = self.g["images"][tex["source"]]
        v = self.g["bufferViews"][img["bufferView"]]
        start = v.get("byteOffset", 0)
        im = Image.open(BytesIO(self.data[start : start + v["byteLength"]])).convert("RGBA")
        # Eight eye expressions in a 2 by 4 atlas. Other materials must not move.
        eye = 0.0
        if uv[:, 1].max() <= 0.251 and uv[:, 1].min() >= -0.001:
            if (im.width == im.height and uv[:, 0].max() <= 0.501 and np.ptp(uv[:, 0]) > 0.25) or (
                self.model == 1 and uv[:, 0].max() > 0.9
            ):
                eye = 0.5
            if self.model == 25 and tex["source"] == 4:
                eye = 0.5
        elif self.model in (133, 134, 135, 136) and uv[:, 1].min() >= 0.749:
            eye = -0.5
        return im, eye, tint


# These GLBs either have distorted bind meshes (notably 7/8, 23/24, 115,
# 147/148), broken facial materials, disconnected parts, or collapsed poses.
# Use the supplied BDSP rendering for the whole animal to avoid changing
# appearance on action transitions. Never deform the head to simulate motion.
BDSP = {
    6,
    7,
    8,
    10,
    13,
    19,
    23,
    24,
    26,
    35,
    36,
    38,
    42,
    49,
    54,
    56,
    60,
    63,
    64,
    65,
    71,
    74,
    78,
    79,
    83,
    87,
    88,
    89,
    92,
    93,
    97,
    99,
    103,
    105,
    108,
    109,
    110,
    115,
    120,
    121,
    122,
    126,
    130,
    136,
    144,
    146,
    147,
    148,
    150,
}
# Long source clips combine several cycles (fire, vapor etc.). Keep one
# complete body cycle so there is no large time jump across the loop seam.
CYCLES = {6: 48, 78: 60, 88: 64, 89: 64, 92: 64, 109: 60, 110: 80, 126: 48, 146: 54}
WEBP_MODELS = BDSP | {94}


def turtle_lids(frame, number):
    # Locate both eyes each frame, including the far eye in the 3/4 view.
    top, bottom = (76, 188) if number == 7 else (140, 226)
    dark = (frame[top:bottom, :, 1] < 110) & (frame[top:bottom, :, 3] > 200)
    eyes = cv2.connectedComponentsWithStats(dark.astype("u1"))[2][1:]
    for x, y, w, h, area in eyes:
        if area < 400 or h < 40:
            continue
        y += top
        pad = 6 if number == 7 else 4
        view = frame[y - pad : y + h + pad, x - pad : x + w + pad]
        if number == 7:
            # Interpolate skin in the vertical direction, retaining the rim light.
            f = np.linspace(0, 1, len(view))[:, None, None]
            skin = frame[y - 16 : y - 12, x + 1 : x + w - 1, :3].mean(axis=0)
            skin = np.pad(skin, ((pad + 1, pad + 1), (0, 0)), mode="edge")
            view[:, :, :3] = skin[None, :, :] * (1 - f) + view[-1:, :, :3] * f
        else:
            # Wartortle has angular eye whites as well as the dark pupil.
            f = np.linspace(0, 1, view.shape[1])[None, :, None]
            view[:, :, :3] = view[:, :1, :3] * (1 - f) + view[:, -1:, :3] * f
        cv2.ellipse(
            frame,
            (x + w // 2, y + int(h * 0.55)),
            (w // 2, 10),
            0,
            7,
            173,
            (38, 49, 68, 255),
            6,
            cv2.LINE_AA,
        )


def turtle_clips(baker, number, path, dest):
    from turtle_rig import Turtle

    src = read_cycle(path, 30 if number == 7 else 32)
    closed = src[0].copy()
    turtle_lids(closed, number)
    rig = Turtle(baker, number, src[0], closed)
    try:
        frames = [rig.render(name, n, d) for name, _, n, d, _ in CLIPS]
        # Keep the unmodified front idle from the supplied animation.
        rows = frames[0][1]
        height = max(row[0][2].shape[0] for row in rows)
        ratio = height / max(cv2.boundingRect(im[:, :, 3])[3] for im in src)
        for j, row in enumerate(rows):
            x, y, im = crop_frame(src[j * len(src) // len(rows)])
            row[0] = (
                round(x * ratio),
                round(y * ratio),
                cv2.resize(im, None, fx=ratio, fy=ratio, interpolation=cv2.INTER_AREA),
            )
        timings = [
            (None, round((ms or (3200 if name == "sleep" else len(src) * 33)) / n))
            for name, _, n, _, ms in CLIPS
        ]
        dest.mkdir(parents=True, exist_ok=True)
        Baker.write(dest, frames, timings)
    finally:
        rig.release()


def close_eyes(image, number):
    # Track each eye in the original 512px clip. Fixed masks slip when they bob.
    cutoff = 140 if number == 92 else 184
    white = (image[:, :, 1] > cutoff) & (image[:, :, 3] > 150)
    stats = cv2.connectedComponentsWithStats(white.astype("u1"))[2][1:]
    eyes = [
        b
        for b in stats
        if (
            b[3] > 90 and b[4] > 2500
            if number == 92
            else 175 < b[0] < 300 and 175 < b[1] < 240 and 48 < b[3] < 67 and b[2] < 70
        )
    ]
    if len(eyes) != 2:
        raise ValueError(f"Unrecognized eye layout for #{number}")
    for x, y, w, h, _ in eyes:
        cx = x + w // 2
        cy = y + h // 2
        wide = number == 92
        # Fill only the original eye contour, preserving the vapor and outer silhouette.
        region = white[y : y + h, x : x + w].astype("u1")
        contour = max(
            cv2.findContours(region, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)[0],
            key=cv2.contourArea,
        )
        hull = cv2.convexHull(contour) + [x, y]
        mask = np.zeros(image.shape[:2], np.uint8)
        cv2.fillConvexPoly(mask, hull.astype("i4"), 255)
        mask = cv2.dilate(mask, cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (17, 17)))
        if wide:
            mask = cv2.GaussianBlur(mask, (13, 13), 3).astype("f4")[:, :, None] / 255
            image[:, :, :3] = image[:, :, :3] * (1 - mask) + np.array([54, 45, 60]) * mask
        else:
            image[:, :, :3] = cv2.inpaint(image[:, :, :3], mask, 6, cv2.INPAINT_TELEA)
        ink = (22, 13, 38, 255) if wide else (48, 34, 74, 255)
        cv2.ellipse(
            image,
            (cx, cy),
            (int(w * 0.42), int(h * 0.21)),
            0,
            5,
            175,
            ink,
            7 if wide else 6,
            cv2.LINE_AA,
        )


def read_cycle(path, length):
    with Image.open(path) as src:
        if src.size != (512, 512) or src.n_frames < length:
            raise ValueError(f"Unexpected animated WebP layout: {path}")
        frames = []
        for i in range(length):
            src.seek(i)
            frames.append(np.array(src.convert("RGBA")))
    return frames


def crop_frame(image):
    l, t, w, h = cv2.boundingRect(image[:, :, 3])
    pixels = image[t : t + h, l : l + w].copy()
    pixels[:, :, :3] = ((pixels[:, :, :3].astype("u2") * pixels[:, :, 3:4] + 127) // 255).astype(
        "u1"
    )
    return l, t, pixels


def reference_clips(number, path, dest):
    with Image.open(path) as src:
        cycle = CYCLES.get(number, src.n_frames)
    source = read_cycle(path, cycle)
    frames = []
    timings = []
    for name, _, count, dirs, ms in CLIPS:
        # Only two real views exist: the original and its reflection.
        # Keep all source frames at their original cadence in idle.
        dirs = 2 if dirs == 8 else 1
        if name == "idle":
            count = cycle
        rows = []
        for i in range(count):
            t = i / count
            phase = t
            if name == "sleep":
                phase = 0.14 * np.sin(2 * np.pi * t)
            elif name == "wake":
                phase = i / (count - 1)
            elif name == "eat":
                phase = t + 0.5
            elif name == "groom":
                phase = 0.28 + 0.26 * np.cos(2 * np.pi * t)
            frame = source[round(phase * cycle) % cycle].copy()
            closed = (
                name == "sleep"
                or name == "wake"
                and i < 8
                or name == "idle"
                and i == count * 3 // 4
            )
            if closed and number in (92, 93):
                close_eyes(frame, number)
            x, y, pixels = crop_frame(frame)
            # Keep one shared foot anchor. Add a small weight shift to the
            # original animation when moving, without stretching the image.
            if name in ("walk", "run") and number not in (92, 93):
                y -= round((15 if name == "walk" else 26) * np.sin(2 * np.pi * t) ** 2)
            elif name == "eat":
                y += round(12 * np.sin(2 * np.pi * t) ** 2)
            elif name == "groom":
                x += round(10 * np.sin(2 * np.pi * t))
            row = [(x, y, pixels)]
            if dirs == 2:
                row.append((512 - x - pixels.shape[1], y, pixels[:, ::-1]))
            rows.append(row)
        frames.append((name, rows, dirs, False))
        timings.append((None, round((ms or (3200 if name == "sleep" else cycle * 33)) / count)))
    dest.mkdir(parents=True, exist_ok=True)
    Baker.write(dest, frames, timings)


def gengar_idle(frames, source):
    # Keep the 3D side/back views. Replace only the forward idle with the
    # original, rounder BDSP idle, scaled to match the other directions.
    rows = frames[0][1]
    images = read_cycle(source, 40)
    scale = max(row[0][2].shape[0] for row in rows) / max(
        cv2.boundingRect(im[:, :, 3])[3] for im in images
    )
    for i, row in enumerate(rows):
        im = images[i * len(images) // len(rows)]
        x, y, pixels = crop_frame(im)
        pixels = cv2.resize(pixels, None, fx=scale, fy=scale, interpolation=cv2.INTER_AREA)
        row[0] = (round(x * scale), round(y * scale), pixels)


class Baker:
    def __init__(self):
        self.ctx = gl.create_standalone_context()
        self.program = self.ctx.program(vertex_shader=VS, fragment_shader=FS)
        self.ctx.enable(gl.DEPTH_TEST)
        self.tile = 352
        self.fb = self.ctx.simple_framebuffer((self.tile * 4, self.tile * 2), components=4)
        self.fb.use()
        self.views = []
        for i in range(9):
            # +Z is the front, +Y is up. A slight elevation reveals the feet.
            view = Rotation.from_euler(
                "yx", [23, 4] if i == 8 else [45 * i if i else -15, 5], degrees=True
            ).as_matrix()
            self.views.append(view.T.astype("f4").tobytes())

    def bake(self, path, out, idle=None):
        rig = Rig(path)
        g = rig.g
        out.mkdir(exist_ok=True, parents=True)
        objs = []
        positions = []
        resources = []
        for p in g["meshes"][0]["primitives"]:
            attrs = p["attributes"]
            pos = rig.access(attrs["POSITION"])
            positions.append(pos)
            uv = (
                rig.access(attrs["TEXCOORD_0"])
                if "TEXCOORD_0" in attrs
                else np.zeros((len(pos), 2))
            )
            im, eye, tint = rig.texture(g["materials"][p["material"]], uv)
            if rig.model == 133:
                tint *= np.array([1.12, 1.22, 1.28])
            tex = self.ctx.texture(im.size, 4, im.tobytes())
            tex.build_mipmaps()
            vertex = np.hstack(
                [
                    pos,
                    rig.access(attrs["NORMAL"]),
                    uv,
                    rig.access(attrs["JOINTS_0"]),
                    rig.access(attrs["WEIGHTS_0"]),
                ]
            ).astype("f4")
            vb = self.ctx.buffer(vertex)
            ib = self.ctx.buffer(rig.access(p["indices"]).astype("u4"))
            vao = self.ctx.vertex_array(
                self.program,
                [(vb, "3f 3f 2f 4f 4f", "pos", "normal", "texcoord", "joints", "weights")],
                ib,
            )
            objs.append((vao, tex, eye, tint))
            resources.extend([vao, ib, vb, tex])
        pos = np.vstack(positions)
        center = (pos.min(0) + pos.max(0)) / 2
        span = np.ptp(pos, axis=0).max() * 0.85
        clips = [rig.clip(*spec) for spec in CLIPS]
        if rig.model == 94:
            # Correct the elongated torso in this rig in model space, before projection.
            for palette, _ in clips:
                palette[:, :, 1, :] *= 0.76
            center[1] *= 0.76
        try:
            for _ in range(4):
                self.program["center"].value = tuple(center)
                self.program["span"].value = float(span)
                frames = []
                for spec, (palette, delay) in zip(CLIPS, clips):
                    frames.append(self.render(spec, objs, palette))
                if all(not f[3] for f in frames):
                    break
                span *= 1.45
            else:
                raise ValueError("Animation does not fit")
            if idle is not None:
                gengar_idle(frames, idle)
            self.write(out, frames, clips)
        finally:
            for obj in resources:
                obj.release()

    def render(self, spec, objs, palette):
        name, _, _, dirs, _ = spec
        tile = self.tile
        joints = np.zeros((100, 4, 4), np.float32)
        clips = []
        clipped = False
        for frame, pose in enumerate(palette):
            closed = (
                name == "sleep" or name == "wake" and frame < 7 or name == "idle" and frame == 22
            )
            joints[: len(pose)] = pose.transpose(0, 2, 1)
            self.program["bones"].write(joints)
            self.fb.clear()
            for d in range(dirs):
                self.fb.viewport = (tile * (d % 4), tile * (d // 4), tile, tile)
                self.program["view"].write(self.views[8 if name == "sleep" else d])
                for vao, tex, eye, tint in objs:
                    self.program["expression"].value = (0.0, eye) if eye and closed else (0.0, 0.0)
                    self.program["tint"].value = tuple(tint)
                    tex.use()
                    vao.render()
            width, height = (tile * 4, tile * 2) if dirs == 8 else (tile, tile)
            buf = self.fb.read((0, 0, width, height), components=4)
            pixels = np.frombuffer(buf, "u1").reshape(height, width, 4)
            row = []
            for d in range(dirs):
                x, y = tile * (d % 4), tile * (d // 4)
                img = pixels[y : y + tile, x : x + tile][::-1]
                l, t, w, h = cv2.boundingRect(img[:, :, 3])
                if min(l, t, tile - l - w, tile - t - h) <= 0 or min(w, h) == 0:
                    clipped = True
                row.append((l, t, img[t : t + h, l : l + w].copy()))
            clips.append(row)
        return name, clips, dirs, clipped

    @staticmethod
    def write(out, frames, clips):
        # One scale per species. Lock the baseline across each cycle to prevent jitter.
        boxes = []
        for name, rows, dirs, _ in frames:
            boxes.append(
                np.array(
                    [[(x, y, x + im.shape[1], y + im.shape[0]) for x, y, im in row] for row in rows]
                )
            )
        normal = max(
            np.ptp(np.stack((b[:, :, :2].min(0), b[:, :, 2:].max(0))), axis=0).max() for b in boxes
        )
        ratio = 122 / normal
        for spec, (_, rows, dirs, _), box, (_, delay) in zip(CLIPS, frames, boxes, clips):
            name = spec[0]
            lower = box[:, :, :2].min(0)
            upper = box[:, :, 2:].max(0)
            width, height = np.ceil((upper - lower).max(0) * ratio).astype(int) + 4
            assert max(width, height) <= 128
            with (out / (name + ".plf")).open("wb") as f:
                f.write(struct.pack("<4sIIII", b"PLF2", width, height, len(rows), dirs))
                for d in range(dirs):
                    left = (lower[d, 0] + upper[d, 0]) / 2
                    foot = upper[d, 1]
                    for row in rows:
                        x, y, im = row[d]
                        h, w = im.shape[:2]
                        dest = np.zeros((height, width, 4), np.uint8)
                        x0 = round(width / 2 + (x - left) * ratio)
                        y0 = round(height - 2 + (y - foot) * ratio)
                        w, h = max(1, round(w * ratio)), max(1, round(h * ratio))
                        small = cv2.resize(im, (w, h), interpolation=cv2.INTER_AREA)
                        dest[y0 : y0 + h, x0 : x0 + w] = small
                        f.write(struct.pack("<III", delay, width // 2, height - 2))
                        f.write(cv2.cvtColor(dest, cv2.COLOR_RGBA2BGRA).tobytes())


def source_file(root, entry):
    path = (root / entry["相对路径"]).resolve()
    if not path.is_relative_to(root) or path.stat().st_size != int(entry["字节大小"]):
        raise ValueError(f"Invalid indexed file: {entry['相对路径']}")
    return path


def portrait(source, dest):
    # Resize once in premultiplied space, before the game reads this small thumbnail.
    with Image.open(source) as png:
        art = png.convert("RGBA")
        art = art.crop(art.getbbox()).convert("RGBa")
        art.thumbnail((128, 128), Image.Resampling.LANCZOS)
        pixels = np.array(art)
    pixels[:, :, :3] = np.minimum(pixels[:, :, :3], pixels[:, :, 3:4])
    data = struct.pack(
        "<4s7I", b"PLF2", art.width, art.height, 1, 1, 1000, art.width // 2, art.height
    )
    dest.write_bytes(data + cv2.cvtColor(pixels, cv2.COLOR_RGBA2BGRA).tobytes())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("index", type=Path)
    ap.add_argument("out", type=Path)
    ap.add_argument("--ids", type=int, nargs="+")
    ap.add_argument("--force", action="store_true")
    args = ap.parse_args()
    root = args.index.resolve().parent
    with args.index.open(encoding="utf-8-sig", newline="") as fp:
        index = list(csv.DictReader(fp))
    rows = {int(r["图鉴编号"]): r for r in index if r["素材分类"] == "3D多动作-GLB"}
    cards = {int(r["图鉴编号"]): r for r in index if r["素材分类"] == "HOME-3D静态-PNG"}
    animated = {
        int(r["图鉴编号"]): r for r in index if r["素材分类"] == "晶灿钻石明亮珍珠-3D动态-WebP"
    }
    sheets = {int(r["图鉴编号"]): r for r in index if r["素材分类"] == "2D多动作-PNG"}
    cv2.setNumThreads(1)
    baker = Baker()
    table = gen1_data.species_table()
    started = time.monotonic()
    print("GPU", baker.ctx.info["GL_RENDERER"], flush=True)
    for i, n in enumerate(args.ids or sorted(rows)):
        entry = rows[n]
        path = source_file(root, entry) if n not in BDSP else None
        key, data = table[n]
        dest = args.out / key
        info = dest / "asset.json"
        motion = animated.get(n) if n in WEBP_MODELS else None
        if n in WEBP_MODELS and not motion:
            raise ValueError(f"Missing BDSP animation for #{n}")
        if n in BDSP:
            entry = motion
        revision = 3 if n in (7, 8) else 2
        changed = (
            motion
            and info.exists()
            and json.loads(info.read_bytes()).get("animation") != motion["相对路径"]
        )
        if (
            args.force
            or (info.exists() and json.loads(info.read_bytes()).get("revision") != revision)
            or changed
            or not info.exists()
            or any(not (dest / (a[0] + ".plf")).is_file() for a in CLIPS)
        ):
            animation = source_file(root, motion) if motion else None
            if n in (7, 8):
                turtle_clips(baker, n, animation, dest)
            elif n in BDSP:
                reference_clips(n, animation, dest)
            else:
                baker.bake(path, dest, animation)
        if n in sheets:
            from bake_steps import bake_steps

            sheet = sheets[n]
            path = (root / sheet["相对路径"]).resolve()
            if not path.is_relative_to(root):
                raise ValueError(path)
            bake_steps(path, dest / "pixel", sheet)
        if n in cards:
            portrait(source_file(root, cards[n]), dest / "card.plf")
        data.update(
            source=("本地高清动画 · " if motion else "本地高清模型 · ") + entry["名称"], sprite=key
        )
        info.write_text(
            json.dumps(
                {
                    "species": data,
                    "revision": revision,
                    "source": entry["GitHub原文件"],
                    "path": entry["相对路径"],
                    "animation": motion["相对路径"] if motion else None,
                    "card": cards.get(n, {}).get("GitHub原文件"),
                },
                ensure_ascii=False,
            ),
            encoding="utf-8",
        )
        print(i + 1, n, key, round(time.monotonic() - started, 1), flush=True)


if __name__ == "__main__":
    main()
