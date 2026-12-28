#!/usr/bin/env python3
"""Fetch single Bruker experiments out of nmrXiv project archives with HTTP range requests.

Nothing is committed to the repository; every file is checked against a SHA-256 below.

usnic-hmbc  Usnic acid, HMBC, 2048 x 2048. nmrXiv P166, doi:10.57992/nmrxiv.p166, CC-BY-4.0
dense-hmbc  Steroid intermediate, HMBC, 4096 x 2048. nmrXiv P98, doi:10.57992/nmrxiv.p98, CC0-1.0
"""
import hashlib, os, struct, sys, time, urllib.request, zlib

BASE = "https://s3.uni-jena.de/nmrxiv/production/archive/"
SETS = {
    "usnic-hmbc": (
        BASE + "47e5a4a5-6030-40fb-b256-73c7c84f1c0d/nmr-data-of-lichenic-acids-from-irish-cladonia-portentosa.zip",
        {  # name: (offset of the local header, packed size, sha256)
            "acqus": (370066320, 2400, "a9a1c293b48c8e55258a5b175af3f94571eee76df629167cb26235eec794ab45"),
            "acqu2s": (370065795, 385, "0c87d17df0ece17b2af0d9205af71319e64634fbe1f0f39d96785ba4c9ac483c"),
            "pdata/1/procs": (426363737, 931, "8fb778b51b69f250f204ff3415b72665cbea52f3fc5753e422f7518af085f313"),
            "pdata/1/proc2s": (426362701, 888, "c076c7d1b9829ce608fae44dea34ce0f54f1eec7a1832a175e4a933900a60ec9"),
            "pdata/1/2rr": (412290169, 14068030, "f914cad409988f025401e8933c722aeef9547b2c589daa562fc6344943ef1922"),
        },
    ),
    "dense-hmbc": (
        BASE + "a0aa70f1-fa8b-42d5-8083-4a39459caa6b/a-synthesis-of-1beta-hydroxytestosterone-a-metabolite-of-"
        "xenobiotic-cytochrome-p450-enzymes-beginning-with-a-borylation-of-androsta-14-diene-317-dione-draft-b0edd90e.zip",
        {
            "acqus": (553257906, 2639, "56886773395d0fa328ecf7216df7e666dc25b2cb975d145a797691aea7fb03f6"),
            "acqu2s": (553257325, 412, "c2723f2e4a18e18394d15adfb068f2b3e68f4836536a41e451b527624de84c88"),
            "pdata/1/procs": (607380796, 1060, "399d804da0a218dca80dc253c2ef0bbbe6059be845bb9ea71ddafb33b805d4af"),
            "pdata/1/proc2s": (607379608, 1011, "4bbcf1dfcf96fd2cc1ee7b478ac9a541fcbe2c048d70062b0c94bc69992c1bc2"),
            "pdata/1/2rr": (580350529, 27023542, "86103af58153675638ef740df90215c60fa6fbd8c0808572da78e05ae3f4fb1e"),
        },
    ),
}


def rng(url, a, b):
    for attempt in range(4):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "nmr-client/1.0", "Range": f"bytes={a}-{b}"})
            with urllib.request.urlopen(req, timeout=60) as r:
                return r.read()
        except OSError:
            if attempt == 3:
                raise
            time.sleep(3 * (attempt + 1))


def main(out):
    for name, (url, files) in SETS.items():
        for rel, (off, packed, sha) in files.items():
            dst = os.path.join(out, name, *rel.split("/"))
            if os.path.exists(dst) and hashlib.sha256(open(dst, "rb").read()).hexdigest() == sha:
                continue
            head = rng(url, off, off + 29)
            assert head[:4] == b"PK\3\4", "archive layout changed"
            n, e = struct.unpack("<HH", head[26:30])
            start = off + 30 + n + e
            data = zlib.decompress(rng(url, start, start + packed - 1), -15)
            assert hashlib.sha256(data).hexdigest() == sha, f"checksum mismatch: {name}/{rel}"
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            with open(dst, "wb") as f:
                f.write(data)
            print("fetched", name, rel, len(data))


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "cache"))
