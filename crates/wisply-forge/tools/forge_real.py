#!/usr/bin/env python3
"""forge_real: rebuild real objects (and people) from photos and/or text with Wisply Forge.

  python forge_real.py photo IMG [IMG2] --name chair --out DIR [--text "hint"] [--quality game|photo] [--rounds 3]
  python forge_real.py text "a red enamel mug" --name mug --out DIR [--quality game|photo] [--rounds 2]

The loop: a vision model (Claude Sonnet) looks at the photo and writes a .forge file with a
`photo` line; wisply-forge builds it, fits the photo camera and renders photo | model | overlap
(--fit); the model sees that sheet and the silhouette IoU and improves the source. The best
round is kept and exported (GLB + FBX). Python stdlib only. The API key is read from
~/.wisply/credits.claude.key, sent only to api.anthropic.com and never printed.
"""
import argparse, base64, json, os, re, shutil, subprocess, sys, time
import urllib.request, urllib.error

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.dirname(HERE)
ROOT = os.path.dirname(os.path.dirname(CRATE))
KEY_FILE = os.path.expanduser("~/.wisply/credits.claude.key")
API_URL = "https://api.anthropic.com/v1/messages"
MODEL = os.environ.get("FORGE_REAL_MODEL", "claude-sonnet-5-5")
PRICE_IN, PRICE_OUT, PRICE_CACHE_READ, PRICE_CACHE_WRITE = 3.0, 15.0, 0.3, 3.75  # USD per 1M tokens
COST_LOG = os.environ.get("FORGE_REAL_COST_LOG", "")


def exe():
    for p in [os.environ.get("WISPLY_FORGE", ""), os.path.join(ROOT, "target", "release", "wisply-forge.exe"),
              os.path.join(ROOT, "target", "release", "wisply-forge"), shutil.which("wisply-forge") or ""]:
        if p and os.path.isfile(p):
            return p
    sys.exit("wisply-forge not found (build it: cargo build --release -p wisply-forge)")


PHOTO_GUIDE = """
# Rebuilding a REAL object from a photo
You see a photo of a real object. Write a Wisply Forge model of it.
- The FIRST line must be the photo line: photo "FILE" az=A el=E
  It projects the photo onto your model. A = camera angle around the model in degrees
  (0 = the camera looks at the model's front, i.e. at its +Z side; 90 = the camera is on the +X side;
  -90 = on the -X side). E = camera height angle (0 = level, 30 = looking down a bit).
  Easiest: turn your model so the photo shows it nearly from az=0 (put the side you see in the photo
  on +Z). A side view of a bicycle or a shoe: model it along X, then the photo is az=0.
  A 3/4 view: az=-35 or az=35. The engine then searches the exact angle, scale and position.
- Real sizes in metres (a chair seat is 0.45 m high, a bottle 0.25-0.33 m, a shoe 0.28 m long).
- The SILHOUETTE matters most: proportions, every visible part (legs, handles, spokes, cables,
  feet, rims), thickness, tapering and curvature. Round things (bottles, vases, jugs, cups, pots,
  lamp shades): `lathe "poly r,y r,y ..."` with many points that follow the outline exactly.
  Organic or soft shapes (shoes, cushions, seats): several shapes in one part with `~k` blends.
  Thin parts (frames, wires, tubes): `cyl`/`capsule` with `rot`, or `tube`.
- Materials: pick presets and tints that match the photo (the photo itself is projected onto
  the faces the camera sees; the hidden faces use your materials).
- One part per real component (seat, legs, back, frame, wheel_front ...). At most ~150 lines.
- Answer with ONLY the .forge source: no markdown fences, no explanation.
"""

FEEDBACK = """Your model was built: {out}
The image shows three panels: LEFT = the photo, MIDDLE = your model seen from the fitted photo camera
(photo projected onto it), RIGHT = silhouette overlap: GREY = both, RED = only in the photo (your model is
missing something there or is too small/thin), BLUE = only in your model (too big, too long or extra).
Silhouette IoU = {iou:.3f} (1.0 = perfect). {best}
Improve the SHAPE so the IoU rises: fix proportions, add missing parts, shrink or remove what is extra.
You may change az/el of the photo line if the view angle is clearly wrong. Keep real sizes.
Current source:
{src}
Answer with the full new .forge source only."""

TEXT_GUIDE = """
# Building a real object from a description
Write a realistic Wisply Forge model of the described real object: real sizes in metres, every typical
component as its own part, realistic materials with tints. Answer with ONLY the .forge source."""


def api_key():
    with open(KEY_FILE, encoding="utf-8") as f:
        return f.read().strip()


class Api:
    def __init__(self):
        self.key = api_key()
        self.cost = 0.0
        self.calls = 0

    def ask(self, system, content, max_tokens=6000):
        body = json.dumps({"model": MODEL, "max_tokens": max_tokens,
                           "system": [{"type": "text", "text": system, "cache_control": {"type": "ephemeral"}}],
                           "messages": [{"role": "user", "content": content}]}).encode()
        last = None
        for attempt in range(5):
            req = urllib.request.Request(API_URL, data=body, method="POST", headers={
                "x-api-key": self.key, "anthropic-version": "2023-06-01", "content-type": "application/json"})
            try:
                with urllib.request.urlopen(req, timeout=300) as r:
                    d = json.load(r)
                u = d.get("usage", {})
                c = (u.get("input_tokens", 0) * PRICE_IN + u.get("output_tokens", 0) * PRICE_OUT
                     + u.get("cache_read_input_tokens", 0) * PRICE_CACHE_READ
                     + u.get("cache_creation_input_tokens", 0) * PRICE_CACHE_WRITE) / 1e6
                self.cost += c
                self.calls += 1
                if COST_LOG:
                    with open(COST_LOG, "a", encoding="utf-8") as f:
                        f.write("%s %s %.4f\n" % (time.strftime("%H:%M:%S"), MODEL, c))
                return "".join(b.get("text", "") for b in d.get("content", []) if b.get("type") == "text")
            except urllib.error.HTTPError as e:
                last = "HTTP %d %s" % (e.code, e.read().decode("utf-8", "replace")[:300])
                if e.code not in (429, 500, 502, 503, 529):
                    break
            except Exception as e:
                last = "%s: %s" % (type(e).__name__, e)
            time.sleep(4 * (attempt + 1))
        raise RuntimeError((last or "api error").replace(self.key, "***"))


def image_block(path):
    data = open(path, "rb").read()
    mt = "image/png" if data[:4] == b"\x89PNG" else "image/jpeg"
    return {"type": "image", "source": {"type": "base64", "media_type": mt, "data": base64.b64encode(data).decode()}}


def strip_fences(t):
    m = re.search(r"```[a-zA-Z0-9_+-]*\n(.*?)```", t, re.S)
    return (m.group(1) if m else t).strip() + "\n"


def run(args, cwd):
    p = subprocess.run([exe()] + args, cwd=cwd, capture_output=True, text=True, timeout=600)
    return p.returncode, (p.stdout + p.stderr).strip()


def parse_iou(out):
    m = re.findall(r"fit photo\d+ iou=([0-9.]+)", out)
    return sum(map(float, m)) / len(m) if m else 0.0


def grammar():
    out = ""
    for name in ("grammar.md", "grammar/photo.md"):
        with open(os.path.join(CRATE, name), encoding="utf-8") as f:
            out += f.read()
    return out


def build_round(out_dir, src, k, quality):
    f = os.path.join(out_dir, "r%d.forge" % k)
    with open(f, "w", encoding="utf-8") as fh:
        fh.write(src)
    args = ["build", os.path.basename(f), "--fit", "r%d_fit.png" % k]
    if quality:
        args += ["--quality", quality]
    code, out = run(args, out_dir)
    return code, out, parse_iou(out) if code == 0 else -1.0


NUM = re.compile(r"(?<![\w.#])(\d+\.\d*|\.\d+|\d+)(?![\w.])")
SKIP_AFTER = {"round", "seed", "detail", "rep", "ring", "seg", "segs", "lod"}


def params_of(src):
    """Numeric literals of a .forge source that shape the model: (line, start, end, kind)."""
    out = []
    for li, line in enumerate(src.split("\n")):
        code = line.split("#")[0] if not re.search(r"#[0-9a-fA-F]{3,6}", line) else re.sub(r"\s#\s.*$", "", line)
        t = code.strip()
        if not t or t.split()[0] in ("photo", "model", "style", "use", "seed"):
            continue
        for m in NUM.finditer(code):
            before = code[:m.start()].rstrip()
            prev = re.findall(r"[A-Za-z_~]+$", before)
            prev = prev[0] if prev else ""
            # the keyword that owns this value list (rot 0 90 0 -> rot)
            owner = re.findall(r"([A-Za-z_]+)(?:\s+[-+]?[\w.()*/+-]+)*$", before)
            owner = owner[0] if owner else ""
            if prev in SKIP_AFTER or owner in SKIP_AFTER or before.endswith("~") or before.endswith("=") or "(" in before[-12:] and before.endswith("("):
                continue
            v = m.group(1)
            if owner == "rot":
                kind = "deg"
            elif "." not in v:
                if v != "0" or code[m.start() - 1:m.start()] not in (" ", '"', ","):
                    continue
                kind = "zero"
            else:
                kind = "mul"
            out.append((li, m.start(), m.end(), kind))
    return out


def set_param(src, p, value):
    lines = src.split("\n")
    li, a, b, _ = p
    lines[li] = lines[li][:a] + value + lines[li][b:]
    return "\n".join(lines)


def variants(src, p, step, scale):
    v = src.split("\n")[p[0]][p[1]:p[2]]
    x = float(v)
    if p[3] == "deg":
        vals = [x + 30 * step, x - 30 * step]
    elif p[3] == "zero":
        vals = [scale * step * 0.5]
    else:
        vals = [x * (1 + step), x * (1 - step)]
    out = []
    for y in vals:
        if p[3] != "deg" and y < 0:
            continue
        txt = ("%.4f" % y).rstrip("0").rstrip(".")
        if txt in ("", "-0"):
            txt = "0"
        if txt != v:
            out.append(txt)
    return out


def numeric_fit(src, out_dir, quality, budget=700, threads=8):
    """Coordinate descent over the numbers of the source to raise the photo silhouette IoU (no tokens)."""
    from concurrent.futures import ThreadPoolExecutor
    tmp = os.path.join(out_dir, "_fit")
    os.makedirs(tmp, exist_ok=True)
    counter = [0]

    def ev(s):
        counter[0] += 1
        k = counter[0]
        f = os.path.join(out_dir, "_fit_%d.forge" % k)
        with open(f, "w", encoding="utf-8") as fh:
            fh.write(s)
        args = ["build", os.path.basename(f), "--fit", os.path.join("_fit", "%d.png" % k)]
        if quality:
            args += ["--quality", quality]
        try:
            code, out = run(args, out_dir)
        finally:
            for x in (f, os.path.join(tmp, "%d.png" % k)):
                if os.path.exists(x):
                    os.remove(x)
        return parse_iou(out) if code == 0 else -1.0

    best = ev(src)
    if best <= 0:
        return src, best, 0
    ps = params_of(src)
    scale = 0.05
    evals = 1
    with ThreadPoolExecutor(threads) as pool:
        for step in (0.16, 0.08, 0.04):
            for _ in range(3):
                cands = []
                for p in ps:
                    for v in variants(src, p, step, scale):
                        cands.append((p, v))
                if not cands or evals + len(cands) > budget:
                    break
                scores = list(pool.map(lambda c: ev(set_param(src, c[0], c[1])), cands))
                evals += len(cands)
                gains = {}
                for (p, v), sc in zip(cands, scores):
                    if sc > best + 0.002 and (p not in gains or sc > gains[p][1]):
                        gains[p] = (v, sc)
                if not gains:
                    break
                # apply all improving changes at once (right to left on each line keeps offsets valid)
                order = sorted(gains.items(), key=lambda kv: (kv[0][0], -kv[0][1]))
                comb = src
                for p, (v, _) in order:
                    comb = set_param(comb, p, v)
                cs = ev(comb)
                evals += 1
                top = max(gains.items(), key=lambda kv: kv[1][1])
                if cs >= top[1][1]:
                    src, best = comb, cs
                else:
                    src, best = set_param(src, top[0], top[1][0]), top[1][1]
                ps = params_of(src)
    shutil.rmtree(tmp, ignore_errors=True)
    return src, best, evals


def photo_loop(api, a):
    out_dir = os.path.abspath(a.out)
    os.makedirs(out_dir, exist_ok=True)
    names = []
    for i, img in enumerate(a.images):
        ext = os.path.splitext(img)[1].lower() or ".jpg"
        n = "photo%d%s" % (i + 1, ext)
        shutil.copyfile(img, os.path.join(out_dir, n))
        names.append(n)
        run(["cutout", n, "cut%d.png" % (i + 1), "768"], out_dir)
    system = grammar() + PHOTO_GUIDE
    content = [image_block(os.path.join(out_dir, "cut%d.png" % (i + 1))) for i in range(len(names))]
    lines = ", ".join('photo "%s"' % n for n in names)
    hint = ("The object: " + a.text + ". ") if a.text else ""
    content.append({"type": "text", "text": "%sRebuild this real object (%s). Use the photo line(s): %s. "
                    "The image is the object cut out of the photo." % (hint, a.name, lines)})
    best = None
    src = strip_fences(api.ask(system, content))
    log = []
    for k in range(a.rounds):
        if a.numfit:
            raw = src
            src, fi, n = numeric_fit(src, out_dir, a.quality)
            print("  %s r%d numeric fit: %d builds -> iou %.3f" % (a.name, k, n, fi), flush=True)
            if fi <= 0:
                src = raw
        code, out, iou = build_round(out_dir, src, k, a.quality)
        log.append({"round": k, "iou": iou, "out": out[:400]})
        print("  %s r%d iou=%.3f %s" % (a.name, k, iou, out.splitlines()[0][:70] if out else ""), flush=True)
        if code == 0 and (best is None or iou > best[1]):
            best = (k, iou, src)
        if k == a.rounds - 1 or (best and best[1] >= a.stop):
            break
        if code != 0:
            msg = "Your model did not build:\n%s\nSource:\n%s\nFix it and answer with the full .forge source only." % (out[:1500], src)
            content = [{"type": "text", "text": msg}]
        else:
            note = "" if best[0] == k else "(Your best round so far had IoU %.3f.)" % best[1]
            content = [image_block(os.path.join(out_dir, "r%d_fit.png" % k)),
                       {"type": "text", "text": FEEDBACK.format(out=out[:600], iou=iou, best=note, src=src)}]
        src = strip_fences(api.ask(system, content))
    return finish(a, out_dir, best, log, api)


def text_loop(api, a):
    out_dir = os.path.abspath(a.out)
    os.makedirs(out_dir, exist_ok=True)
    system = grammar() + TEXT_GUIDE
    src = strip_fences(api.ask(system, [{"type": "text", "text": a.text}]))
    best, log = None, []
    for k in range(a.rounds):
        f = os.path.join(out_dir, "r%d.forge" % k)
        open(f, "w", encoding="utf-8").write(src)
        code, out = run(["build", os.path.basename(f), "--png", "r%d.png" % k], out_dir)
        log.append({"round": k, "out": out[:400]})
        if code == 0:
            best = (k, 0.0, src)
            break
        src = strip_fences(api.ask(system, [{"type": "text", "text": "Build error:\n%s\nSource:\n%s\nFix it, answer with the source only." % (out[:1500], src)}]))
    return finish(a, out_dir, best, log, api)


def finish(a, out_dir, best, log, api):
    res = {"name": a.name, "mode": a.cmd, "quality": a.quality or "normal", "rounds": log, "cost": round(api.cost, 4)}
    if best is None:
        res["ok"] = False
    else:
        k, iou, src = best
        final = os.path.join(out_dir, a.name + ".forge")
        open(final, "w", encoding="utf-8").write(src)
        args = ["build", a.name + ".forge", "-o", a.name + ".glb", a.name + ".fbx", "--png", a.name + "_preview.png"]
        if a.cmd == "photo":
            args += ["--fit", a.name + "_fit.png"]
        if a.quality:
            args += ["--quality", a.quality]
        code, out = run(args, out_dir)
        res.update({"ok": code == 0, "best_round": k, "iou": iou, "final": out[:600]})
        m = re.search(r"tris=(\d+)", out)
        res["tris"] = int(m.group(1)) if m else None
    with open(os.path.join(out_dir, "result.json"), "w", encoding="utf-8") as f:
        json.dump(res, f, indent=1)
    print("%s ok=%s iou=%s tris=%s cost=$%.3f" % (a.name, res.get("ok"), res.get("iou"), res.get("tris"), api.cost))
    return res


POLISH = """Your model of the real object in the photo was built: {out}
Image 1 has three panels: LEFT = the photo, MIDDLE = your model seen from the fitted photo camera
(photo projected onto it), RIGHT = silhouette overlap (GREY both, RED only photo, BLUE only model).
Image 2 shows your model from four sides (front, side, top, 3/4).
A strict judge will compare the photo with your model and score how faithful it is. Find what the
judge would criticise: wrong proportions or curvature, missing, detached or floating parts, gaps at
joints, lumpy or segmented shapes where the real one is smooth (a handle is ONE smooth bent tube:
use `tube`/`torus` arcs or a `sweep`, not a chain of capsules), wrong colours or materials (the
hidden faces use your materials, so they must match the photo), wrong part placement.
Write first a short list of the 3-6 most important differences, then a line `=== FORGE ===`, then
the full corrected .forge source (keep the photo line first; keep what is already right).
Current source:
{src}"""

def polish(api, a):
    """Judge-style repair rounds on an existing <out>/<name>.forge; a candidate is kept only when a
    blind judge (photo vs render, median of 3 scores) rates it higher and the silhouette IoU does not
    drop by more than 0.03 (0.08 for a gain of a full point)."""
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from real_check import score_sheet
    out_dir = os.path.abspath(a.out)
    system = grammar() + PHOTO_GUIDE
    name = a.name
    src = open(os.path.join(out_dir, name + ".forge"), encoding="utf-8").read()
    q = ["--quality", a.quality] if a.quality else []
    code, out = run(["build", name + ".forge", "--fit", "p_cur_fit.png", "--png", "p_cur.png"] + q, out_dir)
    if code != 0:
        sys.exit("current model does not build: " + out[:500])
    cur_iou = parse_iou(out)
    cur_score, sc, why = score_sheet(api, os.path.join(out_dir, "p_cur_fit.png"))
    log = [{"round": "start", "iou": cur_iou, "score": cur_score, "why": why[:1]}]
    print("  %s start iou=%.3f score=%.1f %s" % (name, cur_iou, cur_score, why[0] if why else ""), flush=True)
    for k in range(a.rounds):
        content = [image_block(os.path.join(out_dir, "p_cur_fit.png")), image_block(os.path.join(out_dir, "p_cur.png")),
                   {"type": "text", "text": POLISH.format(out=out.splitlines()[0][:200], src=src)}]
        ans = api.ask(system, content, max_tokens=8000)
        notes, _, cand = ans.partition("=== FORGE ===")
        cand = strip_fences(cand if cand.strip() else ans)
        f = "p%d.forge" % k
        open(os.path.join(out_dir, f), "w", encoding="utf-8").write(cand)
        c2, o2 = run(["build", f, "--fit", "p%d_fit.png" % k, "--png", "p%d.png" % k] + q, out_dir)
        if c2 != 0:
            msg = "Your model did not build:\n%s\nSource:\n%s\nFix it and answer with the full .forge source only." % (o2[:1500], cand)
            cand = strip_fences(api.ask(system, [{"type": "text", "text": msg}]))
            open(os.path.join(out_dir, f), "w", encoding="utf-8").write(cand)
            c2, o2 = run(["build", f, "--fit", "p%d_fit.png" % k, "--png", "p%d.png" % k] + q, out_dir)
        if c2 != 0:
            log.append({"round": k, "ok": False, "notes": notes.strip()[:600]})
            print("  %s p%d does not build" % (name, k), flush=True)
            continue
        iou = parse_iou(o2)
        if not os.path.isfile(os.path.join(out_dir, "p%d_fit.png" % k)):
            log.append({"round": k, "ok": False, "notes": "no fit image (photo line lost?)"})
            print("  %s p%d has no fit image" % (name, k), flush=True)
            continue
        score, sc, why = score_sheet(api, os.path.join(out_dir, "p%d_fit.png" % k))
        # a clearly better judge score may cost a little silhouette (a better camera angle or a
        # truer shape can lower the IoU of a wrong fit)
        keep = (score > cur_score and iou >= cur_iou - 0.03) or (score >= cur_score + 1 and iou >= cur_iou - 0.08)
        log.append({"round": k, "iou": iou, "score": score, "scores": sc, "kept": keep, "notes": notes.strip()[:600]})
        print("  %s p%d iou=%.3f score=%.1f (cur %.3f / %.1f) kept=%s" % (name, k, iou, score, cur_iou, cur_score, keep), flush=True)
        if keep:
            src, cur_iou, cur_score, out = cand, iou, score, o2
            shutil.copyfile(os.path.join(out_dir, "p%d_fit.png" % k), os.path.join(out_dir, "p_cur_fit.png"))
            shutil.copyfile(os.path.join(out_dir, "p%d.png" % k), os.path.join(out_dir, "p_cur.png"))
    open(os.path.join(out_dir, name + ".forge"), "w", encoding="utf-8").write(src)
    args = ["build", name + ".forge", "-o", name + ".glb", name + ".fbx", "--png", name + "_preview.png", "--fit", name + "_fit.png"] + q
    code, out = run(args, out_dir)
    res_p = os.path.join(out_dir, "result.json")
    res = json.load(open(res_p, encoding="utf-8")) if os.path.isfile(res_p) else {"name": name}
    res["polish"] = log
    res["cost"] = round(res.get("cost", 0) + api.cost, 4)
    res["iou"] = cur_iou
    res["score"] = cur_score
    json.dump(res, open(res_p, "w", encoding="utf-8"), indent=1)
    print("%s polished iou=%.3f score=%.1f cost=$%.3f" % (name, cur_iou, cur_score, api.cost), flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["photo", "text", "polish"])
    ap.add_argument("inputs", nargs="*")
    ap.add_argument("--name", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--text", default="")
    ap.add_argument("--quality", choices=["game", "photo"], default=None)
    ap.add_argument("--rounds", type=int, default=3)
    ap.add_argument("--no-numfit", dest="numfit", action="store_false", help="skip the token-free number fit")
    ap.add_argument("--stop", type=float, default=0.93, help="stop early at this IoU")
    a = ap.parse_args()
    api = Api()
    if a.cmd == "polish":
        polish(api, a)
    elif a.cmd == "photo":
        a.images = a.inputs
        photo_loop(api, a)
    else:
        a.text = " ".join(a.inputs) + ((" " + a.text) if a.text else "")
        text_loop(api, a)


if __name__ == "__main__":
    main()
