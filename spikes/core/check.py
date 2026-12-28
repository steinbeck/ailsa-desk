#!/usr/bin/env python3
"""Drive the core over stdio and hold its output against nmrglue. Usage: check.py CORE DATA_DIR [LSD]"""
import json, struct, subprocess, sys, time
import nmrglue as ng, numpy as np

core, data = sys.argv[1:3]
p = subprocess.Popen([core], stdin=subprocess.PIPE, stdout=subprocess.PIPE)

def call(i, method, **params):
    b = json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": params}).encode()
    p.stdin.write(struct.pack("<IB", len(b), 0) + b); p.stdin.flush()
    blob = None
    while True:
        n, k = struct.unpack("<IB", p.stdout.read(5)); buf = p.stdout.read(n)
        if k: blob = buf[4:]; continue
        m = json.loads(buf)
        if m.get("id") == i: return m.get("result", m.get("error")), blob

print(call(1, "core.hello")[0])
for i, name in enumerate(("usnic-hmbc", "dense-hmbc")):
    t = time.time(); meta, blob = call(10 + i, "bruker.open2d", path=f"{data}/{name}"); dt = time.time() - t
    ref = ng.bruker.read_pdata(f"{data}/{name}/pdata/1")[1]
    a = np.frombuffer(blob, "<f4"); w, h = meta["levels"][0]
    same = np.array_equal(a[: w * h].reshape(h, w), ref.astype("f4"))
    top = a[-1]; assert abs(top) == np.abs(ref).max().astype("f4")
    print(name, meta["levels"][0], "equals nmrglue:", same, f"core {meta['totalMs']:.0f} ms, with pipe {dt*1e3:.0f} ms, {len(blob)>>20} MiB")
    assert same
print(call(20, "python.call", python=sys.executable, values=[1, 2, 39.5])[0], call(21, "python.call")[0])
print(call(22, "lsd.run", **({"lsd": sys.argv[3]} if len(sys.argv) > 3 else {}))[0])
print(call(23, "bruker.open2d", path="/nonexistent")[0], call(24, "nope")[0])
p.stdin.close(); print("exit", p.wait(5))
