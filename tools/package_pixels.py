"""Install, check or export a 151-species library independently of the Windows build."""
import argparse
import hashlib
import json
import struct
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile

from gen1_data import species_table

ROOT = Path(__file__).resolve().parents[1]
BUNDLED = ROOT / "assets" / "PokeLife-Assets-2D-151.zip"
BUNDLED_SHA256 = "808f87ee1d010d5a8ecc71945cda1ac40d5174c32dcb914917469cb585becfda"
CLIPS = ("idle", "walk", "run", "hop", "sleep", "eat", "wake", "groom")


def pixel_files(root):
    # Include only the generated files needed by the player, never caches or saves.
    for number, (key, _) in species_table().items():
        folder = root / "private_assets" / "hd" / key
        info = folder / "asset.json"
        source = folder / "pixel" / "source.json"
        species = json.loads(info.read_bytes())["species"]
        if species["dex"] != number or species["sprite"] != key:
            raise ValueError(f"Mismatched species in {info}")
        if not json.loads(source.read_bytes()).get("source"):
            raise ValueError(f"Missing attribution in {source}")
        yield info
        yield source
        for name in ("card", *CLIPS):
            path = (folder if name == "card" else folder / "pixel") / (name + ".plf")
            with path.open("rb") as f:
                magic, w, h, frames, views = struct.unpack("<4s4I", f.read(20))
            directions = 8 if name in ("idle", "walk", "run", "hop") else 1
            size = 20 + (12 + w * h * 4) * frames * views
            if (
                magic != b"PLF2"
                or not (1 <= w <= 128 and 1 <= h <= 128 and 1 <= frames <= 32)
                or views != directions
                or path.stat().st_size != size
                or size > 17 * 1024 * 1024
            ):
                raise ValueError(f"Invalid clip in {path}")
            yield path


def check_pixels(root):
    try:
        files = list(pixel_files(root))
    except (OSError, ValueError, KeyError, TypeError, struct.error) as error:
        raise SystemExit(f"Incomplete 2D library: {error}. See README.md (bake_steps.py).") from error
    print(f"Verified {len(species_table())} species, {len(files)} files.")
    return files


def write_pixels(bundle, root):
    for path in check_pixels(root):
        name = path.relative_to(root).as_posix()
        if path.name != "asset.json":
            bundle.write(path, name)
            continue
        # A mixed library also records the 3D model revision. Do not claim
        # to include those models when exporting just the 2D animation set.
        info = json.loads(path.read_bytes())
        steps = json.loads((path.parent / "pixel/source.json").read_bytes())
        species = info["species"]
        species["source"] = "本地八向像素 · " + species["name"]
        manifest = dict(species=species, source=steps["source"], card=info.get("card"))
        bundle.writestr(name, json.dumps(manifest, ensure_ascii=False).encode("utf-8"))


def bundled_archive():
    if not BUNDLED.is_file() or hashlib.sha256(BUNDLED.read_bytes()).hexdigest() != BUNDLED_SHA256:
        raise SystemExit(f"Missing or damaged {BUNDLED}. Restore the archive from Git.")
    return BUNDLED


def install_pixels():
    target = ROOT / "private_assets" / "hd"
    if target.exists():
        print(f"Keeping existing library: {target}")
        check_pixels(ROOT)
        return
    archive = bundled_archive()
    target.parent.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=target.parent) as tmp:
        with ZipFile(archive) as bundle:
            bundle.extractall(tmp)
        check_pixels(Path(tmp))
        (Path(tmp) / "private_assets" / "hd").rename(target)
    print(f"Installed {target}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--install", action="store_true", help="install the bundled library if absent")
    mode.add_argument("--check", action="store_true", help="check the library without exporting")
    args = parser.parse_args()
    if args.install:
        install_pixels()
        return
    if args.check:
        check_pixels(ROOT)
        return
    output = ROOT / "bin" / "PokeLife-Assets-2D-151.zip"
    output.parent.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=output.parent) as tmp:
        archive = Path(tmp) / output.name
        with ZipFile(archive, "w", compression=ZIP_DEFLATED) as bundle:
            write_pixels(bundle, ROOT)
        with ZipFile(archive) as bundle:
            bad = bundle.testzip()
            if bad:
                raise SystemExit(f"Failed archive validation: {bad}")
        archive.replace(output)
    print(output)


if __name__ == "__main__":
    main()
