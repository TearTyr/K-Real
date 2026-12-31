<?php
// function not_me($a) {}
/* function nor_me($a) {} */
$counter = 0;

function add(int $a, int $b = 10): int { return $a + $b; }
function half(float $x): float { return $x / 2; }
function greet(string $name = "stranger"): string { return "Hello, $name!"; }
function total(array $numbers) { return array_sum($numbers); }
function double_all(array $numbers): array { return array_map(fn($n) => 2 * $n, $numbers); }
function describe(array $person): string { return "{$person['name']} is {$person['age']}"; }
function person(string $name, int $age): array {
    return ["name" => $name, "age" => $age, "tags" => ["a", "b"]];
}
function is_even(int $n): bool { return $n % 2 === 0; }
function nothing(): void {}
function say(string $text): void { echo $text, "\n"; }
function count_(): int { global $counter; return ++$counter; }
function fail(string $text) {
    throw new InvalidArgumentException($text);
}
function crash(): void { exit(9); }
function echo_($value) { return $value; }
function join_all(...$parts): string { return implode("-", $parts); }
class Box { function __construct(public $value) {} }
function box($value) { return new Box($value); }
function unbox(Box $b) { return $b->value; }
