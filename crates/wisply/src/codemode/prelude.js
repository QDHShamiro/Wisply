(function (start, print, facts, evaluate) {
  "use strict";
  const g = globalThis;
  const info = JSON.parse(facts);
  const waiting = new Map();
  const calls = [];
  let seq = 0;

  const here = () => String(new Error().stack || "");
  const placed = (e, at) => {
    if (at) e.stack = at;
    return e;
  };

  const call = (kind, payload, at) =>
    new Promise((resolve, reject) => {
      const id = ++seq;
      waiting.set(id, [resolve, reject, at === undefined ? here() : at]);
      start(id, kind, typeof payload === "string" ? payload : JSON.stringify(payload));
    });

  const settle = (id, ok, text) => {
    const pair = waiting.get(id);
    if (!pair) return;
    waiting.delete(id);
    if (ok) pair[0](text);
    else pair[1](placed(new Error(text), pair[2]));
  };

  const lf = (text) => String(text === undefined || text === null ? "" : text).replace(/\r\n/g, "\n");

  class Output {
    constructor(r) {
      this.stdout = lf(r.stdout);
      this.stderr = lf(r.stderr);
      this.exitCode = r.code;
    }
    get ok() {
      return this.exitCode === 0;
    }
    get length() {
      return this.stdout.length;
    }
    text() {
      return this.stdout;
    }
    lines() {
      return lines(this.stdout);
    }
    json() {
      return JSON.parse(this.stdout);
    }
    toString() {
      return this.stdout;
    }
    toJSON() {
      if (this.exitCode === 0 && !this.stderr.trim()) return this.stdout.trimEnd();
      return { exitCode: this.exitCode, stdout: this.stdout.trimEnd(), stderr: this.stderr.trimEnd() };
    }
  }
  for (const name of Object.getOwnPropertyNames(String.prototype)) {
    const f = String.prototype[name];
    if (typeof f !== "function" || name in Output.prototype) continue;
    Object.defineProperty(Output.prototype, name, {
      value(...a) {
        return f.apply(this.stdout, a);
      },
    });
  }

  // What wisply`...`.nothrow() gives: {ok, code, out} that also reads like its text (.split, .includes, `${r}`).
  class Reply {
    constructor(r) {
      this.ok = r.code === 0;
      this.code = r.code;
      this.out = r.out;
    }
    get length() {
      return this.out.length;
    }
    toString() {
      return this.out;
    }
    toJSON() {
      return { ok: this.ok, code: this.code, out: this.out };
    }
  }
  for (const name of Object.getOwnPropertyNames(String.prototype)) {
    const f = String.prototype[name];
    if (typeof f !== "function" || name in Reply.prototype) continue;
    Object.defineProperty(Reply.prototype, name, {
      value(...a) {
        return f.apply(this.out, a);
      },
    });
  }

  class ShellError extends Error {
    constructor(out, label) {
      const tail = lines(out.stderr.trim() ? out.stderr : out.stdout).slice(-6).join("\n");
      super(`exit ${out.exitCode} from: ${label}` + (tail ? `\n${tail}` : ""));
      this.name = "ShellError";
      this.exitCode = out.exitCode;
      this.stdout = out.stdout;
      this.stderr = out.stderr;
    }
  }

  const lines = (text) => text.split(/\r?\n/).filter((l) => l !== "");
  const swap = (k, v) =>
    v instanceof Map ? Object.fromEntries(v) : v instanceof Set ? [...v] : typeof v === "bigint" ? String(v) : v;

  const str = (v) => {
    if (v === null || v === undefined) return "";
    if (typeof v === "string") return v;
    if (v instanceof Output) return v.stdout.replace(/(\r?\n)+$/, "");
    if (typeof v === "object") {
      try {
        return JSON.stringify(v, swap);
      } catch (e) {
        return String(v);
      }
    }
    return String(v);
  };

  const one = (v) => {
    if (typeof v === "string") return v;
    if (v === undefined) return "undefined";
    if (typeof v === "function") return `[function ${v.name || "anonymous"}]`;
    if (v instanceof Error) return `${v.name}: ${v.message}`;
    try {
      const text = JSON.stringify(v, swap);
      return text === undefined ? String(v) : text;
    } catch (e) {
      return String(v);
    }
  };

  const show = (v) => (Array.isArray(v) ? v.map(one).join("\n") : one(v instanceof Output ? v.toJSON() : v));

  const pieces = (raws, values) => {
    const out = [];
    raws.forEach((raw, i) => {
      const text = raw.replace(/\\(\$\{|`)/g, "$1");
      if (text) out.push({ raw: text });
      if (i >= values.length) return;
      const v = values[i];
      if (Array.isArray(v)) out.push({ args: v.map(str) });
      else if (v && typeof v === "object" && typeof v.raw === "string" && !(v instanceof Output)) out.push({ raw: v.raw });
      else out.push({ arg: str(v) });
    });
    return out;
  };

  const label = (parts) =>
    parts
      .map((p) => (p.raw !== undefined ? p.raw : p.args !== undefined ? p.args.join(" ") : p.arg))
      .join("")
      .trim()
      .slice(0, 160);

  class Call {
    constructor(kind, payload, name) {
      this.kind = kind;
      this.payload = payload;
      this.name = name;
      this.throws = true;
      this.seen = false;
      this.failed = "";
      this.promise = null;
      this.at = here();
      calls.push(this);
      Promise.resolve().then(() =>
        this.run().catch((e) => {
          this.failed = String((e && e.message) || e).split("\n")[0];
        }),
      );
    }
    run() {
      if (!this.promise) this.promise = call(this.kind, this.payload, this.at).then((text) => this.done(JSON.parse(text)));
      return this.promise;
    }
    then(a, b) {
      this.seen = true;
      return this.run().then(a, b);
    }
    catch(b) {
      this.seen = true;
      return this.run().catch(b);
    }
    finally(f) {
      this.seen = true;
      return this.run().finally(f);
    }
    nothrow() {
      this.throws = false;
      return this;
    }
  }

  class ShellCall extends Call {
    done(r) {
      const out = new Output(r);
      if (out.exitCode !== 0 && this.throws) throw placed(new ShellError(out, this.name), this.at);
      return out;
    }
    quiet() {
      return this;
    }
    cwd(dir) {
      this.payload.cwd = str(dir);
      return this;
    }
    env(vars) {
      const env = this.payload.env || {};
      for (const key of Object.keys(vars || {})) env[key] = str(vars[key]);
      this.payload.env = env;
      return this;
    }
    timeout(ms) {
      this.payload.timeout = Number(ms) || 0;
      return this;
    }
    stdin(text) {
      this.payload.stdin = str(text);
      return this;
    }
    text() {
      return this.then((o) => o.stdout);
    }
    lines() {
      return this.then((o) => o.lines());
    }
    json() {
      return this.then((o) => o.json());
    }
  }

  class WisplyCall extends Call {
    done(r) {
      if (r.run) return this.saved(r.run);
      if (r.code !== 0 && this.throws) {
        const e = new Error(r.out);
        e.name = "WisplyError";
        e.code = r.code;
        throw placed(e, this.at);
      }
      return this.throws ? r.out : new Reply(r);
    }
    // wisply`run x` of a saved script: its result as text, like every other command gives it.
    async saved({ name, args }) {
      try {
        const got = await saved(name, args, this.at);
        const out = got === undefined || got === null ? "ok" : show(got);
        return this.throws ? out : new Reply({ code: 0, out });
      } catch (e) {
        if (this.throws) throw e;
        return new Reply({ code: 1, out: `err: ${e.message}` });
      }
    }
    text() {
      return this.then((r) => (typeof r === "string" ? r : r.out));
    }
    lines() {
      return this.text().then(lines);
    }
    json() {
      return this.text().then((t) => JSON.parse(t));
    }
  }

  const tagged = (first) => Array.isArray(first) && Array.isArray(first.raw);

  const $ = (first, ...values) => {
    const parts = tagged(first) ? pieces(first.raw, values) : [{ raw: [first, ...values].map(str).join(" ") }];
    return new ShellCall("sh", { parts }, label(parts));
  };

  const command = (first, ...rest) => {
    if (tagged(first)) {
      const parts = pieces(first.raw, rest);
      return new WisplyCall("wisply", { parts }, "wisply " + label(parts));
    }
    if (Array.isArray(first) || rest.length) {
      const argv = (Array.isArray(first) ? first : [first, ...rest]).map(str);
      return new WisplyCall("wisply", { argv }, "wisply " + argv.join(" ").slice(0, 160));
    }
    return new WisplyCall("wisply", { line: str(first) }, "wisply " + str(first).slice(0, 160));
  };

  const plain = (v) => !!v && typeof v === "object" && Object.getPrototypeOf(v) === Object.prototype;
  const flag = (k) => (k.length === 1 ? "-" : "--") + k.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
  const flags = (o) =>
    Object.entries(o).flatMap(([k, v]) =>
      v === false || v === null || v === undefined ? [] : v === true ? [flag(k)] : [flag(k), str(v)],
    );
  const verb = (name) => (...given) => {
    const opts = given.length && plain(given[given.length - 1]) ? given.pop() : null;
    const real = name.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
    return command([real, ...given.map(str), ...(opts ? flags(opts) : [])]);
  };
  const OWN_KEYS = new Set(["apply", "bind", "toString", "constructor", "prototype", "length", "name", "then"]);
  const wisply = new Proxy(command, {
    get: (target, key, recv) =>
      typeof key !== "string" || OWN_KEYS.has(key) ? Reflect.get(target, key, recv) : verb(key),
  });

  class McpError extends Error {
    constructor(text) {
      super(text);
      this.name = "McpError";
    }
  }

  // What a tool gives: its data as an object that still reads as text where text is wanted (`${r}`, JSON.parse(r)).
  const useful = (r) => {
    const files = r.files || [];
    const text = [r.text, ...files].filter(Boolean).join("\n");
    if (!r.data) return text;
    if (files.length) return Array.isArray(r.data) ? { data: r.data, files } : { ...r.data, files };
    Object.defineProperty(r.data, "toString", { value: () => text || JSON.stringify(r.data), enumerable: false });
    return r.data;
  };

  class ToolCall extends Call {
    run() {
      if (!this.promise) {
        const failed = (e) => {
          const error = new McpError(String(e.message));
          if (this.throws) throw placed(error, this.at);
          return { ok: false, error: error.message, toString: () => error.message };
        };
        const worked = (text) => {
          const value = useful(JSON.parse(text));
          return this.throws ? value : { ok: true, value };
        };
        this.promise = call(this.kind, this.payload, this.at).then(worked, failed);
      }
      return this.promise;
    }
    timeout(ms) {
      this.payload.timeout = Number(ms) || 0;
      return this;
    }
  }

  const OF_JS = new Set(["then", "toJSON", "toString", "valueOf", "constructor", "prototype", "name"]);
  const named = (target, make) =>
    new Proxy(target, {
      get: (of, key, recv) => (typeof key !== "string" || OF_JS.has(key) ? Reflect.get(of, key, recv) : make(key)),
    });
  const ask = (payload, name) => new ToolCall("mcp", payload, name);
  const server = (name) => {
    const about = (tool) => ask({ server: name, tool: str(tool) }, `mcp.${name}`);
    Object.defineProperty(about, "name", { value: `mcp.${name}() lists its tools` });
    return named(about, (tool) => (...values) => {
      const given = JSON.parse(JSON.stringify(values, swap));
      return ask({ server: name, tool, given }, `mcp.${name}.${tool}`);
    });
  };
  const mcp = named((words) => ask({ words: str(words) }, "mcp"), server);

  const read = (path) => call("read", { path: str(path) });
  // write`path`: the first line names the file, the rest is taken as typed (`\\n` stays `\\n`).
  const typed = (first, values) => {
    const text = first.raw.map((raw, i) => lf(raw).replace(/\\(\$\{|`)/g, "$1") + (i < values.length ? str(values[i]) : "")).join("");
    const [, path, rest] = /^\s*([^\n]*)\n?([^]*)$/.exec(text);
    return { path: path.trim(), text: rest };
  };
  const write = (path, ...rest) =>
    call("write", tagged(path) ? typed(path, rest) : { path: str(path), text: str(rest[0]) }).then(() => undefined);
  const edit = (path, from, to, all, ...more) => {
    if (tagged(path) || to === undefined || typeof all === "string" || more.length)
      throw placed(new Error("one place per edit: await edit(path, from, to)"), here());
    const every = all === true || (!!all && all.all === true);
    return call("edit", { path: str(path), from: str(from), to: str(to), all: every }).then(Number);
  };
  const glob = (pattern, dir) =>
    call("glob", { pattern: str(pattern), cwd: dir === undefined ? "" : str(dir && dir.cwd !== undefined ? dir.cwd : dir) }).then(
      (text) => JSON.parse(text),
    );
  const sleep = (ms) => call("sleep", String(Math.max(0, Number(ms) || 0))).then(() => undefined);

  // What a value looks like as code inside the page.
  const literal = (v) =>
    typeof v === "function" || v instanceof RegExp ? `(${v})` : v === undefined ? "undefined" : JSON.stringify(v, swap);
  const IN_PAGE =
    '(k,v)=>v instanceof Element?(v.innerText||v.value||"").trim():v instanceof NodeList||v instanceof HTMLCollection||v instanceof Set?[...v]:v';
  const inPage = (fn, values) =>
    command(["js", "--whole", `Promise.resolve((${fn})(${values.map(literal).join(",")})).then(r=>JSON.stringify(r,${IN_PAGE}))`]).then(
      (text) => (text === "undefined" ? undefined : JSON.parse(text)),
    );
  const PICK = `(css,what)=>[...document.querySelectorAll(css)].map((e)=>typeof what==="function"?what(e):what?e[what]??e.getAttribute(what):(e.innerText||e.value||"").replace(/\\s+/g," ").trim()).filter((v)=>v!==""&&v!=null)`;
  const PAGE_CODE = /^(document|window|location)\b|=>|;/;
  const PAGE_MS = 8000;

  // Data out of the open page: page(".price") waits for the elements and gives their texts, page("a", "href") one
  // property, page("tr", (e) => ...) what the function makes of each, page((x) => ..., x) runs any code there.
  const page = async (what, ...rest) => {
    if (typeof what === "function") return inPage(what, rest);
    if (PAGE_CODE.test(str(what))) return inPage(`()=>(${str(what)})`, []);
    const end = Date.now() + (rest[1] === undefined ? PAGE_MS : Number(rest[1]) || 0);
    let last = "";
    for (;;) {
      const got = await inPage(PICK, [str(what), rest[0]]);
      const now = JSON.stringify(got);
      if ((got.length && now === last) || Date.now() >= end) return got;
      last = now;
      await sleep(120);
    }
  };

  // Waits for a text on the page, or until the function gives something, and hands that back.
  const until = async (test, ms = 15000) => {
    if (typeof test !== "function") {
      await command(["wait", str(test), "--timeout", `${Math.ceil(ms / 1000)}s`]);
      return true;
    }
    const there = /\b(document|location)\./.test(String(test)) && !/\b(page|wisply)\b/.test(String(test));
    const end = Date.now() + ms;
    for (;;) {
      let why = "";
      try {
        const got = await (there ? inPage(test, []) : test());
        if (Array.isArray(got) ? got.length : got) return got;
      } catch (e) {
        if (e instanceof ReferenceError) throw e;
        why = ` (${String((e && e.message) || e).split("\n")[0]})`;
      }
      if (Date.now() >= end) throw new Error(`still not so after ${ms / 1000} s: ${String(test).slice(0, 100)}${why}`);
      await sleep(200);
    }
  };

  // A saved script as a function: run.pageTitle({url}) or run("page-title", {url}). Its check runs too.
  const RUNS_MAX = 200;
  let runs = 0;
  const saved = async (name, given, at) => {
    if (++runs > RUNS_MAX) throw placed(new Error(`more than ${RUNS_MAX} saved scripts in one run: does one call itself?`), at);
    const values = Object.fromEntries(Object.entries(given || {}).map(([k, v]) => [k, str(v)]));
    const r = JSON.parse(await call("saved", { name, args: values }, at));
    if (!r.code) return command(["run", r.name, ...Object.entries(values).map(([k, v]) => `${k}=${v}`)]);
    const started = Date.now();
    const report = (error) => {
      const said = { routine: r.name, ok: !error, ms: Date.now() - started, error, checked: !!r.check && !error, rounds: 1 };
      call("ran", said, "").catch(() => {});
    };
    try {
      const got = await deep((await evaluate(r.code, JSON.stringify(r.args))).value, 0);
      if (r.check) {
        const result = got === undefined || got === null ? "ok" : show(got);
        const good = await deep((await evaluate(r.check, JSON.stringify({ ...r.args, result }))).value, 0);
        if (good === false) throw new Error("its check returned false");
      }
      report("");
      return got;
    } catch (e) {
      const why = String((e && e.message) || e);
      const line = /\bsaved\.js:(\d+)/.exec(String((e && e.stack) || ""));
      report(why.split("\n")[0]);
      throw placed(new Error(`${r.name}${line ? ` line ${line[1]}` : ""}: ${why}`), at);
    }
  };
  const run = named((name, given) => saved(str(name), given, here()), (key) => (given) =>
    saved(key.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase()), given, here()),
  );

  const timers = new Map();
  let timerSeq = 0;
  g.setTimeout = (fn, ms, ...args) => {
    const id = ++timerSeq;
    timers.set(id, true);
    sleep(ms).then(() => {
      if (timers.delete(id) && typeof fn === "function") fn(...args);
    });
    return id;
  };
  g.clearTimeout = (id) => {
    timers.delete(id);
  };

  const log = (...args) => print(args.map((a) => (typeof a === "string" ? a : show(a))).join(" "));
  g.console = { log, info: log, warn: log, error: log, debug: log };

  const deep = async (v, depth) => {
    if (depth > 8 || v === null || typeof v !== "object") return v;
    if (typeof v.then === "function") return deep(await v, depth + 1);
    if (Array.isArray(v)) return Promise.all(v.map((x) => deep(x, depth + 1)));
    const proto = Object.getPrototypeOf(v);
    if (proto !== Object.prototype && proto !== null) return v;
    const out = {};
    for (const key of Object.keys(v)) out[key] = await deep(v[key], depth + 1);
    return out;
  };

  const explain = (e) => {
    if (e instanceof Error || (e && typeof e === "object" && "message" in e)) {
      return { ok: false, name: String(e.name || "Error"), message: String(e.message), stack: String(e.stack || "") };
    }
    return { ok: false, name: "Thrown", message: one(e), stack: "" };
  };

  const finish = async (promise, boxed) => {
    try {
      let v = await promise;
      if (boxed && v && typeof v === "object") v = v.value;
      v = await deep(v, 0);
      const none = v === undefined || v === null;
      return JSON.stringify({ ok: true, none, text: none ? "" : show(v) });
    } catch (e) {
      return JSON.stringify(explain(e));
    }
  };

  const args = Object.freeze(Object.assign({}, info.args || {}));
  Object.assign(g, { $, wisply, mcp, page, until, run, read, write, edit, glob, sleep, args, shell: info.shell, os: info.os, cwd: info.cwd });

  return {
    settle,
    finish,
    explain: (e) => JSON.stringify(explain(e)),
    lost: () =>
      calls
        .filter((c) => c.failed && !c.seen)
        .map((c) => c.failed)
        .join("\n"),
  };
})
