#!/usr/bin/env python3
"""Builds the embedded mapping tables from GeyserMC's bedrock resources.

Usage: gen_mappings.py <Geyser>/core/src/main/resources/bedrock <output dir>
"""
import gzip
import json
import struct
import sys
from pathlib import Path

SERVER = "26_70"
CLIENTS = ["26_40", "26_50", "26_60"]

# Used when a block added after the client's version has no same-named relative.
FAMILY_BASES = [
    ("_double_slab", "minecraft:stone_brick_double_slab"),
    ("_slab", "minecraft:stone_brick_slab"),
    ("_stairs", "minecraft:stone_brick_stairs"),
    ("_wall", "minecraft:stone_brick_wall"),
]
LAST_RESORT = "minecraft:stone"


class Nbt:
    def __init__(self, data):
        self.b = data
        self.i = 0

    def take(self, fmt):
        size = struct.calcsize(fmt)
        value = struct.unpack_from(fmt, self.b, self.i)[0]
        self.i += size
        return value

    def string(self):
        n = self.take(">H")
        value = self.b[self.i : self.i + n].decode("utf8")
        self.i += n
        return value

    def payload(self, tag):
        simple = {1: ">b", 2: ">h", 3: ">i", 4: ">q", 5: ">f", 6: ">d"}
        if tag in simple:
            return self.take(simple[tag])
        if tag == 7:
            n = self.take(">i")
            value = self.b[self.i : self.i + n]
            self.i += n
            return value
        if tag == 8:
            return self.string()
        if tag == 9:
            inner = self.take(">b")
            n = self.take(">i")
            return [self.payload(inner) for _ in range(n)]
        if tag == 10:
            out = {}
            while True:
                t = self.take(">b")
                if t == 0:
                    return out
                key = self.string()
                out[key] = self.payload(t)
        if tag == 11:
            return [self.take(">i") for _ in range(self.take(">i"))]
        if tag == 12:
            return [self.take(">q") for _ in range(self.take(">i"))]
        raise ValueError(f"unknown tag {tag}")


def load_nbt(path):
    raw = gzip.decompress(path.read_bytes())
    reader = Nbt(raw)
    tag = reader.take(">b")
    reader.string()
    return reader.payload(tag)


def load_palette(src, key):
    return load_nbt(src / f"block_palette.{key}.nbt")["blocks"]


def state_key(block):
    return tuple(sorted((k, str(v)) for k, v in block.get("states", {}).items()))


def build_remap(server_blocks, client_blocks):
    client_ids = {b["network_id"] for b in client_blocks}
    by_exact = {}
    by_name = {}
    for b in client_blocks:
        by_exact.setdefault((b["name"], state_key(b)), b["network_id"])
        by_name.setdefault(b["name"], []).append(b)

    def closest(name, states):
        candidates = by_name.get(name)
        if not candidates:
            return None
        wanted = set(states)
        best = max(candidates, key=lambda c: len(wanted & set(state_key(c))))
        return best["network_id"]

    fallback = closest(LAST_RESORT, ())
    if fallback is None:
        raise SystemExit(f"{LAST_RESORT} missing from the client palette")

    pairs = {}
    for b in server_blocks:
        if b["network_id"] in client_ids:
            continue
        states = state_key(b)
        target = closest(b["name"], states)
        if target is None:
            for suffix, base in FAMILY_BASES:
                if b["name"].endswith(suffix):
                    target = by_exact.get((base, states)) or closest(base, states)
                    break
        pairs[b["network_id"]] = target if target is not None else fallback
    return pairs


def main():
    src, out = Path(sys.argv[1]), Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    server_blocks = load_palette(src, SERVER)
    definitions = set(load_nbt(src / f"data_driven_blocks.{SERVER}.nbt"))
    for key in CLIENTS:
        client_blocks = load_palette(src, key)
        # Only exclude server definitions absent from this client's palette.
        excluded = definitions - {block["name"] for block in client_blocks}
        (out / f"excluded_blocks.{key}.txt").write_text(
            "".join(name + "\n" for name in sorted(excluded))
        )
        pairs = build_remap(server_blocks, client_blocks)
        blob = b"".join(struct.pack("<ii", a, b) for a, b in sorted(pairs.items()))
        (out / f"block_remap.{key}.bin").write_bytes(blob)

        items = json.loads((src / f"runtime_item_states.{key}.json").read_text())
        names = sorted({entry["name"] for entry in items})
        (out / f"items.{key}.txt").write_text("\n".join(names) + "\n")
        print(f"{key}: {len(pairs)} block states remapped, {len(names)} items")


if __name__ == "__main__":
    main()
