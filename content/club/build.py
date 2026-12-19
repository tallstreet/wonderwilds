#!/usr/bin/env python3
"""Merge the authored Rescue Club parts into bundled.v1.json for the server.

The server-side bundle keeps gameplay fields only: rendering geometry (props,
roads, water) stays in the per-scene files the frontend paints from, and the
retired client-side mini-game definitions are not part of server content.
"""
import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent
OUT = ROOT / "bundled.v1.json"

SCENE_FIELDS = {"id", "name", "region", "spawn", "arrivals", "entities", "shortcuts"}
ENTITY_FIELDS = {"id", "kind", "x", "y", "to", "item", "name", "label", "role", "sprite", "dialogue"}
MISSION_DROP = {"activity"}


def load(name):
    return json.loads((ROOT / name).read_text(encoding="utf-8"))


def build():
    club = load("club.v1.json")
    scenes = {}
    for path in sorted((ROOT / "scenes").glob("*.json")):
        scene = json.loads(path.read_text(encoding="utf-8"))
        slim = {key: value for key, value in scene.items() if key in SCENE_FIELDS}
        slim["entities"] = [
            {key: value for key, value in entity.items() if key in ENTITY_FIELDS}
            for entity in scene.get("entities", [])
        ]
        scenes[scene["id"]] = slim
    missions = []
    for path in sorted((ROOT / "missions").glob("*.json")):
        mission = json.loads(path.read_text(encoding="utf-8"))
        for key in MISSION_DROP:
            mission.pop(key, None)
        missions.append(mission)
    training = {"xp": club["training"]["xp"], "title": club["training"]["title"]}
    return {
        "version": "1.0.0",
        "startScene": club["startScene"],
        "starterFriend": club["starterFriend"],
        "patchItem": club["patchItem"],
        "pickupXp": club["pickupXp"],
        "giftXp": club["giftXp"],
        "levelXp": club["levelXp"],
        "stages": club["stages"],
        "companions": club["companions"],
        "items": club["items"],
        "training": training,
        "scenes": scenes,
        "missions": sorted(missions, key=lambda mission: (mission["order"], mission["id"])),
    }


def main():
    bundled = json.dumps(build(), indent=2, ensure_ascii=False, sort_keys=False) + "\n"
    if "--check" in sys.argv:
        existing = OUT.read_text(encoding="utf-8") if OUT.exists() else ""
        if existing != bundled:
            print("content/club/bundled.v1.json is out of date; run build.py", file=sys.stderr)
            return 1
        print("content/club/bundled.v1.json is up to date")
        return 0
    OUT.write_text(bundled, encoding="utf-8")
    print(f"wrote {OUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
