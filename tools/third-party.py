#!/usr/bin/env python3
"""Collects the licences of all crates that are part of the programs for one system.

Usage: third-party.py TARGET OUTPUT_FILE
"""

import json
import pathlib
import subprocess
import sys

NAMES = ("license", "licence", "copying", "copyright", "notice", "unlicense")


def cargo(*args: str) -> str:
    return subprocess.run(["cargo", *args], check=True, capture_output=True, text=True).stdout


def used_crates(target: str) -> set[tuple[str, str]]:
    tree = cargo("tree", "--locked", "--target", target, "-e", "normal", "--prefix", "none", "-f", "{p}")
    crates = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    return {(name, version.lstrip("v")) for name, version in crates if name != "netlane"}


def main() -> None:
    used = used_crates(sys.argv[1])
    packages = json.loads(cargo("metadata", "--locked", "--format-version", "1"))["packages"]
    texts: dict[str, list[str]] = {}
    without_file = []
    for package in sorted(packages, key=lambda p: p["name"]):
        if (package["name"], package["version"]) not in used:
            continue
        title = f"{package['name']} {package['version']} ({package['license'] or 'see text'})"
        folder = pathlib.Path(package["manifest_path"]).parent
        files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.lower().startswith(NAMES)]
        if not files:
            authors = ", ".join(package["authors"]) or "its authors"
            without_file.append(f"{title}, by {authors}. {package['repository'] or ''}".strip())
        for file in files:
            text = file.read_text(encoding="utf-8", errors="replace").strip()
            texts.setdefault(text, []).append(title)
    if not texts:
        sys.exit("no licence was found, so something is wrong with the list of crates")

    parts = ["netlane contains the following work of others. Thank you."]
    parts.append("Without a licence file of their own:\n" + "\n".join(without_file))
    for text, titles in texts.items():
        parts.append("\n".join(dict.fromkeys(titles)) + "\n\n" + text)
    line = "\n\n" + "=" * 80 + "\n\n"
    pathlib.Path(sys.argv[2]).write_text(line.join(parts) + "\n", encoding="utf-8")
    print(f"licences of {len(used)} crates in {sys.argv[2]}")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main()
