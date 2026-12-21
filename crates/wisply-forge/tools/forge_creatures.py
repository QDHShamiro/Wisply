#!/usr/bin/env python3
"""forge_creatures: build test creatures with Wisply Forge `creature` and let a judge score them.

  python forge_creatures.py judge --out DIR [--calls 3]

Every test creature is built with `--quality photo` (4-view preview) and `--quality game`.
Checks per creature: the body of the game GLB is watertight (every edge has exactly two
triangles after welding by position) and the game model stays within 15k triangles.
The judge (Claude Sonnet) scores the preview against the description, 0-10, median of 3.
An anchor (the horse judged as a T-Rex) must score <= 3, else the run is invalid.
The key is read from ~/.wisply/credits.claude.key, sent only to api.anthropic.com, never printed.
"""
import argparse, json, os, statistics, struct, subprocess, sys
from collections import Counter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from forge_real import Api, exe  # noqa: E402
from forge_people import ask_score, png_block  # noqa: E402

TESTS = [
    ("trex", "creature rex trex", "a Tyrannosaurus rex dinosaur"),
    ("raptor", "creature raptor raptor", "a Velociraptor-like raptor dinosaur"),
    ("longneck", "creature sauro longneck", "a long-necked sauropod dinosaur (Brachiosaurus / Diplodocus type)"),
    ("horse", "creature horse horse", "a horse"),
    ("dragon", "creature dragon dragon", "a winged fantasy dragon"),
]

JUDGE = """You judge 3D game creatures. IMAGE is a 2x2 preview of one 3D model (front, side, top, 3/4
view). TEXT says what it should be. Score 0-10 how convincingly the model shows that creature as
a game-ready 3D asset: recognisable silhouette and proportions, anatomy (head, jaw, legs, feet,
tail, neck), skin or coat, details (eyes, teeth, claws, horns, mane, wings). 10 = could ship in a
realistic game, 7 = clearly that creature with small flaws, 5 = recognisable but crude,
3 = barely, 0 = something else. Answer ONLY with JSON: {"score": N, "why": "one sentence"}"""


def glb_meshes(path):
    b = open(path, "rb").read()
    jl = struct.unpack_from("<I", b, 12)[0]
    j = json.loads(b[20:20 + jl])
    bin0 = 20 + jl + 8

    def acc(i):
        a = j["accessors"][i]
        v = j["bufferViews"][a["bufferView"]]
        o = bin0 + v.get("byteOffset", 0) + a.get("byteOffset", 0)
        n = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
        f = {5126: "f", 5123: "H", 5125: "I", 5121: "B"}[a["componentType"]]
        return struct.unpack_from("<%d%s" % (a["count"] * n, f), b, o)

    # LOD1, LOD2 ... are extra copies for distance, the budget is about LOD0
    lods = {n["mesh"] for n in j.get("nodes", []) if "mesh" in n and "_LOD" in n.get("name", "")
            and not n["name"].endswith("_LOD0")}
    out = []
    for mi, me in enumerate(j["meshes"]):
        if mi in lods:
            continue
        for p in me["primitives"]:
            name = j["materials"][p.get("material", 0)].get("name", "")
            out.append((name, acc(p["attributes"]["POSITION"]), acc(p["indices"])))
    return out


def watertight(pos, idx):
    """Same rule as mesh::closed_tris: welded by position, every directed edge has its reverse.
    Returns (closed, edges with more than two triangles)."""
    key = {}
    vid = []
    for i in range(0, len(pos), 3):
        k = (round(pos[i], 5), round(pos[i + 1], 5), round(pos[i + 2], 5))
        vid.append(key.setdefault(k, len(key)))
    directed = Counter()
    for t in range(0, len(idx), 3):
        a, b, c = vid[idx[t]], vid[idx[t + 1]], vid[idx[t + 2]]
        if a == b or b == c or a == c:
            continue
        for u, v in ((a, b), (b, c), (c, a)):
            directed[(u, v)] += 1
    closed = bool(directed) and all(directed[(v, u)] == n for (u, v), n in directed.items())
    pinch = sum(1 for (u, v), n in directed.items() if u < v and n + directed[(v, u)] > 2)
    return closed, pinch


def build(out, name, line):
    src = os.path.join(out, name + ".forge")
    with open(src, "w", encoding="utf-8") as f:
        f.write("model %s\n%s\n" % (name, line))
    res = {}
    for q in ("game", "photo"):
        glb = os.path.join(out, "%s_%s.glb" % (name, q))
        cmd = [exe(), "build", src, "-o", glb, "--quality", q]
        if q == "photo":
            cmd += ["--png", os.path.join(out, name + ".png")]
        r = subprocess.run(cmd, capture_output=True, text=True)
        ok = r.returncode == 0 and os.path.exists(glb)
        tris = 0
        tight = False
        pinch = 0
        if ok:
            ms = glb_meshes(glb)
            tris = sum(len(i) // 3 for _, _, i in ms)
            body = [m for m in ms if m[0].startswith("creature_")]
            w = [watertight(p, i) for _, p, i in body]
            tight = bool(w) and all(c for c, _ in w)
            pinch = sum(n for _, n in w)
        res[q] = {"ok": ok, "tris": tris, "watertight": tight, "pinch_edges": pinch if ok else 0, "err": r.stderr.strip()[-300:] if not ok else ""}
    return res


def judge(a):
    from PIL import Image
    os.makedirs(a.out, exist_ok=True)
    api = Api()
    rows = {}
    for name, line, desc in TESTS:
        r = build(a.out, name, line)
        png = os.path.join(a.out, name + ".png")
        s, ss, whys = ask_score(api, JUDGE, [{"type": "text", "text": "TEXT: " + desc},
                                             png_block(Image.open(png).convert("RGB"))], a.calls)
        r.update(score=s, scores=ss, why=whys[:1])
        rows[name] = r
        print("%-9s %4.1f %s game=%d tris tight=%s | %s" % (name, s, ss, r["game"]["tris"], r["game"]["watertight"],
                                                          (whys[0] if whys else "")[:220]), flush=True)
    anc, _, _ = ask_score(api, JUDGE, [{"type": "text", "text": "TEXT: " + TESTS[0][2]},
                                       png_block(Image.open(os.path.join(a.out, "horse.png")).convert("RGB"))], 1)
    mean = statistics.mean(r["score"] for r in rows.values())
    tight = all(r["game"]["watertight"] and r["photo"]["watertight"] for r in rows.values())
    budget = all(r["game"]["tris"] <= 15000 for r in rows.values())
    valid = anc <= 3
    print("anchor horse-as-trex: %.1f" % anc)
    print("mean %.2f min %.1f watertight=%s game<=15k=%s valid=%s cost=$%.3f" % (
        mean, min(r["score"] for r in rows.values()), tight, budget, valid, api.cost))
    with open(os.path.join(a.out, "creature_judge.json"), "w", encoding="utf-8") as f:
        json.dump({"rows": rows, "mean": mean, "anchor": anc, "valid": valid, "watertight": tight,
                   "budget": budget, "cost": api.cost}, f, indent=1)


def main():
    p = argparse.ArgumentParser()
    sp = p.add_subparsers(dest="cmd", required=True)
    j = sp.add_parser("judge")
    j.add_argument("--out", required=True)
    j.add_argument("--calls", type=int, default=3)
    a = p.parse_args()
    if a.cmd == "judge":
        judge(a)


if __name__ == "__main__":
    main()
