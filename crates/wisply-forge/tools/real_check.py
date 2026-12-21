#!/usr/bin/env python3
"""Checks for forge_real results.

  python real_check.py judge DIR [DIR ...] [--calls 3] [--out judge.json]
      Blind vision judge (Claude Sonnet): the photo and a render of the model from the fitted photo
      camera, scored 0-10 for similarity; the median of --calls calls counts. Two calibration pairs
      (photo of one object vs. the model of another) must score <= 3, else the run is invalid.
  python real_check.py watertight FILE.glb [...]
      Every mesh node of the GLB is closed (positions welded at 1 um: each directed edge has its reverse).

Stdlib only, plus PIL for cropping the render panel out of the --fit sheet. The key is read from
~/.wisply/credits.claude.key, sent only to api.anthropic.com and never printed.
"""
import base64, io, json, os, re, statistics, struct, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from forge_real import Api  # noqa: E402

JUDGE = """You are a strict judge of 3D reconstructions. IMAGE 1 is a photo of a real object. IMAGE 2 is a
render of a 3D model. Rate how well the 3D model reproduces THIS real object, 0-10:
10 = could pass as a scan of the same object; 8 = clearly the same object, shape, proportions, parts and
colours/materials match with only small differences; 6 = same object recognisable but clear shape or
part errors; 4 = same kind of object, but it looks like a different model of it; 2 = a different object
of a similar category; 0 = unrelated. Judge shape, proportions, parts, colours and materials, not the
background or lighting. Answer ONLY with JSON: {"score": <0-10>, "why": "<one short sentence>"}"""


def png_bytes(img):
    b = io.BytesIO()
    img.save(b, "PNG")
    return b.getvalue()


def block(data):
    mt = "image/png" if data[:4] == b"\x89PNG" else "image/jpeg"
    return {"type": "image", "source": {"type": "base64", "media_type": mt, "data": base64.b64encode(data).decode()}}


def load_pair(d):
    name = os.path.basename(os.path.normpath(d))
    return (name,) + sheet_pair(os.path.join(d, name + "_fit.png"))


def sheet_pair(path):
    """(photo png, render png) out of a --fit sheet."""
    from PIL import Image
    sheet = Image.open(path).convert("RGB")
    s = sheet.height if sheet.width >= 3 * sheet.height else sheet.width // 3
    render = sheet.crop((s, 0, 2 * s, s))
    photo = sheet.crop((0, 0, s, s))  # the square object frame of the photo (same crop as the render)
    return png_bytes(photo), png_bytes(render)


def score_sheet(api, path, calls=3):
    """Median judge score (1-10) of a --fit sheet."""
    return ask(api, *sheet_pair(path), calls)


def ask(api, photo, render, calls):
    scores, whys = [], []
    for _ in range(calls):
        t = api.ask(JUDGE, [{"type": "text", "text": "IMAGE 1 (photo):"}, block(photo),
                            {"type": "text", "text": "IMAGE 2 (3D model render):"}, block(render)], max_tokens=200)
        m = re.search(r"\{.*\}", t, re.S)
        try:
            j = json.loads(m.group(0)) if m else {}
            scores.append(float(j.get("score")))
            whys.append(str(j.get("why", ""))[:160])
        except Exception:
            continue
    return (statistics.median(scores) if scores else 0.0), scores, whys


def judge(dirs, calls, out):
    api = Api()
    pairs = [load_pair(d) for d in dirs]
    res = {"items": [], "anchors": []}
    for name, photo, render in pairs:
        med, sc, why = ask(api, photo, render, calls)
        res["items"].append({"name": name, "score": med, "scores": sc, "why": why})
        print("%-12s %.1f %s  %s" % (name, med, sc, why[0] if why else ""), flush=True)
    if len(pairs) >= 3:
        for i in (0, 1):
            a, b = pairs[i], pairs[(i + len(pairs) // 2) % len(pairs)]
            med, sc, why = ask(api, a[1], b[2], calls)
            res["anchors"].append({"photo": a[0], "render": b[0], "score": med, "scores": sc})
            print("anchor %s vs %s: %.1f" % (a[0], b[0], med), flush=True)
    res["mean"] = round(sum(i["score"] for i in res["items"]) / max(1, len(res["items"])), 2)
    res["valid"] = all(a["score"] <= 3 for a in res["anchors"])
    res["cost"] = round(api.cost, 4)
    print("mean %.2f valid=%s cost=$%.3f" % (res["mean"], res["valid"], api.cost))
    if out:
        with open(out, "w", encoding="utf-8") as f:
            json.dump(res, f, indent=1)
    return res


# ------------------------------------------------------------------ GLB watertight
def glb_meshes(path):
    data = open(path, "rb").read()
    assert data[:4] == b"glTF", "not a GLB"
    jl = struct.unpack_from("<I", data, 12)[0]
    js = json.loads(data[20:20 + jl])
    bl = struct.unpack_from("<I", data, 20 + jl)[0]
    binc = data[28 + jl:28 + jl + bl]

    def acc(i):
        a = js["accessors"][i]
        v = js["bufferViews"][a["bufferView"]]
        off = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        n = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
        fmt = {5126: "f", 5125: "I", 5123: "H", 5121: "B"}[a["componentType"]]
        sz = struct.calcsize(fmt)
        stride = v.get("byteStride", sz * n)
        return [struct.unpack_from("<" + fmt * n, binc, off + k * stride) for k in range(a["count"])]

    out = []
    for node in js.get("nodes", []):
        if "mesh" not in node:
            continue
        pos, tris = [], []
        for p in js["meshes"][node["mesh"]]["primitives"]:
            o = len(pos)
            pos += acc(p["attributes"]["POSITION"])
            idx = [i[0] for i in acc(p["indices"])]
            tris += [(idx[k] + o, idx[k + 1] + o, idx[k + 2] + o) for k in range(0, len(idx) - 2, 3)]
        out.append((node.get("name", "?"), pos, tris))
    return out


def closed(pos, tris):
    key = {}
    ids = []
    for p in pos:
        k = tuple(round(c * 1e6) for c in p)
        ids.append(key.setdefault(k, len(key)))
    edges = {}
    for t in tris:
        a, b, c = ids[t[0]], ids[t[1]], ids[t[2]]
        if a == b or b == c or c == a:
            continue
        for e in ((a, b), (b, c), (c, a)):
            edges[e] = edges.get(e, 0) + 1
    bad = sum(1 for (a, b), n in edges.items() if edges.get((b, a), 0) != n)
    return bad


def watertight(files):
    ok_all = True
    for f in files:
        rows = glb_meshes(f)
        bad = [(n, closed(p, t)) for n, p, t in rows]
        bad = [(n, b) for n, b in bad if b]
        ok = not bad
        ok_all &= ok
        print("%s %s nodes=%d%s" % ("ok  " if ok else "OPEN", os.path.basename(f), len(rows),
                                    "" if ok else " open edges: " + ", ".join("%s=%d" % x for x in bad)))
    return ok_all


def main():
    a = sys.argv[1:]
    if not a or a[0] not in ("judge", "watertight"):
        sys.exit(__doc__)
    if a[0] == "watertight":
        sys.exit(0 if watertight(a[1:]) else 1)
    calls, out, dirs = 3, "", []
    i = 1
    while i < len(a):
        if a[i] == "--calls":
            calls = int(a[i + 1]); i += 2
        elif a[i] == "--out":
            out = a[i + 1]; i += 2
        else:
            dirs.append(a[i]); i += 1
    judge(dirs, calls, out)


if __name__ == "__main__":
    main()
