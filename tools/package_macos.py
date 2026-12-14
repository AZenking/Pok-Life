"""Assemble the Apple Silicon Wine bundle from a cross-compiled Windows build."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile

from package_pixels import bundled_archive, check_pixels

ROOT = Path(__file__).resolve().parents[1]
WINE_RELATIVE_PATH = Path(
    "Contents/Resources/wine/bin/wine"
)
UNUSED_WINE_COMPONENTS = (
    Path("share/wine/gecko"),
    Path("share/wine/mono"),
    Path("lib/GStreamer.framework"),
)


def run(*command):
    subprocess.run(command, cwd=ROOT, check=True)


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path, help="x86-64 Windows executable")
    parser.add_argument("--wine-app", required=True, type=Path, help="Wine Devel.app directory")
    parser.add_argument("--llvm-bin", required=True, type=Path, help="llvm-mingw x86_64-w64-mingw32/bin directory")
    parser.add_argument("--output-dir", required=True, type=Path, help="new output directory for the app and zip")
    parser.add_argument("--revision", default="local", help="source commit or tag identifier used in the zip name")
    args = parser.parse_args()

    if sys.platform != "darwin":
        raise SystemExit("The macOS app bundle must be assembled on a macOS runner.")
    if not re.fullmatch(r"[A-Za-z0-9._-]+", args.revision):
        raise SystemExit("Revision may contain only letters, digits, dots, underscores, and hyphens.")

    exe = args.exe.resolve()
    wine_app = args.wine_app.resolve()
    llvm_bin = args.llvm_bin.resolve()
    output_dir = args.output_dir.resolve()
    wine_executable = wine_app / WINE_RELATIVE_PATH
    libunwind = llvm_bin / "libunwind.dll"
    llvm_license = llvm_bin.parent.parent / "LICENSE.TXT"
    expected_zip = f"PokeLife-macOS-{args.revision[:7]}.zip"
    final_app = output_dir / "PokeLife.app"
    final_zip = output_dir / expected_zip

    for path, description in (
        (exe, "Windows executable"),
        (wine_executable, "Wine executable"),
        (libunwind, "libunwind.dll runtime dependency"),
        (llvm_license, "llvm-mingw license"),
        (ROOT / "assets/PokeLife-icon.png", "PokéLife app icon"),
        (ROOT / "macos/launcher.swift", "macOS launcher source"),
        (ROOT / "tools/macos/PokeLife", "macOS game launcher script"),
        (ROOT / "tools/macos/Desktop.swift", "macOS desktop helper source"),
    ):
        if not path.is_file():
            raise SystemExit(f"Missing {description}: {path}")
    if not os.access(wine_executable, os.X_OK):
        raise SystemExit(f"Wine is not executable: {wine_executable}")
    with exe.open("rb") as stream:
        if stream.read(2) != b"MZ":
            raise SystemExit(f"Not a Windows executable: {exe}")
    file_description = subprocess.check_output(["file", str(exe)], text=True)
    if "PE32+" not in file_description or "x86-64" not in file_description:
        raise SystemExit(f"Expected an x86-64 Windows executable, got: {file_description.strip()}")
    if final_app.exists() or final_zip.exists():
        raise SystemExit(f"Output already exists; choose a new directory: {output_dir}")

    bundled_archive()
    output_dir.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix=".pokelife-macos-", dir=output_dir) as temporary:
        work = Path(temporary)
        app = work / "PokeLife.app"
        contents = app / "Contents"
        resources = contents / "Resources"
        game = resources / "Game"
        macos = contents / "MacOS"
        game.mkdir(parents=True)
        macos.mkdir(parents=True)

        launcher = macos / "PokeLife"
        run(
            "swiftc", "-swift-version", "5", "-parse-as-library", "-O",
            "-target", "arm64-apple-macos12.0",
            str(ROOT / "macos/launcher.swift"), "-o", str(launcher),
        )
        launcher.chmod(0o755)

        game_launcher = macos / "PokeLife-Launcher"
        shutil.copy2(ROOT / "tools/macos/PokeLife", game_launcher)
        game_launcher.chmod(0o755)
        desktop_helper = macos / "Desktop"
        run(
            "swiftc", "-swift-version", "5", "-O",
            "-target", "arm64-apple-macos12.0",
            str(ROOT / "tools/macos/Desktop.swift"), "-o", str(desktop_helper),
        )
        desktop_helper.chmod(0o755)

        runtime = resources / "Runtime"
        runtime.mkdir()
        bundled_wine = runtime / "Wine Devel.app"
        shutil.copytree(wine_app, bundled_wine, symlinks=True)
        wine_root = bundled_wine / "Contents/Resources/wine"
        # This native Rust Win32 app doesn't embed MSHTML, .NET, or media playback.
        for relative in UNUSED_WINE_COMPONENTS:
            component = wine_root / relative
            if component.is_dir():
                shutil.rmtree(component)
        shutil.copy2(exe, game / "pokelife.exe")
        shutil.copy2(libunwind, game / "libunwind.dll")

        with ZipFile(bundled_archive()) as archive:
            archive.extractall(game)
        check_pixels(game)

        licenses = resources / "Licenses"
        licenses.mkdir()
        shutil.copy2(llvm_license, licenses / "llvm-mingw-LICENSE.TXT")
        metadata = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--locked", "--offline", "--format-version", "1",
             "--filter-platform", "x86_64-pc-windows-gnullvm"],
            cwd=ROOT,
            text=True,
        ))
        rust_licenses = licenses / "Rust dependencies"
        rust_licenses.mkdir()
        for dependency in metadata["packages"]:
            if dependency["id"] == metadata["resolve"]["root"]:
                continue
            package_dir = Path(dependency["manifest_path"]).parent
            notices = [
                path for path in package_dir.iterdir()
                if path.is_file() and path.name.lower().startswith(("license", "copying", "notice"))
            ]
            if not notices:
                raise SystemExit(f"Missing license notice for {package_dir.name}")
            for notice in sorted(notices):
                destination = rust_licenses / package_dir.name
                destination.mkdir(exist_ok=True)
                shutil.copy2(notice, destination / notice.name)

        version_match = re.search(r'^version\s*=\s*"([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.MULTILINE)
        if not version_match:
            raise SystemExit("Could not read package version from Cargo.toml")
        version = version_match.group(1)
        info = {
            "CFBundleDisplayName": "PokéLife",
            "CFBundleExecutable": "PokeLife",
            "CFBundleIconFile": "PokeLife.icns",
            "CFBundleIdentifier": "com.azenking.pokelife.wine",
            "CFBundleInfoDictionaryVersion": "6.0",
            "CFBundleName": "PokéLife",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": version,
            "CFBundleVersion": version,
            "LSMinimumSystemVersion": "12.0",
            "NSHighResolutionCapable": True,
            "NSAppleEventsUsageDescription": "玩桌面图标时，读取 Finder 的图标位置和文件类型。不会更改文件。",
        }
        with (contents / "Info.plist").open("wb") as stream:
            plistlib.dump(info, stream, sort_keys=True)
        run("plutil", "-lint", str(contents / "Info.plist"))

        iconset = work / "PokeLife.iconset"
        icon_helper = work / "make_macos_icon"
        run("swiftc", str(ROOT / "tools/make_macos_icon.swift"), "-o", str(icon_helper))
        run(str(icon_helper), str(ROOT / "assets/PokeLife-icon.png"), str(iconset))
        run("iconutil", "-c", "icns", "-o", str(resources / "PokeLife.icns"), str(iconset))

        archive_path = work / expected_zip
        run("ditto", "-c", "-k", "--norsrc", "--keepParent", str(app), str(archive_path))
        with ZipFile(archive_path) as archive:
            bad_entry = archive.testzip()
            if bad_entry:
                raise SystemExit(f"Archive validation failed at {bad_entry}")
            required_members = {
                "PokeLife.app/Contents/MacOS/PokeLife",
                "PokeLife.app/Contents/MacOS/PokeLife-Launcher",
                "PokeLife.app/Contents/MacOS/Desktop",
                "PokeLife.app/Contents/Resources/Game/pokelife.exe",
            }
            missing = required_members.difference(archive.namelist())
            if missing:
                raise SystemExit(f"Missing packaged app components: {sorted(missing)}")
            exe_member = "PokeLife.app/Contents/Resources/Game/pokelife.exe"
            with archive.open(exe_member) as zipped_exe, exe.open("rb") as source_exe:
                if hashlib.sha256(zipped_exe.read()).digest() != hashlib.sha256(source_exe.read()).digest():
                    raise SystemExit("Packaged Windows executable does not match the build output.")

        shutil.move(str(app), str(final_app))
        shutil.move(str(archive_path), str(final_zip))

    print(f"App: {final_app}")
    print(f"Package: {final_zip}")
    print(f"SHA-256: {sha256(final_zip)}")


if __name__ == "__main__":
    main()
