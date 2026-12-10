"""Write the model's own chat template with thinking forced OFF (#611). mtmd-cli renders the jinja template with
thinking on by default, so Gemma 4 spends the answer budget on a "thought" channel; the review asked that no thinking text is emitted.
usage: make-nothink-template.py <model.gguf> <out.jinja>"""
import re
import struct
import sys

if len(sys.argv) != 3 or sys.argv[1] in ("--help", "-h"):
    print(__doc__.strip())
    sys.exit(0 if sys.argv[1:] in (["--help"], ["-h"]) else 2)

SIZES = {0: 1, 1: 1, 2: 2, 3: 2, 4: 4, 5: 4, 6: 4, 7: 1, 10: 8, 11: 8, 12: 8}
FMT = {0: "<B", 1: "<b", 2: "<H", 3: "<h", 4: "<I", 5: "<i", 6: "<f", 7: "<?", 10: "<Q", 11: "<q", 12: "<d"}


def read_string(f):
    (n,) = struct.unpack("<Q", f.read(8))
    return f.read(n).decode("utf-8", "replace")


def read_value(f, t):
    if t == 8:
        return read_string(f)
    if t == 9:
        (et,) = struct.unpack("<I", f.read(4))
        (n,) = struct.unpack("<Q", f.read(8))
        for _ in range(n):
            read_value(f, et)
        return None
    return struct.unpack(FMT[t], f.read(SIZES[t]))[0]


template = None
with open(sys.argv[1], "rb") as f:
    assert f.read(4) == b"GGUF"
    version, tensors, kvs = struct.unpack("<IQQ", f.read(20))
    for _ in range(kvs):
        key = read_string(f)
        (t,) = struct.unpack("<I", f.read(4))
        value = read_value(f, t)
        if key == "tokenizer.chat_template":
            template = value
            break
new, count = re.subn(r"\{%-\s*set enable_thinking = enable_thinking \| default\(false\)\s*-%\}", "{%- set enable_thinking = false -%}", template)
if count != 1:
    raise SystemExit(f"expected exactly one enable_thinking default line, found {count}")
open(sys.argv[2], "w", encoding="utf-8").write(new)
print("wrote", sys.argv[2], "with thinking forced off")
