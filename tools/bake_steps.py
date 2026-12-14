"""Build crisp eight-view desktop clips from the local SpriteCollab sheets."""

import argparse
import csv
import json
import struct
import time
import xml.etree.ElementTree as ET
from pathlib import Path

import gen1_data
import numpy as np
from PIL import Image
from prepare_eevee import animation_node

# One output frame for each source cel. Keep the artist's timing for idles
# and blinks; walking is driven by the distance moved on the desktop.
ACTIONS = [
    ("idle", "Idle", 0),
    ("walk", "Walk", 840),
    ("run", "Walk", 520),
    ("hop", "Hop", 1150),
    ("sleep", "Sleep", 0),
    ("eat", "Eat", 1200),
    ("wake", "Wake", 1000),
    ("groom", "Nod", 1500),
]


def scale2(im):
    v = np.ascontiguousarray(im).view(np.uint32).reshape(im.shape[:2])
    m = np.pad(v, 1, mode="edge")
    b, d, e, f, h = m[:-2, 1:-1], m[1:-1, :-2], v, m[1:-1, 2:], m[2:, 1:-1]
    edge = (b != h) & (d != f)
    out = np.empty((len(v) * 2, v.shape[1] * 2), np.uint32)
    for yy, p in enumerate((b, h)):
        for xx, q in enumerate((d, f)):
            out[yy::2, xx::2] = np.where(edge & (p == q), p, e)
    return out.view("u1").reshape((*out.shape, 4))


def load_actions(folder):
    data = ET.parse(folder / "AnimData.xml")
    nodes = {e.findtext("Name"): e for e in data.iter("Anim")}
    cache = {}

    def load(name):
        resolved, node = animation_node(nodes, name)
        if resolved in cache:
            return cache[resolved]
        w, h = int(node.findtext("FrameWidth")), int(node.findtext("FrameHeight"))
        times = [max(1, round(int(t.text) * 1000 / 60)) for t in node.findall("Durations/Duration")]
        with Image.open(folder / (resolved + "-Anim.png")) as file:
            sheet = file.convert("RGBa")
        if (
            sheet.width != w * len(times)
            or sheet.height not in (h, 8 * h)
            or not 1 <= len(times) <= 32
        ):
            raise ValueError(f"Bad clip: {folder}/{resolved}")
        views = []
        for d in range(sheet.height // h):
            row = []
            for i in range(len(times)):
                tile = sheet.crop((i * w, d * h, (i + 1) * w, (d + 1) * h))
                box = tile.getbbox()
                if box is None:
                    raise ValueError(f"Empty cel {resolved} {i}/{d} in {folder}")
                sprite = np.array(tile.crop(box))
                # Sharpen pixel corners once before scaling to desktop size.
                row.append((box[0] - w / 2, box[1] - h / 2, scale2(sprite)))
            views.append(row)
        cache[resolved] = views, times
        return views, times

    actions = {}
    for name, source, duration in ACTIONS:
        selected = source if source in nodes else "Idle"
        views, times = load(selected)
        if name in ("idle", "walk", "run", "hop"):
            if len(views) != 8:
                raise ValueError(f"Missing directions in {folder}")
        else:
            views = views[:1]
            if source not in nodes:
                base = views[0]
                row = []
                for j in range(12):
                    t = j / 12
                    x, y, im = base[int(t * len(base))]
                    if name == "wake" and j < 3:
                        x, y, im = load("Sleep")[0][0][0]
                    elif name == "eat":
                        y += 2 * np.sin(t * 2 * np.pi) ** 2
                    elif name == "groom":
                        x += 1.5 * np.sin(t * 2 * np.pi)
                    row.append((x, y, im))
                views = [row]
        if duration:
            times = [round(duration / len(views[0]))] * len(views[0])
        actions[name] = (views, times, selected)
    return actions


def write_clip(path, views, times, ratio):
    rows = []
    for row in views:
        # Keep the local baseline stationary across the entire cycle. The
        # explorer supplies the jump arc, so don't also play a full sheet arc.
        left = min(x for x, y, im in row)
        right = max(x + im.shape[1] / 2 for x, y, im in row)
        floor = max(y + im.shape[0] / 2 for x, y, im in row)
        cells = []
        for x, y, im in row:
            cx = x + im.shape[1] / 4 - (left + right) / 2
            above = floor - y - im.shape[0] / 2
            if path.stem in ("walk", "run", "hop"):
                # PMD cells include part of the map displacement. The desktop
                # already moves the foot, so only retain a small local sway.
                cx = max(-1.5 / ratio, min(1.5 / ratio, cx))
                above = min(above * 0.25, (3 if path.stem == "run" else 2) / ratio)
            cells.append((cx, above, im))
        rows.append(cells)
    span = max(
        max(im.shape[1] / 2 + abs(cx) * 2, im.shape[0] / 2 + dy)
        for row in rows
        for cx, dy, im in row
    )
    ratio = min(ratio, 122 / span)
    width = (
        max(round((im.shape[1] / 2 + abs(cx) * 2) * ratio) for row in rows for cx, dy, im in row)
        + 4
    )
    height = max(round((im.shape[0] / 2 + dy) * ratio) for row in rows for cx, dy, im in row) + 4
    tmp = path.with_suffix(".tmp")
    with tmp.open("wb") as file:
        file.write(struct.pack("<4s4I", b"PLF2", width, height, len(times), len(rows)))
        for row in rows:
            for (cx, dy, im), ms in zip(row, times):
                w, h = (
                    max(1, round(im.shape[1] * ratio / 2)),
                    max(1, round(im.shape[0] * ratio / 2)),
                )
                pic = Image.fromarray(im).resize((w, h), Image.Resampling.NEAREST)
                pixels = np.zeros((height, width, 4), "u1")
                left = round(width // 2 + cx * ratio - w / 2)
                bottom = height - 2 - round(dy * ratio)
                pixels[bottom - h : bottom, left : left + w] = np.asarray(pic)
                file.write(struct.pack("<3I", ms, width // 2, height - 2))
                file.write(pixels[:, :, [2, 1, 0, 3]].tobytes())
    # Windows may briefly hold the previous clip while an active pet loads.
    for attempt in range(20):
        try:
            tmp.replace(path)
            break
        except PermissionError:
            if attempt == 19:
                raise
            time.sleep(0.1)


def bake_steps(source, dest, record):
    actions = load_actions(source)
    front = actions["idle"][0][0]
    extent = max(max(im.shape[:2]) for x, y, im in front) / 2
    ratio = round(72 / extent * 2) / 2
    dest.mkdir(exist_ok=True, parents=True)
    for name, (views, times, _) in actions.items():
        write_clip(dest / (name + ".plf"), views, times, ratio)
    credits = source / "credits.txt"
    (dest / "source.json").write_text(
        json.dumps(
            {
                "path": record["相对路径"],
                "source": record["GitHub原文件"],
                "clips": {k: v[2] for k, v in actions.items()},
                "credits": credits.read_text(encoding="utf-8-sig") if credits.exists() else "",
            },
            ensure_ascii=False,
        ),
        encoding="utf8",
    )


def indexed_path(root, entry):
    # The supplied inventory was exported on Windows.
    path = (root / entry["相对路径"].replace("\\", "/")).resolve()
    if not path.is_relative_to(root):
        raise ValueError(path)
    return path


def source_file(root, entry):
    path = indexed_path(root, entry)
    if path.stat().st_size != int(entry["字节大小"]):
        raise ValueError(f"Invalid indexed file: {entry['相对路径']}")
    return path


def portrait(source, dest):
    # Resize once in premultiplied space, before the game reads this small thumbnail.
    with Image.open(source) as png:
        art = png.convert("RGBA")
        art = art.crop(art.getbbox()).convert("RGBa")
        art.thumbnail((128, 128), Image.Resampling.LANCZOS)
        pixels = np.array(art, copy=True)
    pixels[:, :, :3] = np.minimum(pixels[:, :, :3], pixels[:, :, 3:4])
    data = struct.pack(
        "<4s7I", b"PLF2", art.width, art.height, 1, 1, 1000, art.width // 2, art.height
    )
    dest.write_bytes(data + pixels[:, :, [2, 1, 0, 3]].tobytes())


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("index", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--ids", type=int, nargs="+")
    args = parser.parse_args()
    root = args.index.resolve().parent
    table = gen1_data.species_table()
    with args.index.open(encoding="utf-8-sig", newline="") as fp:
        rows = list(csv.DictReader(fp))
    sheets = {int(r["图鉴编号"]): r for r in rows if r["素材分类"] == "2D多动作-PNG"}
    cards = {int(r["图鉴编号"]): r for r in rows if r["素材分类"] == "HOME-3D静态-PNG"}
    if not sheets:
        raise SystemExit("No 2D sheets found in the selected index.")
    for n in args.ids or sorted(sheets):
        record = sheets[n]
        key, species = table[n]
        dest = args.out / key
        bake_steps(indexed_path(root, record), dest / "pixel", record)
        if n in cards:
            portrait(source_file(root, cards[n]), dest / "card.plf")
        # Preserve model revisions and provenance when updating a mixed library.
        info = dest / "asset.json"
        if not info.exists():
            species["source"] = "本地八向像素 · " + species["name"]
            manifest = dict(species=species, source=record["GitHub原文件"],
                            card=cards.get(n, {}).get("GitHub原文件"))
            info.write_bytes(json.dumps(manifest, ensure_ascii=False).encode("utf-8"))
        print(n, key, flush=True)


if __name__ == "__main__":
    main()
