(function () {
  var OUT = "@OUT@", SRC = "@SRC@";
  function str(s) {
    return '"' + String(s).replace(/[\\"]/g, "\\$&").replace(/[\u0000-\u001f]/g, function (c) {
      return "\\u" + ("0000" + c.charCodeAt(0).toString(16)).slice(-4);
    }) + '"';
  }
  function json(v) {
    if (v === null || v === undefined) return "null";
    if (typeof v === "number") return isFinite(v) ? String(v) : "0";
    if (typeof v === "boolean") return String(v);
    if (typeof v === "string") return str(v);
    var out = [], k;
    if (v instanceof Array) {
      for (k = 0; k < v.length; k++) out.push(json(v[k]));
      return "[" + out.join(",") + "]";
    }
    for (k in v) if (v.hasOwnProperty(k)) out.push(str(k) + ":" + json(v[k]));
    return "{" + out.join(",") + "}";
  }
  function keys(p, layer, step) {
    if (!p) return null;
    if (p.numKeys < 1 && !p.expressionEnabled) return { v: p.value };
    var all = [], t = Math.max(layer.inPoint, 0), end = Math.min(layer.outPoint, layer.containingComp.duration);
    for (; t <= end + step / 2 && all.length < 2000; t += step) all.push([t, p.valueAtTime(t, false)]);
    return { k: all };
  }
  function layerOf(l, step) {
    var o = { name: l.name, start: l.startTime, from: l.inPoint, to: l.outPoint, stretch: l.stretch, on: l.enabled, sound: false };
    var t = l.property("ADBE Transform Group");
    if (t) {
      o.pos = keys(t.property("ADBE Position"), l, step);
      if (t.property("ADBE Position").dimensionsSeparated) {
        o.px = keys(t.property("ADBE Position_0"), l, step);
        o.py = keys(t.property("ADBE Position_1"), l, step);
      }
      o.anchor = keys(t.property("ADBE Anchor Point"), l, step);
      o.scale = keys(t.property("ADBE Scale"), l, step);
      o.rot = keys(t.property("ADBE Rotate Z"), l, step);
      o.opacity = keys(t.property("ADBE Opacity"), l, step);
    }
    if (l.parent) o.parent = true;
    if (l.adjustmentLayer) o.adjust = true;
    var text = l.property("ADBE Text Properties");
    if (text) {
      var d = text.property("ADBE Text Document").value;
      o.text = { words: d.text, size: d.fontSize, color: d.applyFill ? d.fillColor : [1, 1, 1] };
    } else if (l.source) {
      o.w = l.source.width; o.h = l.source.height;
      if (l.source instanceof CompItem) o.comp = l.source.id;
      else if (l.source.mainSource instanceof SolidSource) o.solid = l.source.mainSource.color;
      else if (l.source.file) { o.file = l.source.file.fsName; o.sound = !l.source.hasVideo; }
    } else o.other = true;
    var fx = l.property("ADBE Effect Parade"), names = [];
    if (fx) for (var i = 1; i <= fx.numProperties; i++) names.push(fx.property(i).name);
    o.fx = names;
    return o;
  }
  var result = { comps: [] };
  try {
    app.beginSuppressDialogs();
    if (!app.project.file || app.project.file.fsName !== new File(SRC).fsName) {
      if (app.project.dirty) throw new Error("save the open project in After Effects first");
      app.open(new File(SRC));
    }
    var first = app.project.activeItem instanceof CompItem ? app.project.activeItem.id : 0, most = 0;
    for (var i = 1; i <= app.project.numItems; i++) {
      var c = app.project.item(i);
      if (!(c instanceof CompItem)) continue;
      var o = { id: c.id, name: c.name, w: c.width, h: c.height, fps: c.frameRate, duration: c.duration, bg: c.bgColor, layers: [] };
      for (var j = c.numLayers; j >= 1; j--) {
        if (c.layer(j).inPoint < c.duration) o.layers.push(layerOf(c.layer(j), Math.max(1 / c.frameRate, c.duration / 1500)));
      }
      if (!first && o.layers.length > most) { most = o.layers.length; result.main = c.id; }
      result.comps.push(o);
    }
    if (first) result.main = first;
  } catch (e) { result.error = String(e.message || e); }
  app.endSuppressDialogs(false);
  var f = new File(OUT + ".part");
  f.encoding = "UTF-8";
  f.open("w"); f.write(json(result)); f.close();
  f.rename(OUT.replace(/^.*[\/\\]/, ""));
})();
