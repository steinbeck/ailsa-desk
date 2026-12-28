import json, platform, sys
try:
    import rdkit
    rd = rdkit.__version__
except Exception:
    rd = None
for line in sys.stdin:
    v = json.loads(line)["values"]
    print(json.dumps({"python": platform.python_version(), "machine": platform.machine(), "rdkit": rd, "sum": sum(v)}), flush=True)
