#!/usr/bin/env python3
"""Writes the winget package for a released version: what it is, and where its setup is.

Run it after the release is published: tools/winget.py [VERSION]
It downloads the public setup, so the checksum is that of the file that players get.
docs/maintaining.md says how to try the package and hand it in.
"""

import hashlib
import json
import re
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
IDENTIFIER = "ArifFebriana.Netlane"
HOME = "https://github.com/yoyoucay/netlane"
# The newest format that https://github.com/microsoft/winget-pkgs accepts.
SCHEMA = "1.28.0"
LARGEST = 100_000_000

COMMON = {
    "Publisher": "Arif Febriana",
    "PublisherUrl": "https://github.com/yoyoucay",
    "PublisherSupportUrl": f"{HOME}/issues",
    "PrivacyUrl": f"{HOME}#security-and-privacy",
    "Author": "Arif Febriana",
    "PackageName": "Netlane",
    "PackageUrl": HOME,
    "License": "Apache-2.0",
    "LicenseUrl": f"{HOME}/blob/master/LICENSE",
    "Copyright": "Copyright 2026 Arif Febriana",
    "CopyrightUrl": f"{HOME}/blob/master/NOTICE",
}
ENGLISH = {
    "ShortDescription": "Finds the cause of lag in online games, lowers the ping and frees up system resources.",
    "Description": "Netlane finds out whether lag in online games comes from the home network, the internet "
    "connection or the game server, and what to do about it. It finds the nearest game server, shows and closes "
    "programs that slow the PC down, and can show ping, lag and the values of the graphics card in an overlay above "
    "the game. Changes to system settings can be undone. Netlane does not read or change the memory of a game.",
    "Tags": ["games", "gaming", "lag", "latency", "network", "overlay", "performance", "ping"],
}
INDONESIAN = {
    "ShortDescription": "Menemukan penyebab lag di game online, menurunkan ping, dan meringankan PC.",
    "Description": "Netlane mencari tahu apakah lag di game online berasal dari jaringan rumah, koneksi internet, "
    "atau server game, dan apa yang bisa dilakukan. Netlane mencari server game terdekat, menampilkan dan menutup "
    "program yang memperlambat PC, serta dapat menampilkan ping, lag, dan nilai kartu grafis dalam overlay di atas "
    "game. Perubahan setelan sistem dapat dibatalkan. Netlane tidak membaca atau mengubah memori game.",
}


def current_version() -> str:
    found = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.MULTILINE)
    if not found:
        sys.exit("Cargo.toml has no version.")
    return found.group(1)


def checksum(url: str) -> str:
    try:
        with urllib.request.urlopen(url, timeout=120) as answer:
            setup = answer.read(LARGEST + 1)
    except urllib.error.HTTPError as error:
        sys.exit(f"{url} answers {error.code}. Is the release published, with the setup under exactly this name?")
    except urllib.error.URLError as error:
        sys.exit(f"{url} cannot be reached: {error.reason}")
    if len(setup) > LARGEST or not setup.startswith(b"MZ"):
        sys.exit(f"{url} is not a Windows program.")
    return hashlib.sha256(setup).hexdigest().upper()


def yaml(kind: str, entries: dict) -> str:
    """Every JSON value is valid YAML, which spares a library."""
    lines = [f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.{kind}.{SCHEMA}.schema.json", ""]
    for name, value in entries.items():
        if name == "Installers":
            lines.append("Installers:")
            for installer in value:
                fields = [f"{key}: {text(entry)}" for key, entry in installer.items()]
                lines += [f"- {fields[0]}"] + [f"  {field}" for field in fields[1:]]
        elif isinstance(value, list):
            lines += [f"{name}:"] + [f"- {text(entry)}" for entry in value]
        else:
            lines.append(f"{name}: {text(value)}")
    return "\n".join(lines) + "\n"


def text(value: str) -> str:
    """Quotes only where plain text could be read as something else."""
    plain = re.fullmatch(r"[A-Za-z][\w .,()/-]*|https?://[\w./#-]+", value)
    return value if plain and value == value.strip() else json.dumps(value, ensure_ascii=False)


def main() -> None:
    version = sys.argv[1].removeprefix("v") if len(sys.argv) > 1 else current_version()
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        sys.exit(f"{version} is no version such as 1.2.3.")
    url = f"{HOME}/releases/download/v{version}/netlane-setup-x64.exe"
    first = {"PackageIdentifier": IDENTIFIER, "PackageVersion": version}

    def last(kind: str) -> dict:
        return {"ManifestType": kind, "ManifestVersion": SCHEMA}

    files = {
        "": ("version", first | {"DefaultLocale": "en-US"} | last("version")),
        ".installer": (
            "installer",
            first
            | {
                "Platform": ["Windows.Desktop"],
                "MinimumOSVersion": "10.0.0.0",
                "InstallerType": "nullsoft",
                "Scope": "user",
                "InstallModes": ["interactive", "silent"],
                "UpgradeBehavior": "install",
                # The name of the entry under "Installed apps" in the registry.
                "ProductCode": "netlane",
                "Installers": [
                    {"Architecture": "x64", "InstallerUrl": url, "InstallerSha256": checksum(url)}
                ],
            }
            | last("installer"),
        ),
        ".locale.en-US": (
            "defaultLocale",
            first
            | {"PackageLocale": "en-US"}
            | COMMON
            | ENGLISH
            | {"Moniker": "netlane", "ReleaseNotesUrl": f"{HOME}/releases/tag/v{version}"}
            | last("defaultLocale"),
        ),
        ".locale.id-ID": (
            "locale",
            first | {"PackageLocale": "id-ID"} | COMMON | INDONESIAN | last("locale"),
        ),
    }
    publisher, package = IDENTIFIER.split(".")
    folder = ROOT / "target/winget/manifests" / publisher[0].lower() / publisher / package / version
    folder.mkdir(parents=True, exist_ok=True)
    for suffix, (kind, entries) in files.items():
        # Python would write Windows line ends on Windows, and the repository wants one kind.
        (folder / f"{IDENTIFIER}{suffix}.yaml").write_text(yaml(kind, entries), encoding="utf-8", newline="\n")
    print(folder)


if __name__ == "__main__":
    main()
