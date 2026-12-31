interface Person { name: string; age: number }
type Op = (a: number, b: number) => number;
export function describe(p: Person): string { return `${p.name} is ${p.age}`; }
export const add: Op = (a: number, b: number): number => a + b;
export function pick<T>(list: T[], at?: number): T { return list[at ?? 0]; }
