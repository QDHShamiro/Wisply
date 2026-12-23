# `wisply pdf` of made-up pages in the connected browser, checked with poppler. Deleted with try.yml.
import math, os, re, subprocess, sys, threading, time

wisply, out = sys.argv[1], sys.argv[2]
site = os.path.join(out, "site")
os.makedirs(site, exist_ok=True)
bad = []


def check(ok, what):
    print(("ok   " if ok else "BAD  ") + what, flush=True)
    if not ok:
        bad.append(what)


def run(*args):
    r = subprocess.run(list(args), capture_output=True, text=True, timeout=180)
    if r.stderr.strip():
        print(f"stderr of {os.path.basename(args[0])}: {r.stderr.strip()[:600]}")
    return r.stdout.strip()


def page(name, body):
    head = '<!doctype html><meta charset="utf-8"><title>Grüße %s</title>' % name
    with open(os.path.join(site, name + ".html"), "w", encoding="utf-8") as f:
        f.write(head + body)


text = "Der schnelle braune Fuchs springt über den faulen Hund und läuft dann weiter durch den Wald. "
paragraphs = "".join(f"<p>Absatz {i:02d}: {text * 2}</p>" for i in range(1, 41))
svg = '<svg xmlns="http://www.w3.org/2000/svg" width="300" height="120"><rect width="300" height="120" fill="#2a9d4a"/></svg>'
with open(os.path.join(site, "lazy.svg"), "w") as f:
    f.write(svg)
page("long", """<style>body{font:18px/1.5 sans-serif;margin:30px}.box{background:#e8590c;color:#fff;padding:30px;border-radius:12px}
header{position:sticky;top:0;background:#dde;padding:6px}</style>
<header>Kopfzeile oben</header><h1>Grüße aus der Testseite</h1>
<p>Griechisch: Καλημέρα κόσμε</p><p>Japanisch: こんにちは世界、これはとても長い文章です。</p>
<p><a href="https://example.com/ziel">Ein Verweis nach draußen</a></p><div class="box">Text im farbigen Kasten</div>
<table><tr><td>Zelle links</td><td>Zelle rechts</td></tr></table><p style="display:none">niemals sichtbar</p>
<p style="position:absolute;left:-9999px">weit daneben</p>""" + paragraphs +
     '<img id="late" loading="lazy" src="lazy.svg" width="300" height="120"><p>Ende der Seite</p>')
page("ten", '<style>body{font:16px/1.4 sans-serif;margin:20px;background:linear-gradient(#fff,#def)}</style><div id="all"></div>'
     "<script>let h='';let i=0;const a=document.getElementById('all');while(document.documentElement.scrollHeight<innerHeight*10)"
     "{for(let j=0;j<5;j++)h+='<p>Zeile '+(++i)+': %s</p>';a.innerHTML=h}a.style.height=(innerHeight*10-40)+'px';"
     "a.style.overflow='hidden'</script>" % (text * 2))
page("huge", '<p>Anfang</p><div style="height:260000px;background:linear-gradient(#fff,#abc)"></div><p>Ganz unten</p>')
page("fixed", '<style>body{font:18px/1.5 sans-serif;margin:30px}.f{position:fixed;left:0;right:0;background:#335;color:#fff;padding:14px}</style>'
     '<div class="f" style="top:0">Leiste oben fest</div><div style="height:60px"></div>' + paragraphs +
     '<div class="f" style="bottom:0">Hinweis unten fest</div>')

server = subprocess.Popen([sys.executable, "-m", "http.server", "8765", "--bind", "127.0.0.1", "--directory", site],
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(1)


def open_page(name):
    print(run(wisply, "open", f"http://127.0.0.1:8765/{name}.html")[:200])


def size():
    said = run(wisply, "js", "document.documentElement.scrollWidth+'x'+document.documentElement.scrollHeight+'x'+innerHeight")
    w, h, v = map(int, re.search(r"(\d+)x(\d+)x(\d+)", said).groups())
    print(f"page is {w} x {h} CSS px, window {v} high")
    return w, h


def pdf(name, *flags):
    path = os.path.join(out, name + ".pdf")
    start = time.time()
    said = run(wisply, "pdf", "--out", path, *flags)
    took = time.time() - start
    print(f"{said}  [{took:.2f} s]")
    info = run("pdfinfo", path)
    pages = int(re.search(r"Pages:\s+(\d+)", info).group(1))
    each = os.path.getsize(path) / pages / 1024
    print(f"{name}: {pages} pages, {each:.0f} KB per page, {re.search(r'Page size:.*', info).group(0)}")
    check(each < 400, f"{name}: under 400 KB per page")
    return path, info, pages, said, took


def expected(info, w, h, pages, landscape):
    wide, high = (841.89, 595.28) if landscape else (595.28, 841.89)
    sheet = math.floor((high - 36) / min(0.75, (wide - 36) / w))
    low, top = math.ceil(h / sheet), math.ceil(h / (sheet * 0.85))
    check(low <= pages <= top, f"{pages} pages, expected {low} to {top}")
    check(("A4" in info) and (f"{wide:.2f} x {high:.2f}" in info), "paper is A4 " + ("landscape" if landscape else "portrait"))


def words(path, pages):
    said = run("pdftotext", "-layout", path, "-")
    open(path[:-4] + ".txt", "w", encoding="utf-8").write(said)
    wanted = ["Kopfzeile oben", "Grüße aus", "Καλημέρα κόσμε", "こんにちは世界", "Ein Verweis nach draußen", "farbigen Kasten",
              "Zelle links"] + [f"Absatz {i:02d}:" for i in range(1, 41)] + ["Ende der Seite"]
    at = 0
    for word in wanted:
        found = said.find(word, at)
        if found < 0:
            check(False, f"'{word}' in reading order (in the text at all: {word in said})")
        at = max(at, found)
    check(all(said.count(f"Absatz {i:02d}:") == 1 for i in range(1, 41)), "every paragraph once")
    # A line cut in two would be on neither sheet or half on both: each paragraph starts and ends whole.
    check(len(re.findall("Fuchs", said)) == 80, f"all 80 sentences whole ({len(re.findall('Fuchs', said))})")
    check("niemals sichtbar" not in said and "weit daneben" not in said, "hidden text stays out")
    check("https://example.com/ziel" in run("pdfinfo", "-url", path), "the link is a link")
    check(len(said.split("\f")) == pages, f"text on each of the {pages} pages")
    print(said[:900])


open_page("long")
w, h = size()
check(h > 3 * 900, "the test page is longer than three screens")
run(wisply, "js", "scrollTo(0, 700)")
path, info, pages, _, _ = pdf("long")
after = run(wisply, "js", "scrollY+' '+document.getElementById('late').loading+' '+document.querySelectorAll('style').length")
check("700 lazy 1" in after, "the page is as before (scroll, lazy picture, no style of ours): " + after[:80])
expected(info, w, h, pages, False)
words(path, pages)
run("pdftoppm", "-r", "60", "-png", path, os.path.join(out, "long"))
path, info, pages, _, _ = pdf("land", "--landscape")
expected(info, w, h, pages, True)
words(path, pages)
run("pdftoppm", "-r", "60", "-png", path, os.path.join(out, "land"))
path, info, pages, _, _ = pdf("bare", "--no-background")
run("pdftoppm", "-r", "60", "-png", "-f", "1", "-l", "1", path, os.path.join(out, "bare"))
box = run(wisply, "js", "getComputedStyle(document.querySelector('.box')).backgroundColor")
check("232, 89, 12" in box, "no style of ours stays behind: " + box[:80])

open_page("fixed")
w, h = size()
path, info, pages, _, _ = pdf("fixed")
run("pdftoppm", "-r", "60", "-png", path, os.path.join(out, "fixed"))
said = run("pdftotext", "-layout", path, "-")
for k, sheet in enumerate(said.split("\f")):
    lines = [l.strip()[:40] for l in sheet.splitlines() if l.strip()]
    for bar in ("Leiste oben fest", "Hinweis unten fest"):
        at = [i for i, l in enumerate(lines) if bar in l]
        if at:
            print(f"sheet {k + 1}: '{bar}' is line {at[0] + 1} of {len(lines)}")
check(said.find("Hinweis unten fest") > said.find("Absatz 40:") > 0, "the bar at the bottom comes after the text")
check(said.find("Leiste oben fest") < said.find("Absatz 01:"), "the bar at the top comes before the text")
left = run(wisply, "js", "const f = document.querySelectorAll('.f')[1]; f.getAttribute('style') + ' ' + getComputedStyle(f).translate")
check("null none" in left, "the bottom bar is back where it was: " + left[:80])

open_page("ten")
w, h = size()
path, info, pages, _, took = pdf("ten")
check(took < 3, f"ten screens in {took:.2f} s")
expected(info, w, h, pages, False)
run("pdftoppm", "-r", "60", "-png", "-f", "1", "-l", "2", path, os.path.join(out, "ten"))

open_page("huge")
path, info, pages, said, took = pdf("huge")
check(pages == 100, f"stops at 100 pages ({pages}, {took:.1f} s)")

server.terminate()
print(f"{len(bad)} bad")
sys.exit(1 if bad else 0)
