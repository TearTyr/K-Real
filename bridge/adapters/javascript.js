// Answers what a Kravo program asks of a JavaScript or TypeScript file (see
// bridge/bridge.kv). Runs in node, bun and deno, from the command line.
(async () => {
  const fs = await import("node:fs");
  const nodePath = await import("node:path");
  const { pathToFileURL } = await import("node:url");
  const { createRequire } = await import("node:module");
  const held = new Map(); // objects that stay here, by number
  let start = null, file = null, broken = null;

  // What JSON does not know, as something it does.
  const plain = function (key, v) {
    if (typeof v === "string" || typeof v === "boolean" || v === null) {
      // a Date is already a text here; that is what it should be
      return v;
    }
    if (typeof v === "number") {
      if (!Number.isFinite(v)) throw new RangeError(`${v} cannot be sent to Kravo`);
      return v;
    }
    if (typeof v === "bigint") {
      if (v < -(2n ** 63n) || v >= 2n ** 63n) throw new RangeError(`${v} is too large for Kravo`);
      return Number.isSafeInteger(Number(v)) ? Number(v) : { __big__: String(v) };
    }
    if (v === undefined) return Array.isArray(this) ? null : undefined;
    if (Array.isArray(v)) return v;
    if (typeof v === "object") {
      if (v instanceof Map) {
        const out = {};
        for (const [k, x] of v) out[k] = x;
        return out;
      }
      if (v instanceof Set) return [...v];
      if (ArrayBuffer.isView(v)) return Array.from(v);
      if (v instanceof ArrayBuffer) return Array.from(new Uint8Array(v));
      const kind = Object.getPrototypeOf(v);
      if (kind === null || kind === Object.prototype || kind.constructor?.name === "Object") return v;
      if (typeof v.next === "function" && typeof v[Symbol.iterator] === "function") return [...v];
    }
    const number = held.size + 1;
    held.set(number, v);
    return { __held__: number, type: v.constructor?.name ?? typeof v };
  };

  const back = (key, v) => (v !== null && typeof v === "object" && "__held__" in v ? held.get(v.__held__) : v);

  // Whole numbers that JavaScript would round become BigInt.
  const exact = (line) =>
    JSON.parse(
      line.replace(/"(?:[^"\\]|\\.)*"|-?\d{16,}(?![\d.eE])/g, (t) =>
        t[0] === '"' || Number.isSafeInteger(Number(t)) ? t : `{"__int__":"${t}"}`),
      (key, v) => (v !== null && typeof v === "object" && "__int__" in v ? BigInt(v.__int__) : back(key, v)));

  const onDisk = () => {
    try { return fs.readFileSync(start.path, "utf8") === start.text; } catch { return false; }
  };

  const load = async () => {
    const { path, text, kind, names } = start;
    const typed = /\.[cm]?tsx?$/.test(path);
    const strip = async (code) => {
      if (!typed) return code;
      if (globalThis.Bun) return new Bun.Transpiler({ loader: path.endsWith("x") ? "tsx" : "ts" }).transformSync(code);
      const { stripTypeScriptTypes } = await import("node:module");
      return stripTypeScriptTypes(code);
    };
    if (kind === "module") {
      if (onDisk()) return await import(pathToFileURL(path).href);
      return await import("data:text/javascript," + encodeURIComponent((await strip(text)) + `\n//# sourceURL=${path}`));
    }
    const require = createRequire(path);
    const code = text.replace(/^#!.*/, "");
    if (kind === "common") {
      if (onDisk()) return require(path);
      const module = { exports: {} };
      const { compileFunction } = await import("node:vm");
      compileFunction(await strip(code), ["exports", "require", "module", "__filename", "__dirname"], { filename: path })
        .call(module.exports, module.exports, require, module, path, nodePath.dirname(path));
      return module.exports;
    }
    // A plain script: its functions are looked up by name after it ran.
    const { compileFunction } = await import("node:vm");
    return compileFunction(`${await strip(code)}\n;return {${names.join(", ")}}`, ["require", "__filename", "__dirname"], { filename: path })
      (require, path, nodePath.dirname(path));
  };

  const where = (e) => {
    const at = String(e?.stack ?? "").split("\n").find((l) => l.includes(start.path));
    const line = at?.slice(at.indexOf(start.path) + start.path.length).match(/^:(\d+)/);
    return line ? `${start.file}:${line[1]}` : start.file;
  };

  const answer = async (line) => {
    try {
      if (broken) throw broken;
      if (!file) {
        try { file = await load(); } catch (e) { broken = e; throw e; }
      }
      const [name, ...args] = /\d{16}/.test(line) ? exact(line)
        : line.includes('"__held__"') ? JSON.parse(line, back) : JSON.parse(line);
      let f = file[name] ?? file.default?.[name];
      if (name === "main" && f === undefined) f = typeof file === "function" ? file : file.default;
      if (typeof f !== "function") throw new TypeError(`there is no function '${name}'`);
      let value = f(...args);
      if (value && typeof value.then === "function") value = await value;
      if (value && typeof value === "object" && typeof value[Symbol.asyncIterator] === "function") {
        const all = [];
        for await (const x of value) all.push(x);
        value = all;
      }
      const text = JSON.stringify([value], plain);
      return text.includes('"__big__"') ? text.replace(/\{"__big__":"(-?\d+)"\}/g, "$1") : text;
    } catch (e) {
      const text = e instanceof Error ? `${e.name}: ${e.message}` : `thrown: ${String(e)}`;
      return JSON.stringify({ err: text, at: where(e) });
    }
  };

  const tell = (text) => {
    const bytes = Buffer.from(text + "\n");
    for (let at = 0; at < bytes.length;) {
      try { at += fs.writeSync(4, bytes, at); } catch (e) { if (e.code !== "EAGAIN") throw e; }
    }
  };

  // Lines of the questions, one after the other.
  let rest = [], work = Promise.resolve();
  const more = (bytes) => {
    let from = 0;
    for (let at = bytes.indexOf(10); at >= 0; at = bytes.indexOf(10, from)) {
      rest.push(bytes.subarray(from, at));
      const line = Buffer.concat(rest).toString("utf8");
      rest = [];
      from = at + 1;
      work = work.then(async () => {
        if (start === null) start = JSON.parse(line);
        else tell(await answer(line));
      });
    }
    if (from < bytes.length) rest.push(Buffer.from(bytes.subarray(from)));
  };
  if (globalThis.process?.versions?.node && !globalThis.Bun && !globalThis.Deno) {
    const { Socket } = await import("node:net");
    const from = new Socket({ fd: 3, readable: true, writable: false });
    from.on("data", more);
    from.on("end", () => work.then(() => process.exit(0)));
  } else {
    const from = globalThis.Bun ? Bun.file(3).stream() : (await Deno.open("/proc/self/fd/3")).readable;
    for await (const bytes of from) more(Buffer.from(bytes));
    await work;
    process.exit(0);
  }
})();
