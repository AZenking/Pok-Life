"""Create a portable Windows build from a locked native release and its notices."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile

from package_pixels import bundled_archive, write_pixels

ROOT = Path(__file__).resolve().parents[1]


def run(*cmd):
    return subprocess.check_output(cmd, cwd=ROOT, encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--with-pixels", action="store_true",
        help="include the local 151-species 2D library for personal use",
    )
    args = parser.parse_args()
    host = next(line.split()[1] for line in run("rustc", "-vV").splitlines()
                if line.startswith("host:"))
    if "windows" not in host:
        raise SystemExit("Run with a Windows Rust toolchain.")
    subprocess.run(["cargo", "build", "--release", "--locked"], cwd=ROOT, check=True)
    meta = json.loads(run("cargo", "metadata", "--locked", "--offline",
                          "--format-version", "1", "--filter-platform", host))
    exe = Path(meta["target_directory"]) / "release" / "pokelife-probe.exe"
    name = "PokeLife-Windows-2D-151.zip" if args.with_pixels else "PokeLife-Windows.zip"
    output = ROOT / "bin" / name
    output.parent.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=output.parent) as tmp:
        archive = Path(tmp) / output.name
        # Reuse the repository archive verbatim, without a local extraction or re-encode.
        if not args.with_pixels:
            shutil.copyfile(bundled_archive(), archive)
        with ZipFile(archive, "w" if args.with_pixels else "a", compression=ZIP_DEFLATED) as bundle:
            bundle.write(exe, "bin/pokelife.exe")
            for name in ["Play-PokeLife.cmd", "README.md", "docs/主题.md", "docs/资源包.md",
                         "docs/蓝图实现进度.md", "data/routes.json"]:
                bundle.write(ROOT / name, name)
            if args.with_pixels:
                write_pixels(bundle, ROOT)
            for dep in meta["packages"]:
                if dep["id"] == meta["resolve"]["root"]:
                    continue
                folder = Path(dep["manifest_path"]).parent
                notices = [p for p in folder.iterdir() if p.is_file()
                           and p.name.lower().startswith(("license", "copying", "notice"))]
                if not notices:
                    raise SystemExit(f"Missing license for {folder.name}")
                for notice in sorted(notices):
                    bundle.write(notice, f"licenses/{folder.name}/{notice.name}")
        with ZipFile(archive) as check:
            bad = check.testzip()
            if bad:
                raise SystemExit(f"Failed archive validation: {bad}")
        archive.replace(output)
    print(output, hashlib.sha256(output.read_bytes()).hexdigest())


if __name__ == "__main__":
    main()
