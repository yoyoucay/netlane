#!/usr/bin/env python3
"""Rebuilds profiles/servers.toml from the publishers' own hosts. Run it when addresses went stale."""

import json
import re
import socket
import sys
import urllib.request
from pathlib import Path

# Every game that uses Valve's relays gets the same list outside China.
VALVE = "https://api.steampowered.com/ISteamApps/GetSDRConfig/v1/?appid=440"

# Codes and places from https://www.epicgames.com/help/c-34254770/c-38015632/a22355516
FORTNITE = {
    "or": "Oregon (US)",
    "ncal": "Northern California (US)",
    "ia": "Iowa (US)",
    "tx": "Texas (US)",
    "mx": "Mexico",
    "oh": "Ohio (US)",
    "va": "Virginia (US)",
    "gb": "United Kingdom",
    "fr": "France",
    "de": "Germany",
    "sao": "Sao Paulo (Brazil)",
    "tok": "Tokyo (Japan)",
    "syd": "Sydney (Australia)",
    "bah": "Bahrain",
    "mum": "Mumbai (India)",
    "il": "Israel",
}

# Places as players see them in the gateway list:
# https://www.pathofexile.com/forum/view-thread/3785245
POE = {
    "dal": "Texas (US)",
    "wdc": "Washington, D.C. (US)",
    "sjc": "California (US)",
    "tor": "Canada (East)",
    "sao": "Sao Paulo (Brazil)",
    "ams": "Amsterdam",
    "lon": "London",
    "fra": "Frankfurt",
    "mil": "Milan",
    "par": "Paris",
    "mos": "Moscow",
    "zaf": "South Africa",
    "sng": "Singapore",
    "hkg": "Hong Kong",
    "tok": "Japan",
    "seo": "Seoul (South Korea)",
    "mel": "Australia",
    "nz": "Auckland (New Zealand)",
}


def valve():
    with urllib.request.urlopen(VALVE, timeout=30) as response:
        pops = json.load(response)["pops"]
    places = {}
    for pop in pops.values():
        # One place can have several sites and hosting companies. The first is enough to compare.
        place = re.sub(r"^Datapacket | - \w+| Koto City", "", pop["desc"])
        if pop.get("relays"):
            places.setdefault(place, pop["relays"][0]["ipv4"])
    return places


def resolve(places, pattern):
    found = {}
    for code, place in places.items():
        host = pattern.format(code)
        try:
            found[place] = socket.gethostbyname(host)
        except OSError as error:
            print(f"left out {host}: {error}", file=sys.stderr)
    return found


def main():
    lists = {
        "valve": (VALVE, valve()),
        "fortnite": (
            "ping-CODE.ds.on.epicgames.com",
            resolve(FORTNITE, "ping-{}.ds.on.epicgames.com"),
        ),
        "poe": (
            "CODE.speedtest.pathofexile.com",
            resolve(POE, "{}.speedtest.pathofexile.com"),
        ),
    }
    lines = ["# Written by tools/update-servers.py. Change that file instead."]
    for name, (source, places) in lists.items():
        if not places:
            sys.exit(f"no addresses for {name}; the old file was kept")
        lines += ["", f"# {source}", f"[{name}]"]
        lines += [f'"{place}" = "{address}"' for place, address in sorted(places.items())]
    target = Path(__file__).resolve().parent.parent / "profiles" / "servers.toml"
    target.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


main()
