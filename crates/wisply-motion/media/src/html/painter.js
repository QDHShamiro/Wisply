// Runs in the windows of the painter (see painter.rs). A page sits in an
// iframe inside a canvas. For every frame it is moved to a time, and a
// snapshot of it goes to a worker. The worker draws it on the graphics card
// and writes the pixels into a slot of the ring file.
const fw = (() => {
  function work() {
    let device, file, ring, size;
    let slots = [];

    const start = async ({ name, token }) => {
      const adapter = await navigator.gpu?.requestAdapter({ powerPreference: "high-performance" });
      if (!adapter) return "no WebGPU";
      if (adapter.info.isFallbackAdapter) return "no graphics card";
      device = await adapter.requestDevice();
      if (!device.queue.drawElementImageToTexture) return "no HTML in Canvas";
      device.lost.then((i) => postMessage({ lost: i.message }));
      device.onuncapturederror = (e) => postMessage({ lost: e.error.message });
      const dir = await navigator.storage.getDirectory();
      file = await dir.getFileHandle(name, { create: true });
      // The token tells which file in the browser's folder this is.
      const mark = await file.createSyncAccessHandle();
      mark.truncate(0);
      mark.write(new TextEncoder().encode(token));
      mark.close();
      return "";
    };

    const resize = async ({ canvas, w, h, wide, high, row, count }) => {
      for (const s of slots) {
        s.texture.destroy();
        s.buffer.destroy();
      }
      ring ??= await file.createSyncAccessHandle({ mode: "readwrite-unsafe" });
      ring.truncate(row * h * count);
      // Only the device of its canvas can draw a snapshot.
      const context = canvas.getContext("webgpu");
      context.configure({ device, format: "rgba8unorm", alphaMode: "premultiplied" });
      size = { w, h, wide, high, row, context };
      const { COPY_SRC, COPY_DST, TEXTURE_BINDING, RENDER_ATTACHMENT } = GPUTextureUsage;
      slots = Array.from({ length: count }, () => ({
        texture: device.createTexture({
          size: [wide.px, high.px],
          format: "rgba8unorm",
          usage: COPY_SRC | COPY_DST | TEXTURE_BINDING | RENDER_ATTACHMENT,
        }),
        buffer: device.createBuffer({
          size: row * h,
          usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST,
        }),
      }));
    };

    const draw = async ({ image, slot }) => {
      const { w, h, wide, high, row } = size;
      const { texture, buffer } = slots[slot];
      // A bit more than the picture, in whole CSS pixels that are whole pixels
      // too. Edge cuts the size of any other canvas down to whole pixels and
      // squeezes what is in it.
      const part = { sourceX: 0, sourceY: 0, sourceWidth: wide.css, sourceHeight: high.css };
      device.queue.drawElementImageToTexture(
        { source: image, ...part },
        { texture, size: { width: wide.px, height: high.px }, premultipliedAlpha: true },
      );
      const enc = device.createCommandEncoder();
      enc.copyTextureToBuffer({ texture }, { buffer, bytesPerRow: row }, [w, h]);
      device.queue.submit([enc.finish()]);
      image.close();
      await buffer.mapAsync(GPUMapMode.READ);
      ring.write(new Uint8Array(buffer.getMappedRange()), { at: slot * row * h });
      buffer.unmap();
    };

    const jobs = { start, resize, draw };
    onmessage = async ({ data }) => {
      try {
        postMessage({ id: data.id, value: await jobs[data.job](data) });
      } catch (e) {
        postMessage({ id: data.id, error: String(e) });
      }
    };
  }

  const calls = new Map();
  let worker, lost, page;
  let count = 0;
  // Everything that touches the page, one after the other.
  let line = Promise.resolve();

  const ask = (job, move = []) =>
    new Promise((ok, no) => {
      if (lost) return no(Error(lost));
      calls.set(++count, { ok, no });
      worker.postMessage({ ...job, id: count }, move);
    });

  const inLine = (task) => {
    const done = line.then(task);
    line = done.catch(() => {});
    return done;
  };

  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const drawn = () => new Promise((r) => requestAnimationFrame(r));

  // A snapshot puts a canvas in the corner of the page, unless the canvas has
  // a coordinate system of its own. Both of these give it one. The first also
  // lifts it above what the page draws over it when it has no position; the
  // second does not, but hides it when it is turned away and even ends the
  // browser when it is mirrored.
  const OWN = `@layer {
    [fw-own="move"] { transform: translate(0) }
    [fw-own="back"] { backface-visibility: hidden }
  }`;

  const turned = (view, el) => {
    for (let e = el; e; e = e.parentElement) {
      const { transform, rotate, scale } = view.getComputedStyle(e);
      if (rotate !== "none" || scale !== "none") return true;
      if (transform === "none") continue;
      const m = new DOMMatrix(transform);
      if (!m.is2D || m.a * m.d <= m.b * m.c) return true;
    }
    return false;
  };

  const placeCanvases = (doc, styled, inTurned = false) => {
    const view = doc.defaultView;
    const canvases = doc.getElementsByTagName("canvas");
    if (canvases.length && !styled.has(doc)) {
      styled.add(doc);
      const sheet = new view.CSSStyleSheet();
      sheet.replaceSync(OWN);
      doc.adoptedStyleSheets.push(sheet);
    }
    for (const c of canvases) {
      const { position, transform } = view.getComputedStyle(c);
      let way = "";
      if (transform === "none" || transform === "matrix(1, 0, 0, 1, 0, 0)") {
        way = position !== "static" || inTurned || turned(view, c) ? "move" : "back";
      }
      if (way !== (c.getAttribute("fw-own") ?? "")) c.setAttribute("fw-own", way);
    }
    for (const f of doc.getElementsByTagName("iframe")) {
      if (f.contentDocument) placeCanvases(f.contentDocument, styled, inTurned || turned(view, f));
    }
  };

  // Loads pictures the page shows only later. A tab that takes a second per
  // frame gets them in time; here they would come frames late.
  const preload = async (view) => {
    const { document: doc } = view;
    const urls = new Set();
    const add = (css, base) => {
      for (const [, , url] of css.matchAll(/url\((["']?)(.*?)\1\)/g)) {
        if (!/^(data:|#)/.test(url)) urls.add(new URL(url, base).href);
      }
    };
    for (const sheet of doc.styleSheets) {
      try {
        for (const rule of sheet.cssRules) {
          if (!(rule instanceof view.CSSFontFaceRule)) add(rule.cssText, sheet.href ?? doc.baseURI);
        }
      } catch {
        // A sheet from another site cannot be read.
      }
    }
    for (const el of doc.querySelectorAll('[style*="url("]')) add(el.getAttribute("style"), doc.baseURI);
    const pictures = [...urls].map((url) => Object.assign(new view.Image(), { src: url }));
    await Promise.race([Promise.allSettled(pictures.map((p) => p.decode())), sleep(5000)]);
    return pictures;
  };

  // A CSS length from `px` pixels on that is nearly whole pixels too.
  const whole = (px, zoom) => {
    const first = Math.ceil(px / zoom - 1e-6);
    let best = { off: 1 };
    for (let css = first; css <= first + 400 && best.off > 0.02; css++) {
      const end = Math.floor(css * zoom + 1e-6);
      const off = css * zoom - end;
      if (off < best.off) best = { off, css, px: end };
    }
    return best;
  };

  const open = async ({ url, width, height, zoom, w, h, row, count }) => {
    page?.canvas.remove();
    page = null;
    const canvas = document.createElement("canvas");
    const frame = document.createElement("iframe");
    const [wide, high] = [whole(w, zoom), whole(h, zoom)];
    canvas.width = wide.px;
    canvas.height = high.px;
    canvas.setAttribute("content", "drawable");
    frame.setAttribute("drawable", "");
    canvas.style.width = `${wide.css}px`;
    canvas.style.height = `${high.css}px`;
    frame.style.width = `${width}px`;
    frame.style.height = `${height}px`;
    // The picture can end a part of a pixel after the page. This makes room
    // for that in the frame, and the page in it stays as big as it is.
    const room = Math.ceil(1 / zoom);
    frame.style.padding = `0 ${Math.max(room, wide.css - width)}px ${Math.max(room, high.css - height)}px 0`;
    canvas.append(frame);
    document.body.append(canvas);
    await new Promise((r) => {
      frame.onload = r;
      frame.src = url;
    });
    const view = frame.contentWindow;
    const doc = view.document;
    // An iframe is only see-through when both sides have the same scheme.
    const scheme = view.getComputedStyle(doc.documentElement).colorScheme;
    const meta = doc.querySelector('meta[name="color-scheme"]')?.content;
    frame.style.colorScheme = scheme === "normal" && meta ? meta : scheme;
    const pictures = await preload(view);
    const offscreen = canvas.transferControlToOffscreen();
    await ask({ job: "resize", canvas: offscreen, w, h, wide, high, row, count }, [offscreen]);
    page = { canvas, frame, view, doc, pictures, given: new WeakSet(), styled: new WeakSet(), fonts: true };
    placeCanvases(doc, page.styled);
    return doc.getAnimations().length > 0 || typeof view.fwSeek === "function";
  };

  const seek = async (t) => {
    const { view, doc, given, styled } = page;
    for (const a of doc.getAnimations()) {
      a.pause();
      a.currentTime = t * 1000;
    }
    if (typeof view.fwSeek === "function") await view.fwSeek(t);
    // Pictures the page has just asked for. One that never comes is waited
    // for once.
    const late = [...doc.images].filter((i) => !i.complete && i.loading !== "lazy" && !given.has(i));
    if (late.length) {
      for (const i of late) given.add(i);
      await Promise.race([Promise.allSettled(late.map((i) => i.decode())), sleep(2000)]);
    }
    placeCanvases(doc, styled);
    // Asking for `ready` lays the page out, so it knows the fonts it needs
    // now. One that never comes is waited for once.
    if (page.fonts) page.fonts = await Promise.race([doc.fonts.ready, sleep(2000)]);
    // Observers and animation frames of the page react to the new state.
    await drawn();
  };

  const snapshot = () =>
    new Promise((ok, no) => {
      const { canvas, frame } = page;
      canvas.onpaint = () => {
        try {
          ok(canvas.captureElementImage(frame));
        } catch (e) {
          no(e);
        }
      };
      canvas.requestPaint();
    });

  return {
    // Why this browser cannot paint pages, or nothing.
    async start(name, token) {
      const canvas = HTMLCanvasElement.prototype;
      if (!canvas.captureElementImage || !canvas.requestPaint) return "no HTML in Canvas";
      worker = new Worker(URL.createObjectURL(new Blob([`(${work})()`], { type: "text/javascript" })));
      worker.onmessage = ({ data }) => {
        if ("lost" in data) {
          lost = `graphics card lost: ${data.lost}`;
          for (const { no } of calls.values()) no(Error(lost));
          calls.clear();
          return;
        }
        const call = calls.get(data.id);
        calls.delete(data.id);
        if ("error" in data) call?.no(Error(data.error));
        else call?.ok(data.value);
      };
      return ask({ job: "start", name, token });
    },
    // Loads a page in place of the last one. True when it moves.
    open: (job) => inLine(() => open(job)),
    // Moves the page through `times` without drawing it.
    pass: (times) =>
      inLine(async () => {
        for (const t of times) await seek(t);
      }),
    // Draws the page at `t` into a slot.
    async draw(t, slot) {
      const image = await inLine(async () => {
        await seek(t);
        return snapshot();
      });
      return ask({ job: "draw", image, slot }, [image]);
    },
  };
})();
