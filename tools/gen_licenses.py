#!/usr/bin/env python3
"""Print the license texts of all crates linked into the program for one target.

Usage: tools/gen_licenses.py TARGET > LICENSES-CRATES.txt

The release packages contain the output, because most licenses ask for their text to go along with
the program. Fails if a crate has no license file and no known license name.
"""
import json
import pathlib
import subprocess
import sys


def cargo(*arguments):
    """The output of a cargo command."""
    return subprocess.run(["cargo", *arguments], check=True, capture_output=True, encoding="utf-8").stdout


target = sys.argv[1]
sys.stdout.reconfigure(encoding="utf-8", newline="\n")
listed = cargo("tree", "-p", "ferrumd", "-e", "normal", "--target", target, "--prefix", "none", "-f", "{p}")
linked = {tuple(line.split()[:2]) for line in listed.splitlines() if line}
packages = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", target))["packages"]
print("FerruMD contains the following crates.")
for package in sorted(packages, key=lambda p: p["name"]):
    if (package["name"], "v" + package["version"]) not in linked or package["source"] is None:
        continue
    folder = pathlib.Path(package["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir()
                   if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")))
    if not files and not package["license"]:
        sys.exit(f"{package['name']} has no license")
    print("\n" + "=" * 80)
    print(package["name"], package["version"], "-", package["license"] or "see below")
    print(package["repository"] or "")
    for file in files:
        print(f"\n--- {file.name}\n")
        print(file.read_text(encoding="utf-8", errors="replace").strip())
