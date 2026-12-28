"""Rebuild RustSynapse's Windows license inventory from the offline Cargo cache."""
from pathlib import Path
import json
import re
import subprocess


ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"
REPORT = ROOT / "docs" / "THIRD-PARTY-NOTICES.txt"
FONTS = {
    "emoji-icon-font.ttf": "emoji-icon-font-mit-license.txt",
    "Hack-Regular.ttf": "Hack-Regular.txt",
    "NotoEmoji-Regular.ttf": "OFL.txt",
    "Ubuntu-Light.ttf": "UFL.txt",
}


def read(path):
    return "\n".join(line.rstrip() for line in path.read_text("utf-8-sig").strip().splitlines())


def main():
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--offline", "--locked", "--format-version", "1",
        "--filter-platform", TARGET,
    ], cwd=ROOT))
    packages = sorted((p for p in metadata["packages"] if p["id"] != metadata["resolve"]["root"]),
                      key=lambda p: (p["name"], p["version"]))
    directories = {p["name"]: Path(p["manifest_path"]).parent for p in packages}
    sections = {}

    def section(text):
        key = " ".join(text.split())
        if not key:
            raise ValueError("Empty notice")
        if key not in sections:
            sections[key] = (f"[{len(sections)+1:02}]", text)
        return sections[key][0]

    apache = section(read(directories["winit"] / "LICENSE"))
    boost = section(read(directories["error-code"] / "LICENSE"))
    lines = [
        "RustSynapse  |  Third-party software and fonts",
        "=" * 70,
        f"Cargo.lock  |  {TARGET}  |  {len(packages)} dependencies including build tools",
        "",
        "Each entry gives the crate version, its declared license expression and",
        "references to the texts below. Where alternatives are offered, this",
        "inventory may include more than one. Common terms are printed once.",
        "Source archives for each crate are available by name and version at",
        "https://crates.io/crates/<name>/<version>.",
        "",
        "Source of the unmodified MPL-2.0 dependency option-ext:",
        f"https://crates.io/api/v1/crates/option-ext/{next(p['version'] for p in packages if p['name']=='option-ext')}/download",
        "",
        "RustSynapse adapts parts of the OpenSynapse HID protocol implementation.",
        "Copyright 2026 A1mAssist. AGPL-3.0-only.",
        "See LICENSE, README.md and docs/verification.md for source revisions.",
        "",
        "Dependency index",
        "-" * 70,
    ]
    for package in packages:
        name, version, license_id = (package[k] for k in ("name", "version", "license"))
        folder = Path(package["manifest_path"]).parent
        refs = []
        if "Apache-2.0" in license_id:
            refs.append(apache)
        if "BSL-1.0" in license_id:
            refs.append(boost)
        files = [f for f in folder.iterdir() if f.is_file() and
                 f.name.lower().startswith(("license", "licence", "notice", "copyright", "copying"))]
        if name == "tracing-core":
            files.append(folder / "src" / "spin" / "LICENSE")
        for path in sorted(files, key=lambda f: f.as_posix().lower()):
            filename = path.name.lower()
            if filename in ("license-gplv2", "license.spdx"):
                continue  # self_cell offers Apache-2.0. SPDX metadata isn't a license.
            text = read(path)
            if "apache" in filename or (name in ("winit", "dpi") and filename == "license"):
                for credit in re.findall(r"(?im)^\s*(Copyright [0-9]{4} [^\n]+)", text):
                    refs.append(section(credit))
                continue
            # Separate repeated MIT terms from the copyright lines, keeping both.
            intro, grant, rest = text.partition("Permission is hereby granted, free of charge")
            if grant and len(intro) < 400 and "MIT" in license_id:
                if intro.strip():
                    refs.append(section(intro.strip()))
                refs.append(section(grant + rest))
            else:
                refs.append(section(text))
        if not refs:
            raise ValueError(f"No license found for {name} {version}")
        lines.append(f"{name} {version}  |  {license_id}  |  {' '.join(dict.fromkeys(refs))}")

    fonts = directories["epaint_default_fonts"] / "fonts"
    if set(f.name for f in fonts.glob("*.ttf")) != set(FONTS):
        raise ValueError("Review updated embedded fonts")
    lines.extend(["", "Embedded fonts from epaint_default_fonts", "-" * 70])
    for font, notice in FONTS.items():
        lines.append(f"{font}  |  {notice}  |  {section(read(fonts / notice))}")
    # Copyright fields from the two fonts whose license files omit them.
    lines.extend([
        "NotoEmoji-Regular.ttf  |  Copyright 2013 Google Inc. All Rights Reserved.",
        "Ubuntu-Light.ttf  |  Copyright 2011 Canonical Ltd.  Licensed under the Ubuntu Font Licence 1.0",
    ])
    for number, body in sections.values():
        lines.extend(["", "=" * 70, number, "", body])
    data = "\n".join(lines) + "\n"
    if re.search(r"(?i)\b[a-z]:[\\/]|/Users/|/home/|file://", data):
        raise ValueError("Refusing to include a local path")
    REPORT.write_bytes(data.encode("utf-8"))
    print(f"{len(packages)} crates, {len(FONTS)} fonts, {len(sections)} notices")


if __name__ == "__main__":
    main()
