const helper = (a) => a * 3;
function lone(a, b) { return a - b; }
module.exports = { helper, minus: lone, plus: (a, b) => a + b, times(a, b) { return a * b; } };
exports.never = 1;
module.exports.late = function (a) { return a + 100; };
