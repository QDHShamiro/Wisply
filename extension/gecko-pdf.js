// Firefox saves a PDF only through a file dialog, so it is written here: one picture of the page per A4 sheet, over it
// the page's own text, invisible, so that it can be searched and copied, and its links.

const PAPER = [595.28, 841.89]; // A4 in points
const MARGIN = 18;
const PT = 0.75; // points per CSS pixel at 96 dpi
const MAX_PAGES = 100;
const CUT_UP = 0.15; // how much of a sheet a cut may move up to miss a line
const TAIL = 80; // CSS pixels of empty page end that get no sheet of their own
const SHOT_WIDTH = 1240; // pixels across the sheet, about 150 dpi
const SHOT_BYTES = 340000;
const ALL_BYTES = 36000000; // a message to the computer ends at 64 MB, base64 included
const LAZY_MS = 1500;
// Without backgrounds, light text would vanish on the white sheet: all of it turns dark, links stay blue.
const BARE =
  "*,*::before,*::after{background:transparent!important;box-shadow:none!important;text-shadow:none!important;color:#000!important}" +
  "a:any-link,a:any-link *{color:#00c!important}html{background:#fff!important}";

export async function print(tabId, params) {
  const run = async (func, ...args) => {
    const [r] = await chrome.scripting.executeScript({ target: { tabId }, func, args });
    if (!r || r.error) throw new Error("the page could not be read for the PDF: " + ((r && r.error && r.error.message) || "no answer"));
    return r.result;
  };
  const bare = params.printBackground === false ? { target: { tabId }, css: BARE } : null;
  const [x, y] = await run(position);
  try {
    if (bare) await chrome.scripting.insertCSS(bare);
    await wakeLazy(run);
    const page = await run(readPage);
    const sheet = plan(page, !!params.landscape);
    const budget = Math.min(SHOT_BYTES, Math.floor(ALL_BYTES / sheet.slices.length));
    const pages = [];
    for (const [from, to] of sheet.slices) {
      pages.push(pageOf(page, sheet, from, to, await shoot(tabId, page.width, from, to, budget)));
    }
    const data = base64(writePdf({ title: page.title, width: sheet.wide, height: sheet.high, pages }));
    const short = sheet.slices.length === MAX_PAGES && sheet.slices[MAX_PAGES - 1][1] < page.height;
    return short ? { data, note: "stopped after " + MAX_PAGES + " pages, the page goes on" } : { data };
  } finally {
    if (bare) await chrome.scripting.removeCSS(bare).catch(() => {});
    await run(putBack, x, y).catch(() => {});
  }
}

// Scrolls once through the page, so that what loads only when seen is there. Waits here, not in the page: timers of a
// page in the background are slowed to one a second.
async function wakeLazy(run) {
  const until = Date.now() + LAZY_MS;
  const pause = (ms) => new Promise((r) => setTimeout(r, ms));
  let at = 0;
  let page;
  do {
    page = await run(scrollStep, at);
    await pause(30);
    at += Math.max(page.view * 0.9, page.height / 30, 100);
  } while (at < page.height && Date.now() < until);
  while (page.waiting && Date.now() < until) {
    await pause(50);
    page = await run(scrollStep, null);
  }
}

// The functions up to readPage run in the page, each on its own.
function position() {
  return [scrollX, scrollY];
}

function scrollStep(at) {
  if (at !== null) scrollTo({ left: 0, top: at, behavior: "instant" });
  for (const img of document.querySelectorAll('img[loading="lazy"]')) {
    img.loading = "eager";
    (window.wisplyLazy || (window.wisplyLazy = [])).push(img);
  }
  const root = document.scrollingElement || document.documentElement;
  return { height: root.scrollHeight, view: innerHeight, waiting: Array.from(document.images).some((i) => !i.complete) };
}

function putBack(left, top) {
  for (const [el, css, had] of window.wisplyMoved || []) {
    el.style.cssText = css;
    if (!had) el.removeAttribute("style");
  }
  delete window.wisplyMoved;
  scrollTo({ left, top, behavior: "instant" });
  for (const img of window.wisplyLazy || []) img.loading = "lazy";
  delete window.wisplyLazy;
}

// Where the text lines, the links and the things not to cut through are, in CSS pixels of the whole page.
function readPage() {
  // From the top: what sticks to the window is then drawn on the first sheet, not in the middle of the page.
  scrollTo({ left: 0, top: 0, behavior: "instant" });
  const root = document.scrollingElement || document.documentElement;
  const view = root.clientWidth || innerWidth;
  const width = Math.max(view, Math.min(root.scrollWidth, view * 2));
  const height = Math.max(root.scrollHeight, 1);
  const runs = [];
  const links = [];
  const blocks = [];
  const clips = new Map();
  const visible = new Map();
  const range = document.createRange();
  const parentOf = (el) => el.parentElement || (el.getRootNode && el.getRootNode().host) || null;

  // The part of the page in which an element's content can be seen: scroll boxes and hidden overflow cut it.
  const clipOf = (el) => {
    if (!el || el === document.body || el === document.documentElement) return [0, 0, width, height];
    let c = clips.get(el);
    if (c) return c;
    c = clipOf(parentOf(el));
    const s = getComputedStyle(el);
    if (s.display !== "inline" && s.display !== "contents" && (s.overflowX !== "visible" || s.overflowY !== "visible")) {
      const b = el.getBoundingClientRect();
      c = c.slice();
      if (s.overflowX !== "visible") {
        c[0] = Math.max(c[0], b.left + scrollX);
        c[2] = Math.min(c[2], b.right + scrollX);
      }
      if (s.overflowY !== "visible") {
        c[1] = Math.max(c[1], b.top + scrollY);
        c[3] = Math.min(c[3], b.bottom + scrollY);
      }
    }
    clips.set(el, c);
    return c;
  };
  const within = (el, r) => {
    const c = clipOf(el);
    const x = (r.left + r.right) / 2 + scrollX;
    const y = (r.top + r.bottom) / 2 + scrollY;
    return x >= c[0] && x <= c[2] && y >= c[1] && y <= c[3];
  };
  const shown = (el) => {
    let v = visible.get(el);
    if (v !== undefined) return v;
    let box = el;
    while (box && getComputedStyle(box).display === "contents") box = parentOf(box);
    const all = { checkOpacity: true, opacityProperty: true, checkVisibilityCSS: true, visibilityProperty: true };
    v = !!box && (!box.checkVisibility || box.checkVisibility(all));
    visible.set(el, v);
    return v;
  };

  // One run per line of a text node; words apart from each other (justified, right to left) get their own.
  const read = (node, parent) => {
    const text = node.data;
    if (!/\S/.test(text) || !shown(parent)) return;
    range.selectNodeContents(node);
    if (!range.getClientRects().length) return;
    let line = null;
    const flush = () => {
      if (!line) return;
      let s = line.s.replace(/[\u00ad\u200b]/g, "");
      if (/[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufefc]/.test(s)) s = Array.from(s).reverse().join("");
      const r = { left: line.left, right: line.right, top: line.top, bottom: line.top + line.h };
      if (s && within(parent, r)) runs.push([s, r.left + scrollX, r.top + scrollY, r.right - r.left, line.h]);
      line = null;
    };
    const add = (piece, r, gap) => {
      if (r.width <= 0 || r.height <= 0) return;
      const same = line && Math.abs(r.top - line.top) < line.h / 2;
      if (same && r.left >= line.right - 2 && r.left - line.right < line.h * 1.5) {
        line.s += (gap ? " " : "") + piece;
        line.right = r.right;
        return;
      }
      flush();
      line = { s: piece, left: r.left, right: r.right, top: r.top, h: r.height };
    };
    const rectsOf = (from, to) => {
      range.setStart(node, from);
      range.setEnd(node, to);
      return range.getClientRects();
    };
    for (const m of text.matchAll(/\S+/g)) {
      const rects = rectsOf(m.index, m.index + m[0].length);
      if (rects.length === 1) {
        add(m[0], rects[0], true);
        continue;
      }
      // A word over two lines (Japanese has no spaces at all): letter by letter.
      let at = m.index;
      for (const letter of m[0]) {
        const r = rectsOf(at, at + letter.length);
        if (r.length) add(letter, r[r.length - 1], at === m.index);
        at += letter.length;
      }
    }
    flush();
  };

  // A bar or bubble that sticks to the bottom of the window would cover text in the middle of the first sheet: it goes
  // to the end of the page for as long as the pictures are taken.
  const lower = (el) => {
    const moved = window.wisplyMoved || (window.wisplyMoved = []);
    const r = el.getBoundingClientRect();
    if (height <= innerHeight || !el.style || r.top < innerHeight / 2 || r.top >= innerHeight) return;
    if (moved.some(([other]) => other.contains(el)) || getComputedStyle(el).position !== "fixed") return;
    moved.push([el, el.style.cssText, el.hasAttribute("style")]);
    el.style.setProperty("transition", "none", "important");
    el.style.setProperty("translate", "0 " + (height - innerHeight) + "px", "important");
  };

  const look = (el, tag) => {
    lower(el);
    if (/^(IMG|SVG|VIDEO|CANVAS|TR|BUTTON|INPUT|SELECT)$/.test(tag)) {
      const b = el.getBoundingClientRect();
      if (b.height > 0) blocks.push([b.top + scrollY, b.bottom + scrollY]);
    }
    if (el.tagName === "A" && /^(https?|mailto|tel):/i.test(el.href) && shown(el)) {
      const rects = Array.from(el.getClientRects()).concat(Array.from(el.querySelectorAll("img,svg"), (i) => i.getBoundingClientRect()));
      for (const r of rects) {
        if (r.width > 1 && r.height > 1 && within(parentOf(el), r)) {
          links.push([r.left + scrollX, r.top + scrollY, r.right + scrollX, r.bottom + scrollY, el.href]);
        }
      }
    }
  };
  const walk = (node, parent) => {
    for (let n = node.firstChild; n; n = n.nextSibling) {
      if (n.nodeType === 3) read(n, parent);
      if (n.nodeType !== 1) continue;
      const tag = n.tagName.toUpperCase();
      look(n, tag);
      if (/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|SELECT|TEXTAREA|IFRAME)$/.test(tag)) continue;
      if (n.shadowRoot) walk(n.shadowRoot, n);
      walk(n, n);
    }
  };
  if (document.body) walk(document.body, document.body);
  return { title: document.title, width, height, runs, links, blocks };
}

// Where the sheets end: moved up to the next gap, so that no line of text is cut in two.
export function cuts(height, slice, blocks) {
  const small = blocks.filter(([top, bottom]) => bottom - top <= slice * CUT_UP);
  const out = [];
  let from = 0;
  while (from < height && out.length < MAX_PAGES) {
    let to = Math.min(from + slice, height);
    if (to < height) {
      const least = to - slice * CUT_UP;
      let at = to;
      for (let moved = true; moved && at >= least; ) {
        moved = false;
        for (const [top, bottom] of small) {
          if (top < at && bottom > at) {
            at = Math.floor(top);
            moved = true;
          }
        }
      }
      if (at >= least) to = at;
    }
    out.push([from, to]);
    from = to;
  }
  const [last, end] = out[out.length - 1];
  if (out.length > 1 && end === height && end - last < TAIL && !blocks.some(([, bottom]) => bottom > last)) out.pop();
  return out;
}

// The page keeps its layout: one that is wider than the sheet is scaled down as a whole.
function plan(page, landscape) {
  const [wide, high] = landscape ? [PAPER[1], PAPER[0]] : PAPER;
  const k = Math.min(PT, (wide - 2 * MARGIN) / page.width);
  const blocks = page.blocks.concat(page.runs.map((r) => [r[2], r[2] + r[4]]));
  return { wide, high, k, left: (wide - page.width * k) / 2, slices: cuts(page.height, Math.floor((high - 2 * MARGIN) / k), blocks) };
}

// From CSS pixels of the page to points on one sheet, counted from its lower edge.
function pageOf(page, sheet, from, to, data) {
  const { k, left } = sheet;
  const top = sheet.high - MARGIN;
  const down = (y) => top - (y - from) * k;
  const runs = [];
  for (const [text, x, y, w, h] of page.runs) {
    if (y + h / 2 >= from && y + h / 2 < to) runs.push([text, left + x * k, down(y + h * 0.79), h * 0.85 * k, w * k]);
  }
  const links = page.links
    .filter((l) => l[1] < to && l[3] > from)
    .map(([x0, y0, x1, y1, url]) => [left + x0 * k, down(Math.min(y1, to)), left + x1 * k, down(Math.max(y0, from)), url]);
  return { image: { data, x: left, y: down(to), w: page.width * k, h: (to - from) * k }, runs, links };
}

// Lower quality, then fewer pixels, until the picture of one sheet is small enough.
async function shoot(tabId, width, from, to, budget) {
  const scale = Math.min(2, SHOT_WIDTH / width);
  const rect = { x: 0, y: from, width, height: to - from };
  let data;
  for (const [quality, part] of [[80, 1], [60, 1], [45, 0.8], [35, 0.65]]) {
    const url = String(await chrome.tabs.captureTab(tabId, { format: "jpeg", quality, rect, scale: scale * part }));
    const text = atob(url.slice(url.indexOf(",") + 1));
    data = new Uint8Array(text.length);
    for (let i = 0; i < text.length; i++) data[i] = text.charCodeAt(i);
    if (data.length <= budget) break;
  }
  return data;
}

function base64(bytes) {
  let text = "";
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  return btoa(text);
}

function jpegSize(b) {
  for (let i = 2; i + 9 < b.length; ) {
    if (b[i] !== 0xff) break;
    const mark = b[i + 1];
    if (mark >= 0xc0 && mark <= 0xcf && mark !== 0xc4 && mark !== 0xc8 && mark !== 0xcc) {
      return { height: (b[i + 5] << 8) | b[i + 6], width: (b[i + 7] << 8) | b[i + 8], colors: b[i + 9] };
    }
    i += mark === 0xff ? 1 : 2 + ((b[i + 2] << 8) | b[i + 3]);
  }
  throw new Error("the browser sent no picture of the page -> try again: wisply pdf");
}

const u16 = (...values) => values.flatMap((n) => [(n >> 8) & 255, n & 255]);
const u32 = (n) => u16(n >>> 16, n & 65535);
const hex4 = (n) => n.toString(16).padStart(4, "0");
const num = (n) => String(Math.round(n * 100) / 100);

// A TrueType font of two empty glyphs, half an em wide: a viewer wants a font even for text nobody sees.
function emptyFont() {
  const tables = [
    ["glyf", [0, 0, 0, 0]],
    ["head", [...u32(0x10000), ...u32(0x10000), ...u32(0), ...u32(0x5f0f3cf5), ...u16(0, 1000), ...new Array(16).fill(0),
      ...u16(0, -200, 500, 800), ...u16(0, 8, 2, 0, 0)]],
    ["hhea", [...u32(0x10000), ...u16(800, -200, 0, 500, 0, 0, 500, 1, 0, 0), ...u16(0, 0, 0, 0), ...u16(0, 1)]],
    ["hmtx", u16(500, 0, 0)],
    ["loca", u16(0, 0, 0)],
    ["maxp", [...u32(0x10000), ...u16(2), ...new Array(26).fill(0)]],
  ];
  const head = [...u32(0x10000), ...u16(tables.length, 64, 2, tables.length * 16 - 64)];
  const body = [];
  const start = 12 + tables.length * 16;
  for (const [tag, bytes] of tables) {
    const full = bytes.concat(new Array((4 - (bytes.length % 4)) % 4).fill(0));
    let sum = 0;
    for (let i = 0; i < full.length; i += 4) sum = (sum + ((full[i] << 24) | (full[i + 1] << 16) | (full[i + 2] << 8) | full[i + 3])) >>> 0;
    head.push(...Array.from(tag, (c) => c.charCodeAt(0)), ...u32(sum), ...u32(start + body.length), ...u32(bytes.length));
    body.push(...full);
  }
  return new Uint8Array(head.concat(body));
}

// One font for all text: two-byte numbers, no shapes, and the table from a number back to its letter.
function putFont(set, ids, cids) {
  const { font, cidFont, descriptor, file, gids, unicode } = ids;
  set(font, "<</Type/Font/Subtype/Type0/BaseFont/Wisply/Encoding/Identity-H/DescendantFonts[" + cidFont + " 0 R]/ToUnicode " + unicode + " 0 R>>");
  set(
    cidFont,
    "<</Type/Font/Subtype/CIDFontType2/BaseFont/Wisply/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>" +
      "/FontDescriptor " + descriptor + " 0 R/DW 500/CIDToGIDMap " + gids + " 0 R>>",
  );
  set(
    descriptor,
    "<</Type/FontDescriptor/FontName/Wisply/Flags 4/FontBBox[0 -200 500 800]/ItalicAngle 0/Ascent 800/Descent -200" +
      "/CapHeight 800/StemV 80/FontFile2 " + file + " 0 R>>",
  );
  const ttf = emptyFont();
  set(file, "<</Length1 " + ttf.length + ">>", ttf);
  const map = new Uint8Array((cids.size + 1) * 2);
  for (let i = 1; i < map.length; i += 2) map[i] = 1;
  set(gids, "<<>>", map);
  const pairs = Array.from(cids, ([letter, n]) => "<" + hex4(n) + "> <" + Array.from({ length: letter.length }, (_, i) => hex4(letter.charCodeAt(i))).join("") + ">");
  let table = "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo <</Registry (Adobe) /Ordering (UCS) /Supplement 0>> def\n";
  table += "/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n";
  for (let i = 0; i < pairs.length; i += 100) {
    const some = pairs.slice(i, i + 100);
    table += some.length + " beginbfchar\n" + some.join("\n") + "\nendbfchar\n";
  }
  set(unicode, "<<>>", table + "endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend");
}

// The file itself. doc: { title, width, height, pages: [{ image, runs, links }] }, all sizes in points.
export function writePdf(doc) {
  const objects = [];
  const reserve = () => objects.push(null);
  const set = (id, dict, stream) => {
    objects[id - 1] = stream === undefined ? [dict] : [dict.slice(0, -2) + "/Length " + stream.length + ">>\nstream\n", stream, "\nendstream"];
  };
  const add = (dict, stream) => {
    const id = reserve();
    set(id, dict, stream);
    return id;
  };
  const [catalog, tree, font, cidFont, descriptor, file, gids, unicode, info] = Array.from({ length: 9 }, reserve);
  // Every letter the pages use gets a number of its own; the ToUnicode table leads back to it.
  const cids = new Map();
  const code = (text) => {
    let hex = "";
    for (const letter of text) {
      let n = cids.get(letter);
      if (n === undefined && cids.size < 65535) cids.set(letter, (n = cids.size + 1));
      hex += hex4(n || 1);
    }
    return hex;
  };

  const kids = doc.pages.map(({ image, runs, links }) => {
    const size = jpegSize(image.data);
    const space = size.colors === 1 ? "DeviceGray" : "DeviceRGB";
    const picture = add(
      "<</Type/XObject/Subtype/Image/Width " + size.width + "/Height " + size.height + "/ColorSpace/" + space + "/BitsPerComponent 8/Filter/DCTDecode>>",
      image.data,
    );
    let draw = "q " + num(image.w) + " 0 0 " + num(image.h) + " " + num(image.x) + " " + num(image.y) + " cm /P Do Q\nBT 3 Tr\n";
    for (const [text, x, y, height, width] of runs) {
      const hex = code(text);
      const stretch = (100 * width) / ((height / 2) * (hex.length / 4));
      draw += "/F " + num(height) + " Tf " + num(stretch) + " Tz 1 0 0 1 " + num(x) + " " + num(y) + " Tm <" + hex + "> Tj\n";
    }
    const content = add("<<>>", draw + "ET");
    const notes = links.map(([x0, y0, x1, y1, url]) =>
      add("<</Type/Annot/Subtype/Link/Rect[" + [x0, y0, x1, y1].map(num).join(" ") + "]/Border[0 0 0]/A<</S/URI/URI(" + url.replace(/[\\()]/g, "\\$&") + ")>>>>"),
    );
    return add(
      "<</Type/Page/Parent " + tree + " 0 R/MediaBox[0 0 " + num(doc.width) + " " + num(doc.height) + "]/Contents " + content + " 0 R" +
        "/Resources<</XObject<</P " + picture + " 0 R>>/Font<</F " + font + " 0 R>>>>/Annots[" + notes.map((n) => n + " 0 R").join(" ") + "]>>",
    );
  });

  set(catalog, "<</Type/Catalog/Pages " + tree + " 0 R>>");
  set(tree, "<</Type/Pages/Count " + kids.length + "/Kids[" + kids.map((n) => n + " 0 R").join(" ") + "]>>");
  putFont(set, { font, cidFont, descriptor, file, gids, unicode }, cids);
  const title = Array.from({ length: doc.title.length }, (_, i) => hex4(doc.title.charCodeAt(i))).join("");
  set(info, "<</Producer(Wisply)/Title<feff" + title + ">>>");

  // Strings here are one byte per letter; pictures and the font are bytes already.
  const parts = ["%PDF-1.5\n%\xe2\xe3\xcf\xd3\n"];
  let length = parts[0].length;
  const push = (part) => {
    parts.push(part);
    length += part.length;
  };
  const offsets = objects.map((body, i) => {
    const at = length;
    push(i + 1 + " 0 obj\n");
    body.forEach(push);
    push("\nendobj\n");
    return at;
  });
  const xref = length;
  push("xref\n0 " + (objects.length + 1) + "\n0000000000 65535 f \n" + offsets.map((o) => String(o).padStart(10, "0") + " 00000 n \n").join(""));
  push("trailer\n<</Size " + (objects.length + 1) + "/Root " + catalog + " 0 R/Info " + info + " 0 R>>\nstartxref\n" + xref + "\n%%EOF\n");
  const out = new Uint8Array(length);
  let at = 0;
  for (const part of parts) {
    if (typeof part === "string") for (let i = 0; i < part.length; i++) out[at++] = part.charCodeAt(i);
    else {
      out.set(part, at);
      at += part.length;
    }
  }
  return out;
}
