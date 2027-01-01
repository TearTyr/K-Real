// Tests of the playground without a browser. It gets a page that knows only what web/playground.kv
// needs, and the texts of the elements are compared.
//
//   ./kravo translate web/playground.kv --to js -o web/playground.js
//   node tests/playground.js
"use strict";
const fs = require("fs");
const path = require("path");
const top = path.join(__dirname, "..");

const all = new Map();
class Element {
  constructor(tag) {
    this.tagName = tag.toUpperCase();
    this.parts = [];
    this.words = "";
    this.value = "";
    this.colors = {};
    this.style = { setProperty: (name, value) => { this.colors[name] = value; } };
    this.clicks = [];
  }
  set id(name) { this.name = name; if (name) all.set(name, this); }
  get id() { return this.name; }
  set textContent(t) { this.replaceChildren(); this.words = t; }
  get textContent() { return this.words + this.parts.map((p) => p.textContent).join(""); }
  append(e) { this.parts.push(e); }
  replaceChildren() {
    for (const p of this.parts) { p.replaceChildren(); all.delete(p.id); }
    this.parts = [];
    this.words = "";
  }
  addEventListener(_, f) { this.clicks.push(f); }
  click() { for (const f of this.clicks) f(); }
}
globalThis.document = {
  getElementById: (id) => all.get(id) || null,
  createElement: (tag) => new Element(tag),
};

// The elements with names that stand in the page itself.
const html = fs.readFileSync(path.join(top, "web", "index.html"), "utf8");
for (const m of html.matchAll(/<(\w+)[^>]*\bid="([^"]+)"/g)) new Element(m[1]).id = m[2];
const at = (id) => all.get(id);
let failed = 0;
let errors = "";
globalThis.kravo_output = (t) => { at("output").words += t; };
globalThis.kravo_error = (t) => { errors += t; };

function equal(name, got, want) {
  if (JSON.stringify(got) === JSON.stringify(want)) return;
  failed++;
  console.log("FAIL " + name + "\n  got  " + JSON.stringify(got) + "\n  want " + JSON.stringify(want));
}

function run(source) {
  errors = "";
  at("code").value = source;
  at("run").click();
  return [at("output").textContent, errors, at("status").textContent];
}

// Without `process` it takes this for a browser.
new Function("process", "require", "module", fs.readFileSync(path.join(top, "web", "playground.js"), "utf8"))();

equal("it starts with a program", at("output").textContent.split("\n").slice(0, 2), ["Hello, Kravo!", "72: good"]);
const examples = at("examples").parts.map((e) => e.id);
equal("there are examples", examples.length >= 6, true);
for (const id of examples) {
  errors = "";
  at(id).click();
  equal(id, [at("status").textContent, errors === ""], id === "example-errors" ? ["error", false] : ["ok", true]);
}

equal("a program", run("for each i from 1 to 3: print i * i end\n"), ["1\n4\n9\n", "", "ok"]);
equal("whole numbers do not wrap", run("print 9223372036854775807 + 1\n")[1].split("\n")[0], "RuntimeError at line 1:1 — Integer overflow in addition");
equal("a mistake in the text", run("print (\n"), ["", "ParseError at line 2:1 — Expected expression, found Eof\n", "error"]);
equal("an error", run("to f(n): return 1 / n end\nprint 1\nf(0)\n"), ["1\n", "RuntimeError at line 1:1 — Division by zero\n     1 | to f(n): return 1 / n end\n       | ^\n  in f (line 1)\n  in <script> (line 3)\n", "error"]);
equal("a loop without an end", run("while true: 1 end\n")[2], "stopped after 5000000 steps");
equal("no files", run("use sys.fs\nfs.read(\"x\")\n")[1].split("\n")[0], "RuntimeError at line 2:1 — File access disabled — pass --allow-fs to enable sys.fs");
equal("its own exit", run("use sys\nprint 1\nsys.exit(3)\n"), ["1\n", "", "ended with code 3"]);
equal("no other files", run("use \"./x.kv\"\n")[2], "error");

const button = "use web.dom\ncount = 0\ndom.create(\"dom-stage\", \"button\", \"b\", \"x\")\n";
equal("a button", run(button + "dom.on_click(\"b\", when():\n    count += 1\n    dom.set_text(\"b\", \"now {count}\")\n    print 6 / (3 - count)\nend)\n"), ["", "", "ok"]);
at("its-b").click();
at("its-b").click();
equal("can be clicked", [at("its-b").textContent, at("output").textContent], ["now 2", "3\n6\n"]);
at("its-b").click();
equal("and its errors are told", errors.split("\n")[0], "RuntimeError at line 7:1 — Division by zero");
errors = "";
at("its-b").click();
equal("after which it goes on", [errors, at("its-b").textContent], ["", "now 4"]);

equal("only its own part of the page", run("use web.dom\ndom.set_text(\"run\", \"x\")\n")[1].split("\n")[0], "RuntimeError at line 2:1 — No element with id 'run'");
equal("no scripts", run("use web.dom\ndom.create(\"dom-stage\", \"script\", \"a\", \"x\")\n")[1].split("\n")[0], "RuntimeError at line 2:1 — dom.create makes only div, p, span, h1, h2, h3, ul, li, strong, em, code, button here");
equal("no name twice", run(button + "dom.create(\"dom-stage\", \"p\", \"b\", \"x\")\n")[1].split("\n")[0], "RuntimeError at line 4:1 — There is an element with id 'b' already");

console.log(failed ? failed + " failed" : "the playground works");
process.exitCode = failed ? 1 : 0;
