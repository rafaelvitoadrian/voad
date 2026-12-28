"""Verify the VOAD inventory. Pass --parse with the reference dfm_parser on PYTHONPATH."""
import argparse
import csv
import hashlib
from collections import defaultdict
from pathlib import Path

DOCS = Path(__file__).resolve().parents[1] / "docs"


def records(name):
    with (DOCS / name).open(encoding="utf8", newline="") as stream:
        yield from csv.DictReader(stream, delimiter="\t", quoting=csv.QUOTE_NONE)


def flatten(root):
    stack = [(0, root)]
    result = {}
    while stack:
        parent, obj = stack.pop()
        index = len(result) + 1
        result[index] = (parent, obj)
        stack.extend((index, child) for child in reversed(obj["children"]))
    return result


def check(path, form, controls, events, parse):
    name = path.stem
    if hashlib.sha256(path.read_bytes()).hexdigest() != form["sha256"]:
        raise ValueError(f"{name} has changed")
    if len(controls) != int(form["nodes"]) or controls[1]["name"] != form["root"]:
        raise ValueError(f"{name} root or control count differs")
    if parse:
        from dfm_parser import parse_dfm

        nodes = flatten(parse_dfm(path))
        if len(nodes) != len(controls):
            raise ValueError(f"{name} parsed node count differs")
        for i, (parent, obj) in nodes.items():
            fields = {
                "parent": str(parent),
                "name": obj["name"] or "-",
                "class": obj["class"],
            }
            for key in ("Action", "ImageIndex", "ShortCut"):
                fields[key] = str(obj["props"].get(key, "-"))
            for field, value in fields.items():
                if value != controls[i][field]:
                    raise ValueError(f"{name} control {i} differs at {field}")
    for event in events:
        i = int(event["node"])
        if controls[i]["name"] != event["control"]:
            raise ValueError(f"{name} unknown event target for {event['handler']}")
        if parse:
            props = nodes[i][1]["props"]
            key = event["event"]
            # An explicit nil assignment is recorded as "None", not an active handler.
            if key not in props or str(props[key]) != event["handler"]:
                raise ValueError(f"{name} control {i} differs at {key}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="Directory with original .dfm files")
    parser.add_argument("--parse", action="store_true", help="Also compare original properties")
    args = parser.parse_args()
    forms = {r["dfm"]: r for r in records("toad_forms.tsv")}
    if set(forms) != {p.stem for p in args.directory.glob("*.dfm")}:
        raise ValueError("DFM file set differs from toad_forms.tsv")
    nodes = defaultdict(dict)
    for row in records("toad_components.tsv"):
        form = row["dfm"]
        node, parent = int(row["id"]), int(row["parent"])
        if (form not in forms or node != len(nodes[form]) + 1
                or not 0 <= parent < node or (parent == 0) != (node == 1)):
            raise ValueError(f"{form} control {node} has an invalid index or parent")
        nodes[form][node] = row
    events = defaultdict(list)
    for event in records("toad_rea_handlers.tsv"):
        if event["dfm"] not in forms:
            raise ValueError(f"Unknown event form {event['dfm']}")
        events[event["dfm"]].append(event)
    for name, form in forms.items():
        check(args.directory / (name + ".dfm"), form, nodes[name], events[name], args.parse)
    print(f"{len(forms)} DFM hashes, {sum(map(len, nodes.values()))} controls, "
          f"{sum(map(len, events.values()))} event references")


if __name__ == "__main__":
    main()
