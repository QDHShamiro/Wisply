#!/usr/bin/env python3
"""forge_people: rebuild people with Wisply Forge `human`, from a photo, from text, or both.

  python forge_people.py make --photo IMG --name anna --out DIR [--text "hint"] [--rounds 2]
  python forge_people.py make --text "a tall old man in a grey suit" --name bob --out DIR
  python forge_people.py judge DIR [DIR ...] [--out judge.json]
  python forge_people.py unity UNITY_EXE DIR [DIR ...]
  python forge_people.py face DIR [DIR ...]

make: Claude Sonnet looks at the photo (and/or reads the text) and writes one `human` line plus
`morph` lines. wisply-forge builds it twice: `--quality game` (<= 15k tris, Humanoid rig) and
`--quality photo` (full mesh, 1024 px preview). A judge scores the photo-quality front render
against the photo (or the text); the model sees render + critique and revises; the best is kept.
judge: blind median score per person; two anchors (photo of one person vs the model of another)
must score <= 3, else the run is invalid.
unity: imports every DIR/NAME_game.fbx into a throwaway Unity project as Humanoid and compares
the measured height with the `height=` of the source.

Only people from free test photos (CC0 / public domain) or photos their owner gives; no celebrities.
The key is read from ~/.wisply/credits.claude.key, sent only to api.anthropic.com and never printed.
"""
import argparse, io, json, os, re, statistics, subprocess, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from forge_real import Api, CRATE, exe, image_block, run, strip_fences  # noqa: E402

MAKE = """You build a 3D game character of a real person with Wisply Forge. Write a .forge file with
exactly: `model NAME`, then one `human NAME ...` line, then up to 30 `morph <name> <-1..1>` lines.
Nothing else (no parts, no photo line, no comments).

{human}

Morph names (each takes -1..1; 0.3-0.7 is a clear change): {morphs}

Rules:
- Match what you see: sex, age, build (muscle/weight), proportions, skin tone, hair style and colour,
  clothing kinds and colours, shoe colour, beard, hat, glasses. Pick the nearest clothing kind: a
  suit = top=jacket (top=frock for a coat ending at mid-thigh, e.g. 19th century suits; top=coat for a knee-long overcoat) + bottom=pants, with inner= shirt colour and
  tie= if one shows; a floor-long full skirt or crinoline = bottom=gown (top=longsleeve); an ankle-long
  skirt = longskirt; denim = jeans (tight denim or leggings = skinny); a top that bares the midriff = crop;
  an open casual jacket without a tie = jacket; a knit cap = hat=beanie. Hair: big curly or afro
  hair = curly; open hair to the chin or shoulders = shoulder; open hair below the shoulders = long;
  hair tied back in a tail = ponytail; a single plait = braid; a knot on top = bun.
  Shoes: shoes=sneaker|dress|boot|flat|shoe:#hex (sneaker = trainers with a white sole; dress = smooth
  leather; boot = up the calf; flat = ballet flats). Worn things that show: a chain or pendant =
  necklace=#hex (add :long if it reaches the chest), a ribbon bow = bow=#hex (in the hair) or
  bow=neck:#hex (at the collar), a shoulder or crossbody bag = bag=#hex.
  Visible trims: a high or white collar = collar=#hex, white sleeve cuffs = cuffs=#hex, a belt or
  waistband = belt=#hex.
  A visible fabric pattern goes after the colour: top=coat:#2a2a30:pinstripe (also plaid, denim, knit,
  linen, leather), e.g. bottom=jeans:#6f8fb8:denim.
- Colours are the cloth's own colour: take them from the middle tone of a garment, not from its
  highlights (sunlit tan suede is a mid brown like #7a5236, not a mustard yellow).
- A black-and-white or sepia photo: choose plausible real colours for the period (dark wool, black
  silk, white collar), not grey.
- Height in metres: a photo has no scale, so use the typical height for that sex and age (women
  1.60-1.70, men 1.72-1.85) unless the text gives one.
- arms = angle below horizontal of the upper arms as in the photo (hanging at the sides ~ 75-85).
- Always clothed: a top and a bottom, or a dress.
- Use morphs for what the options miss: face shape, nose, jaw, neck, shoulder width, belly, hips.
Answer with ONLY the .forge source."""

REVISE = """Your character was built. IMAGE 1 is {what}. IMAGE 2 is the render (front, side, top, 3/4).
A judge gave {score}/10: "{why}"
List the 3-6 biggest differences (build, proportions, hair, clothes, colours, face), then write
`=== FORGE ===` and the full improved .forge source (same rules as before)."""

JUDGE = """You are a strict judge of 3D character likeness. IMAGE 1 is a photo of a real person. IMAGE 2
is a render of a 3D game character. Rate how well the character reproduces THIS person, 0-10:
10 = unmistakably the same person in the same outfit; 8 = same sex, age, build, proportions, skin
tone, hair style and colour, and the same clothing kinds and colours, with only small differences;
6 = the same kind of person, but clear errors in clothes, hair, colours or build; 4 = a different
person of the same sex in a different outfit; 2 = a different sex or age group; 0 = unrelated.
Ignore pose, background, lighting, and the colour cast or grain of old photos.
Answer ONLY with JSON: {"score": <0-10>, "why": "<one short sentence>"}"""

TJUDGE = """You are a strict judge of 3D characters made from a description. TEXT describes a person. The
IMAGE is a render of a 3D game character. Rate how well the character matches the description, 0-10:
10 = every stated detail matches; 8 = sex, age, build, hair, clothing kinds and colours all match
with small differences; 6 = recognisably meant, but clear errors; 4 = several stated details wrong;
2 = a different kind of person; 0 = unrelated. Ignore pose, background and lighting.
Answer ONLY with JSON: {"score": <0-10>, "why": "<one short sentence>"}"""


def human_guide():
    g = open(os.path.join(CRATE, "grammar.md"), encoding="utf-8").read()
    g += open(os.path.join(CRATE, "grammar", "human.md"), encoding="utf-8").read()
    m = re.search(r"## Human.*?(?=\n## |\Z)", g, re.S)
    return m.group(0).strip() if m else ""


def morphs():
    return subprocess.run([exe(), "morphs"], capture_output=True, text=True).stdout.strip()


def png_block(img):
    b = io.BytesIO()
    img.save(b, "PNG")
    return image_block_bytes(b.getvalue())


def image_block_bytes(data):
    import base64
    return {"type": "image", "source": {"type": "base64", "media_type": "image/png",
                                        "data": base64.b64encode(data).decode()}}


def front(png):
    """The FRONT tile of a 2x2 preview."""
    from PIL import Image
    im = Image.open(png).convert("RGB")
    h = im.height // 2
    return im.crop((0, 0, h, h))


def photo_view(path, maxw=768):
    from PIL import Image
    im = Image.open(path).convert("RGB")
    im.thumbnail((maxw, maxw))
    return im


def ask_score(api, prompt, content, calls=3):
    scores, whys = [], []
    for _ in range(calls):
        t = api.ask(prompt, content, max_tokens=200)
        m = re.search(r"\{.*\}", t, re.S)
        try:
            j = json.loads(m.group(0)) if m else {}
            scores.append(float(j.get("score")))
            whys.append(str(j.get("why", ""))[:200])
        except Exception:
            continue
    return (statistics.median(scores) if scores else 0.0), scores, whys


def score(api, photo, text, png, calls=3):
    r = front(png)
    if photo:
        c = [{"type": "text", "text": "IMAGE 1 (photo):"}, png_block(photo_view(photo)),
             {"type": "text", "text": "IMAGE 2 (3D character render):"}, png_block(r)]
        return ask_score(api, JUDGE, c, calls)
    c = [{"type": "text", "text": "TEXT: " + text}, png_block(r)]
    return ask_score(api, TJUDGE, c, calls)


FACEBOX = """IMAGE is a photo of a person. Give the box of the face (hairline to chin, ear to ear) as
fractions of the image width and height. Answer ONLY with JSON: {"box": [x0, y0, x1, y1]}"""

POINTS = """IMAGE is a close-up of a face, %d x %d pixels, with a grid line every 32 pixels (numbers are
pixel positions). Give the pixel position of the centre of the left pupil (the one on the image left),
the right pupil, and the middle of the mouth (where the lips meet). Answer ONLY with JSON:
{"left": [x, y], "right": [x, y], "mouth": [x, y]}"""


def jget(t):
    m = re.search(r"\{.*\}", t, re.S)
    try:
        return json.loads(m.group(0)) if m else {}
    except Exception:
        return {}


def landmarks(api, photo):
    """Eye and mouth points of the face in `photo` as fractions (lx, ly, rx, ry, mx, my), or None:
    the vision model finds the face box, then marks the points on a zoomed crop with a pixel grid."""
    from PIL import Image, ImageDraw
    im = Image.open(photo).convert("RGB")
    W, H = im.size
    b = jget(api.ask(FACEBOX, [png_block(photo_view(photo))], max_tokens=100)).get("box")
    if not b or len(b) != 4:
        return None
    cx, cy = (b[0] + b[2]) / 2 * W, (b[1] + b[3]) / 2 * H
    half = max((b[2] - b[0]) * W, (b[3] - b[1]) * H) * 0.75
    x0, y0 = cx - half, cy - half
    n = 512
    crop = im.crop((int(x0), int(y0), int(x0 + 2 * half), int(y0 + 2 * half))).resize((n, n), Image.LANCZOS)
    d = ImageDraw.Draw(crop)
    for k in range(32, n, 32):
        c = (255, 0, 0) if k % 128 == 0 else (150, 40, 40)
        d.line([(k, 0), (k, n)], fill=c)
        d.line([(0, k), (n, k)], fill=c)
        if k % 128 == 0:
            d.text((k + 2, 2), str(k), fill=(255, 255, 0))
            d.text((2, k + 2), str(k), fill=(255, 255, 0))
    p = jget(api.ask(POINTS % (n, n), [png_block(crop)], max_tokens=150))
    try:
        pts = [p["left"], p["right"], p["mouth"]]
        f = []
        for x, y in pts:
            f += [(x0 + float(x) / n * 2 * half) / W, (y0 + float(y) / n * 2 * half) / H]
    except Exception:
        return None
    (lx, ly, rx, ry, mx, my) = f
    ipd = ((rx - lx) * W) ** 2 + ((ry - ly) * H) ** 2
    em = ((mx - (lx + rx) / 2) * W) ** 2 + ((my - (ly + ry) / 2) * H) ** 2
    if ipd <= 4 or not (0.8 <= (em / ipd) ** 0.5 <= 1.8) or my < (ly + ry) / 2 or not all(0 <= v <= 1 for v in f):
        return None
    return [round(v, 4) for v in f]


def with_face(src, face):
    """Put `face=photo1.png@...` on the human line (replacing an old one)."""
    if not face:
        return src
    opt = "face=photo1.png@" + ",".join("%g" % v for v in face)
    out = []
    for l in src.splitlines():
        if re.match(r"\s*human\b", l):
            l = re.sub(r"\s+face=\S+", "", l)
            parts = l.split(None, 2)
            l = " ".join(parts[:2] + [opt] + parts[2:])
        out.append(l)
    return "\n".join(out) + "\n"


def clean(src, name):
    keep = [l for l in src.splitlines() if re.match(r"\s*(model|human|morph)\b", l)]
    # a colour split by a space ("#e2bf a5") would start a comment and cut the line
    keep = [re.sub(r"#([0-9a-fA-F]{2,5}) ([0-9a-fA-F]{1,4})\b",
                   lambda m: "#" + m.group(1) + m.group(2) if len(m.group(1) + m.group(2)) in (3, 6) else m.group(0), l)
            for l in keep]
    if not any(l.strip().startswith("model") for l in keep):
        keep.insert(0, "model " + name)
    return "\n".join(keep) + "\n"


def build(out, base, quality):
    code, log = run(["build", base + ".forge", "-o", "%s_%s.glb" % (base, quality), "%s_%s.fbx" % (base, quality),
                     "--png", "%s_%s.png" % (base, quality), "--quality", quality], out)
    m = re.search(r"tris=(\d+)", log)
    return code == 0, int(m.group(1)) if m else None, log


def make(api, a):
    os.makedirs(a.out, exist_ok=True)
    photo = None
    if a.photo:
        photo = os.path.join(a.out, "photo1.png")
        photo_view(a.photo, 1024).save(photo)
    sys_p = MAKE.replace("{human}", human_guide()).replace("{morphs}", morphs())
    what = "the photo of the person" if photo else "the description: " + a.text
    content = []
    if photo:
        content += [{"type": "text", "text": "Photo of the person:"}, png_block(photo_view(photo))]
    if a.text:
        content.append({"type": "text", "text": ("Description: " if not photo else "Hint: ") + a.text})
    content.append({"type": "text", "text": "Name: %s. Write the .forge source." % a.name})
    face = landmarks(api, photo) if photo else None
    print("  %s face points: %s" % (a.name, face), flush=True)
    src = with_face(clean(strip_fences(api.ask(sys_p, content, max_tokens=2000)), a.name), face)
    best, log = None, []
    for k in range(a.rounds + 1):
        base = "r%d" % k
        open(os.path.join(a.out, base + ".forge"), "w", encoding="utf-8").write(src)
        ok, tris, out = build(a.out, base, "photo")
        if not ok:
            log.append({"round": k, "error": out[:300]})
            print("  %s r%d build error: %s" % (a.name, k, out[:200]), flush=True)
        else:
            sc, scs, why = score(api, photo, a.text, os.path.join(a.out, base + "_photo.png"))
            log.append({"round": k, "score": sc, "scores": scs, "why": why[:1]})
            print("  %s r%d score=%.1f %s %s" % (a.name, k, sc, scs, why[0] if why else ""), flush=True)
            if best is None or sc > best[0]:
                best = (sc, k, src, why[0] if why else "")
        if k == a.rounds or (best and best[0] >= a.stop):
            break
        cur = best[2] if best else src
        img = [{"type": "text", "text": "IMAGE 1:"}, png_block(photo_view(photo))] if photo else []
        prev = os.path.join(a.out, "r%d_photo.png" % (best[1] if best else k))
        if os.path.exists(prev):
            img += [{"type": "text", "text": "IMAGE 2 (render):"}, image_block(prev)]
        msg = REVISE.format(what=what, score=best[0] if best else 0, why=best[3] if best else out[:300])
        t = api.ask(sys_p, content + [{"type": "text", "text": "Current source:\n" + cur}] + img +
                    [{"type": "text", "text": msg}], max_tokens=3000)
        src = with_face(clean(strip_fences(t.split("=== FORGE ===")[-1]), a.name), face)
    res = {"name": a.name, "photo": bool(photo), "text": a.text, "rounds": log, "face": face}
    if best:
        sc, k, src, why = best
        open(os.path.join(a.out, a.name + ".forge"), "w", encoding="utf-8").write(src)
        for q in ("game", "photo"):
            ok, tris, out = build(a.out, a.name, q)
            res[q] = {"ok": ok, "tris": tris}
        m = re.search(r"height=([0-9.]+)", src)
        res.update({"score": sc, "best_round": k, "height": float(m.group(1)) if m else None, "why": why})
    res["cost"] = round(api.cost, 4)
    json.dump(res, open(os.path.join(a.out, "result.json"), "w", encoding="utf-8"), indent=1)
    print("%s score=%s game=%s photo=%s cost=$%.3f" % (a.name, res.get("score"), res.get("game"), res.get("photo"),
                                                        api.cost), flush=True)


def face_only(api, dirs):
    """Add the photo face to finished people (DIR/photo1.png + DIR/NAME.forge) and rebuild them."""
    for d in dirs:
        r = json.load(open(os.path.join(d, "result.json"), encoding="utf-8"))
        photo = os.path.join(d, "photo1.png")
        if not os.path.exists(photo):
            continue
        face = landmarks(api, photo)
        print("%s face points: %s" % (r["name"], face), flush=True)
        if not face:
            continue
        f = os.path.join(d, r["name"] + ".forge")
        src = with_face(open(f, encoding="utf-8").read(), face)
        open(f, "w", encoding="utf-8").write(src)
        for q in ("game", "photo"):
            ok, tris, out = build(d, r["name"], q)
            r[q] = {"ok": ok, "tris": tris}
        r["face"] = face
        json.dump(r, open(os.path.join(d, "result.json"), "w", encoding="utf-8"), indent=1)


def judge(api, dirs, out):
    items = []
    for d in dirs:
        r = json.load(open(os.path.join(d, "result.json"), encoding="utf-8"))
        name = r["name"]
        # r["photo"] is the photo-quality build; a person made from a photo keeps it as photo1.png
        photo = os.path.join(d, "photo1.png")
        photo = photo if os.path.exists(photo) else None
        png = os.path.join(d, name + "_photo.png")
        sc, scs, why = score(api, photo, r.get("text", ""), png)
        items.append({"name": name, "photo": photo, "text": r.get("text", ""), "png": png, "score": sc,
                      "scores": scs, "why": why})
        print("%-12s %.1f %s %s" % (name, sc, scs, why[0] if why else ""), flush=True)
    anchors = []
    ph = [i for i in items if i["photo"]]
    if len(ph) >= 3:
        for i in (0, 1):
            x, y = ph[i], ph[(i + len(ph) // 2) % len(ph)]
            sc, scs, _ = score(api, x["photo"], "", y["png"])
            anchors.append({"photo": x["name"], "render": y["name"], "score": sc})
            print("anchor %s vs %s: %.1f" % (x["name"], y["name"], sc), flush=True)
    res = {"items": items, "anchors": anchors, "mean": round(sum(i["score"] for i in items) / max(1, len(items)), 2),
           "min": min((i["score"] for i in items), default=0), "valid": all(x["score"] <= 3 for x in anchors),
           "cost": round(api.cost, 4)}
    print("mean %.2f min %.1f valid=%s cost=$%.3f" % (res["mean"], res["min"], res["valid"], api.cost))
    if out:
        json.dump(res, open(out, "w", encoding="utf-8"), indent=1)


def unity(unity_exe, dirs):
    fbx, want = [], {}
    for d in dirs:
        r = json.load(open(os.path.join(d, "result.json"), encoding="utf-8"))
        f = os.path.join(d, r["name"] + "_game.fbx")
        fbx.append(os.path.abspath(f))
        want[r["name"] + "_game.fbx"] = (r.get("height"), r.get("game", {}).get("tris"))
    p = subprocess.run(["bash", "tools/unity_human_check.sh", unity_exe] + fbx, cwd=CRATE, capture_output=True,
                       text=True, timeout=1800)
    ok_all, seen = True, 0
    for line in (p.stdout + p.stderr).splitlines():
        m = re.search(r"HPROBE \S*?([^/\\\s]+\.fbx) valid=(\w+) human=(\w+) height=([0-9.,]+) tris=(\d+)", line)
        if not m:
            continue
        f, valid, hum, h, tris = m.group(1), m.group(2), m.group(3), float(m.group(4).replace(",", ".")), int(m.group(5))
        spec = want.get(f, (None, None))[0]
        # measured = body + shoes + hair on top of `height` (sole to crown): allow -2 / +8 cm
        h_ok = spec is not None and -0.02 <= h - spec <= 0.08
        ok = valid == "True" and hum == "True" and tris <= 15000 and h_ok
        ok_all &= ok
        seen += 1
        uv2 = re.search(r"uv2=(\d+)", line)
        print("%-22s valid=%s human=%s tris=%d height=%.3f spec=%s%s %s" % (
            f, valid, hum, tris, h, spec, " uv2=" + uv2.group(1) if uv2 else "", "ok" if ok else "FAIL"))
    if seen != len(fbx):
        ok_all = False
        print("only %d of %d files reported; raw output tail:\n%s" % (seen, len(fbx), (p.stdout + p.stderr)[-1500:]))
    print("unity all ok" if ok_all and fbx else "unity FAIL")
    return ok_all


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["make", "judge", "unity", "face"])
    ap.add_argument("rest", nargs="*")
    ap.add_argument("--photo", default="")
    ap.add_argument("--text", default="")
    ap.add_argument("--name", default="")
    ap.add_argument("--out", default="")
    ap.add_argument("--rounds", type=int, default=2)
    ap.add_argument("--stop", type=float, default=9.0)
    a = ap.parse_args()
    if a.cmd == "unity":
        sys.exit(0 if unity(a.rest[0], a.rest[1:]) else 1)
    api = Api()
    if a.cmd == "make":
        make(api, a)
    elif a.cmd == "face":
        face_only(api, a.rest)
    else:
        judge(api, a.rest, a.out)


if __name__ == "__main__":
    main()
