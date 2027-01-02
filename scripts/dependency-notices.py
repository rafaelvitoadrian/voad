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
missing = []
# Include notices from embedded libraries, not just their Rust wrappers.
prefixes = ("license", "licence", "notice", "copying", "unlicense")
for package in sorted(packages.values(), key=lambda p: (p["name"], p["version"])):
    name = package["name"]
    label = f"{name} {package['version']}"
    directory = Path(package["manifest_path"]).parent
    if not package["license"]:
        raise SystemExit(f"Missing license declaration for {label}")
    print(f"{label} | {package['license']} | {package['repository'] or ''}")
    # Keep the local workspace out of recursive walks. It can contain private
    # build outputs, and the vendored driver has its own metadata entry.
    paths = directory.iterdir() if package["source"] is None else directory.rglob("*")
    files = [path for path in paths
             if (path.name.lower().startswith(prefixes) or path.parent.name.lower() == "licenses")
             and path.is_file() and not path.is_symlink()]
    if not any(path.parent == directory or path.parent == directory / "LICENSES" for path in files):
        vcs = directory / ".cargo_vcs_info.json"
        revision = json.loads(vcs.read_text(encoding="utf-8"))["git"]["sha1"] if vcs.is_file() else ""
        upstream = Path("docs/licenses") / f"{revision}.txt"
        if len(revision) == 40 and all(c in "0123456789abcdef" for c in revision) and upstream.is_file():
            notice = upstream.read_text(encoding="utf-8")
            if label in notice.splitlines()[0].split(", "):
                texts.setdefault(notice.strip(), []).append(f"{label} / upstream {revision}")
            else:
                missing.append(label)
        else:
            missing.append(label)
    if name == "epaint_default_fonts":
        files.extend((directory / "fonts").glob("*.txt"))
    for path in sorted(files):
        if path.is_file() and not path.is_symlink():
            text = path.read_text(encoding="utf-8").strip()
            texts.setdefault(text, []).append(f"{label} / {path.relative_to(directory).as_posix()}")
if missing:
    print("\nNo top-level license file or matching upstream notice. Review before distribution:")
    print("\n".join(missing))
for text, labels in texts.items():
    print("\n---\n" + "\n".join(labels) + "\n\n" + text)
