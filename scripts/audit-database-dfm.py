#!/usr/bin/env python3
"""Inventory Database controls from the verified Toad reference archive."""
import argparse
import csv
import hashlib
import importlib.util
import json
from pathlib import Path
import tarfile


def walk(node, parent=""):
    path = f"{parent}/{node['name']}" if parent else node["name"]
    yield path, node
    for child in node.get("children", []):
        yield from walk(child, path)


def write_tsv(path, columns, rows):
    with path.open("w", newline="") as stream:
        writer = csv.DictWriter(stream, columns, delimiter="\t", lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("reference_directory", type=Path)
    options = args.parse_args()
    repo = Path(__file__).resolve().parents[1]
    reference = options.reference_directory
    spec = importlib.util.spec_from_file_location("dfm_parser", reference / "dfm_parser.py")
    parser = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(parser)
    menu = list(csv.DictReader((repo / "docs/toad_database_menu_inventory.tsv").open(), delimiter="\t"))
    tabs = {row["component"]: row for row in csv.DictReader((repo / "docs/toad_tool_tabs.tsv").open(), delimiter="\t")}
    additional = {
        "mProcedureEditor": "TFORMTOADEDITOR", "Objects1": "TFRMOBJECTS",
        "TableSpaces1": "TFRMTABLESPACES", "HealthCheck1": "TDBHEALTHCHECKFORM",
        "dxBarButton8": "TDBROWSERFORM", "dxBarButton14": "TSESSIONBROWSERFORM",
    }
    form_icons = {entry["component"]: entry for entry in json.loads((repo / "assets/toad/icons/forms/manifest.json").read_text())}
    controls, features = [], []
    with tarfile.open(reference / "toad_1085_dfms.tar.gz") as archive:
        members = {member.name: member for member in archive.getmembers()}
        for item in menu:
            if item["route"] == "Branch":
                continue
            tool = item["component"]
            mapping = tabs.get(tool, {})
            source = mapping.get("reference_dfm", "")
            if tool in additional:
                source = "dfms/" + additional[tool] + ".dfm"
            # The modal is a dependency of Oracle Parameters, not another document tab.
            sources = [source] if source in members else []
            if tool == "OracleParameters1":
                sources.append("dfms/TFRMORAINITUPDATE.dfm")
            count, events, pages = 0, [], []
            for source in sources:
                data = archive.extractfile(members[source]).read()
                digest = hashlib.sha256(data).hexdigest()
                expected = mapping.get("reference_sha256") if source == mapping.get("reference_dfm") else None
                if expected and digest != expected:
                    raise ValueError(f"Reference checksum differs: {source}")
                reader = parser.DFMReader(data)
                if data[:4] != b"TPF0":
                    raise ValueError(f"Not a binary DFM: {source}")
                reader.pos = 4
                tree = reader.read_object()
                for path, node in walk(tree):
                    props, kind = node["props"], node["class"]
                    handlers = {key: value for key, value in props.items() if key.startswith("On")}
                    interactive = handlers or any(part in kind.lower() for part in (
                        "button", "action", "edit", "memo", "combo", "check", "radio",
                        "grid", "column", "menu", "tabsheet", "pagecontrol", "splitter", "treeview", "listbox",
                    ))
                    if not interactive:
                        continue
                    count += 1
                    caption = str(props.get("Caption", props.get("Hint", ""))).replace("\r", " ").replace("\n", " ")
                    if "tabsheet" in kind.lower():
                        pages.append(caption)
                    if handlers and caption:
                        events.append(caption.replace("&", ""))
                    controls.append({
                        "component": tool, "menu_path": item["path"], "dfm": source,
                        "sha256": digest, "control_path": path, "class": kind, "caption": caption,
                        "properties": json.dumps(props, ensure_ascii=False, sort_keys=True),
                        "handlers": json.dumps(handlers, sort_keys=True),
                        "parity": "unverified", "reason": "Static declaration; requires control/action mapping and runtime scenario. Inherited and dynamic controls may add requirements.",
                    })
            features.append({
                "component": tool, "menu_path": item["path"], "route": item["route"],
                "source_forms": " | ".join(sources), "reference_control_count": count,
                "reference_pages": " | ".join(pages),
                "reference_actions": " | ".join(dict.fromkeys(events)),
                "menu_image_index": item["image_index"] or "not declared",
                "menu_image_mapping": "implemented; static source and PNG hash tests" if item["image_index"] else "no invented menu image",
                "window_image_source": form_icons[tool]["dfm"] + " / Icon.Data" if tool in form_icons else "action image fallback if declared; inherited form image unverified",
                "implemented_scope": item["coverage"],
                "full_skill_compliance": "not established",
                "required_evidence": "Map every control and conditional flow; compare desktop states with Toad; verify applicable operations on Oracle and external dependencies.",
            })
    write_tsv(repo / "docs/toad_database_skill_audit.tsv", list(features[0]), features)
    write_tsv(repo / "docs/toad_database_controls.tsv", list(controls[0]), controls)
    print(f"Audited {len(features)} menu actions; inventoried {len(controls)} static control declarations.")
    print("These counts establish inventory coverage, not functional parity.")


if __name__ == "__main__":
    main()
