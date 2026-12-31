// export function notMe(a) {}
/* export function norMe(a) {} */
const text = `export function inAText(x) { ${"}"} }`;
let counter = 0;
const pattern = /["'`{]/g;

export function add(a, b = 10) { return a + b; }
export const half = (x) => x / 2;
export function greet(name = "stranger") {
  return `Hello, ${name}!`;
}
export function total(numbers) { return numbers.reduce((a, b) => a + b, 0); }
export const double_all = numbers => numbers.map(n => 2 * n);
export function describe({ name, age }) { return `${name} is ${age}`; }
export function person(name, age) { return { name, age, tags: ["a", "b"] }; }
export const is_even = function (n) { return n % 2 === 0; };
export function nothing() {}
export function say(text) { console.log(text); }
export function count() { return ++counter; }
export function fail(text) {
  throw new TypeError(text);
}
export function crash() { process.kill(process.pid, "SIGABRT"); for (;;); }
export function echo(value) { return value; }
export function join(...parts) { return parts.join("-"); }
export async function later(x) {
  await new Promise(done => setTimeout(done, 5));
  return x + 1;
}
class Box { constructor(value) { this.value = value; } }
export function box(value) { return new Box(value); }
export function unbox(b) { return b.value; }
export function table() { return new Map([["a", 1], ["b", new Set([1, 2])]]); }
export function not_a_number() { return 0 / 0; }
export function big() { return 9007199254740993n; }
function hidden(a) { return pattern.test(a) ? text : ""; }
export { hidden as shown };
