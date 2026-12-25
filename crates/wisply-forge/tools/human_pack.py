#!/usr/bin/env python3
"""Pack the MakeHuman hm08 base (CC0, as shipped in naver/anny src/anny/data/mpfb2) into forge's
compact human asset `human.bin`: the mesh and every target zlib-compressed on their own, so that
a reader unpacks only the targets a person uses.

  python human_pack.py <mpfb2 data dir> <out human.bin>

Kept: the base mesh (body + eyes + hair/tights helper shells), UVs, the 53-bone game_engine rig
(joint positions as vertex means), its skin weights, the macro targets (gender/age/muscle/weight/
height/proportions/race) and the regional targets (face and body measures). Left out on purpose:
genital, expression and asymmetry targets. Units: metres, Y up, front +Z (MakeHuman dm * 0.1).
"""
import gzip, json, os, struct, sys, zlib

REGIONS = ["nose", "mouth", "eyes", "ears", "chin", "cheek", "forehead", "eyebrows", "head", "neck",
           "torso", "hip", "stomach", "buttocks", "arms", "legs", "hands", "feet"]
GROUPS = {"body": 0, "helper-l-eye": 1, "helper-r-eye": 2, "helper-hair": 3, "helper-tights": 4,
          "helper-skirt": 5}
SCALE = 0.1          # dm -> m
QUANT = 2000.0       # target offsets in 0.5 mm


def s(name):
    b = name.encode()
    return struct.pack("<B", len(b)) + b


def write(dst, base, targets):
    """`base` and the targets (name, vertices, bytes), each packed on its own behind an index."""
    zb = zlib.compress(base, 9)
    head = b"FHU2" + struct.pack("<III", len(base), len(zb), len(targets))
    body = [zb]
    for name, n, raw in targets:
        z = zlib.compress(raw, 9)
        head += s(name) + struct.pack("<HII", n, len(raw), len(z))
        body.append(z)
    with open(dst, "wb") as f:
        f.write(head + b"".join(body))
    return len(base) + sum(len(t[2]) for t in targets), len(head) + sum(map(len, body))


def read_obj(path):
    pos, uv, faces, groups = [], [], [], {}
    g = None
    for line in open(path, encoding="utf-8", errors="replace"):
        if line.startswith("v "):
            pos.append(tuple(float(x) * SCALE for x in line.split()[1:4]))
        elif line.startswith("vt "):
            uv.append(tuple(float(x) for x in line.split()[1:3]))
        elif line.startswith("g "):
            g = line.split(None, 1)[1].strip()
        elif line.startswith("f "):
            c = []
            for t in line.split()[1:]:
                p = t.split("/")
                c.append((int(p[0]) - 1, int(p[1]) - 1 if len(p) > 1 and p[1] else 0))
            groups.setdefault(g, []).append(len(faces))
            faces.append((g, c))
    return pos, uv, faces, groups


def varint(out, v):
    while True:
        b = v & 0x7F
        v >>= 7
        if v:
            out.append(b | 0x80)
        else:
            out.append(b)
            return


def zz(v):
    return (v << 1) ^ (v >> 63) if v < 0 else v << 1


def read_target(path):
    op = gzip.open if path.endswith(".gz") else open
    out = []
    with op(path, "rt", encoding="utf-8", errors="replace") as f:
        for line in f:
            t = line.split()
            if len(t) == 4 and not line.startswith("#"):
                out.append((int(t[0]), *(float(x) * SCALE for x in t[1:])))
    return out


def main():
    src, dst = sys.argv[1], sys.argv[2]
    pos, uv, faces, fgroups = read_obj(os.path.join(src, "3dobjs", "base.obj"))
    out = bytearray(b"FHUM" + struct.pack("<I", 1))
    # mesh
    out += struct.pack("<I", len(pos))
    for p in pos:
        out += struct.pack("<3f", *p)
    out += struct.pack("<I", len(uv))
    for t in uv:
        out += struct.pack("<2f", *t)
    kept = [(GROUPS[g], c) for g, c in faces if g in GROUPS]
    out += struct.pack("<I", len(kept))
    for gi, c in kept:
        c = list(c) + [(0xFFFF, 0)] * (4 - len(c)) if len(c) < 4 else c[:4]
        out += struct.pack("<B", gi)
        for v, t in c:
            out += struct.pack("<HH", v, t)
    # joint cubes: vertex sets of the joint-* groups
    jverts = {}
    for g, idx in fgroups.items():
        if g and g.startswith("joint-"):
            vs = sorted({v for fi in idx for v, _ in faces[fi][1]})
            jverts[g] = vs
    rig = json.load(open(os.path.join(src, "rigs", "standard", "rig.game_engine.json"), encoding="utf-8"))
    names = list(rig)
    out += struct.pack("<I", len(names))
    for n in names:
        b = rig[n]
        out += s(n) + struct.pack("<h", names.index(b["parent"]) if b["parent"] in names else -1)
        for end in ("head", "tail"):
            e = b[end]
            vs = e.get("vertex_indices") or jverts.get(e.get("cube_name", ""), [])
            if not vs:
                raise SystemExit("bone %s %s: no vertices" % (n, end))
            out += struct.pack("<H", len(vs)) + struct.pack("<%dH" % len(vs), *vs)
        out += struct.pack("<f", float(b.get("roll", 0.0)))
    w = json.load(open(os.path.join(src, "rigs", "standard", "weights.game_engine.json"), encoding="utf-8"))["weights"]
    for n in names:
        lst = w.get(n, [])
        out += struct.pack("<I", len(lst))
        for v, x in lst:
            out += struct.pack("<HH", int(v), max(0, min(65535, round(float(x) * 65535))))
    # targets
    tdir = os.path.join(src, "targets")
    files = []
    for sub in ("macrodetails", os.path.join("macrodetails", "height"), os.path.join("macrodetails", "proportions")):
        d = os.path.join(tdir, sub)
        files += [(f.split(".")[0], os.path.join(d, f)) for f in sorted(os.listdir(d)) if f.endswith(".target.gz")]
    for r in REGIONS:
        d = os.path.join(tdir, r)
        files += [(f.split(".")[0], os.path.join(d, f)) for f in sorted(os.listdir(d)) if f.endswith(".target.gz")]
    used = {v for _, c in kept for v, _ in c if v != 0xFFFF}
    for n in names:
        for end in ("head", "tail"):
            e = rig[n][end]
            used |= set(e.get("vertex_indices") or jverts.get(e.get("cube_name", ""), []))
    targets = []
    count = 0
    entries = 0
    for name, path in files:
        if "-baby" in name or "newborn" in name:
            continue
        t = []
        for e in read_target(path):
            q = [round(x * QUANT) for x in e[1:]]
            if e[0] in used and any(q):
                t.append((e[0], q))
        if not t:
            continue
        t.sort()
        count += 1
        entries += len(t)
        tb = bytearray()
        last = -1
        for v, _ in t:
            varint(tb, v - last - 1)
            last = v
        for k in range(3):
            for _, q in t:
                varint(tb, zz(q[k]))
        targets.append((name, len(t), bytes(tb)))
    raw, packed = write(dst, bytes(out), targets)
    print("verts=%d uvs=%d faces=%d bones=%d targets=%d entries=%d raw=%.1fMB packed=%.2fMB" % (
        len(pos), len(uv), len(kept), len(names), count, entries, raw / 1e6, packed / 1e6))


if __name__ == "__main__":
    main()
