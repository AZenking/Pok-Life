"""Check or export a personal 151-species library, independently of the Windows build."""
import argparse
import json
import struct
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile

from gen1_data import species_table

ROOT = Path(__file__).resolve().parents[1]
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
        bundle.write(path, path.relative_to(root).as_posix())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="check the library without exporting")
    args = parser.parse_args()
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
