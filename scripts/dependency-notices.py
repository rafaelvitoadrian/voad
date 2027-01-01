"""Collect declared licenses and bundled notices for both release targets."""
import json
from pathlib import Path
import subprocess

packages = {}
for target in ("x86_64-pc-windows-gnu", "x86_64-unknown-linux-gnu"):
    data = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target
    ]))
    for package in data["packages"]:
        packages[package["id"]] = package

print("VOAD dependency inventory including build and optional packages")
print("Generated from Cargo.lock. See THIRD_PARTY_NOTICES.md for attribution and scope.")
texts = {}
for package in sorted(packages.values(), key=lambda p: (p["name"], p["version"])):
    name = package["name"]
    label = f"{name} {package['version']}"
    directory = Path(package["manifest_path"]).parent
    if not package["license"]:
        raise SystemExit(f"Missing license declaration for {label}")
    print(f"{label} | {package['license']} | {package['repository'] or ''}")
    files = [path for path in directory.iterdir() if path.name.lower().startswith(
        ("license", "licence", "notice", "copying", "unlicense"))]
    if name == "epaint_default_fonts":
        files.extend((directory / "fonts").glob("*.txt"))
    for path in sorted(files):
        if path.is_file() and not path.is_symlink():
            text = path.read_text(encoding="utf-8").strip()
            texts.setdefault(text, []).append(f"{label} / {path.name}")
for text, labels in texts.items():
    print("\n---\n" + "\n".join(labels) + "\n\n" + text)
