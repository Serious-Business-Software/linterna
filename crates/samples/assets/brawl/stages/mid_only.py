"""Writes stages/<id>_mid.aseprite from stages/<id>.aseprite with every layer but `mid` hidden.

Knockabout draws each stage as three parallax layers. The back and floor are still PNGs, but the mid layer holds the
stage's ambient loop, so the game imports it through the engine's Aseprite import, which flattens only visible
layers. This copies the artist's file and clears the visible flag of the other layers; pixels, frames, tags and
timing are untouched. Run it after editing a stage: `python3 crates/samples/assets/brawl/stages/mid_only.py`.
"""

import pathlib
import struct

HERE = pathlib.Path(__file__).resolve().parent
LAYER_CHUNK = 0x2004
VISIBLE = 1


def mid_only(data: bytearray) -> list:
    frames = struct.unpack_from("<H", data, 6)[0]
    offset, kept = 128, []
    for _ in range(frames):
        frame_size, _magic, old_chunks = struct.unpack_from("<IHH", data, offset)
        chunks = struct.unpack_from("<I", data, offset + 12)[0] or old_chunks
        at = offset + 16
        for _ in range(chunks):
            size, kind = struct.unpack_from("<IH", data, at)
            if kind == LAYER_CHUNK:
                flags = struct.unpack_from("<H", data, at + 6)[0]
                length = struct.unpack_from("<H", data, at + 22)[0]
                name = data[at + 24 : at + 24 + length].decode()
                flags = flags | VISIBLE if name == "mid" else flags & ~VISIBLE
                struct.pack_into("<H", data, at + 6, flags)
                kept.append((name, bool(flags & VISIBLE)))
            at += size
        offset += frame_size
    return kept


for stage in ("market", "harbor"):
    data = bytearray((HERE / f"{stage}.aseprite").read_bytes())
    layers = mid_only(data)
    assert [n for n, v in layers if v] == ["mid"], layers
    (HERE / f"{stage}_mid.aseprite").write_bytes(bytes(data))
    print(f"wrote {stage}_mid.aseprite: {layers}")
