// A script without exports: every function at its top can be used.
const path = require("path");
function base(name) { return path.basename(name); }
function twice(x) {
  function inside(y) { return y; }
  return inside(x) * 2;
}
