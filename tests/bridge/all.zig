const std = @import("std");
// pub fn notMe(a: i64) i64 { return a; }

pub const Person = struct { name: []const u8, age: i64 };
var counter: i64 = 0;

pub fn add(a: i64, b: i64) i64 {
    return a + b;
}
pub fn half(x: f64) f64 {
    return x / 2;
}
pub fn greet(a: std.mem.Allocator, name: []const u8) ![]const u8 {
    const out = try a.alloc(u8, name.len + 8);
    @memcpy(out[0..7], "Hello, ");
    @memcpy(out[7 .. 7 + name.len], name);
    out[7 + name.len] = '!';
    return out;
}
pub fn total(numbers: []const f64) f64 {
    var sum: f64 = 0;
    for (numbers) |n| sum += n;
    return sum;
}
pub fn double_all(numbers: []i64) []i64 {
    for (numbers) |*n| n.* *= 2;
    return numbers;
}
pub fn describe(p: Person) i64 {
    return @as(i64, @intCast(p.name.len)) + p.age;
}
pub fn person(name: []const u8, age: i64) Person {
    return .{ .name = name, .age = age };
}
pub fn is_even(n: i32) bool {
    return @mod(n, 2) == 0;
}
pub fn nothing() void {}
pub fn count() i64 {
    counter += 1;
    return counter;
}
pub fn fail() !i64 {
    return error.TooSmall;
}
pub fn crash(n: i64) i64 {
    return @divExact(n, n - n);
}
pub fn find(list: []const i64, x: i64) ?usize {
    for (list, 0..) |y, i| if (y == x) return i;
    return null;
}
pub fn generic(comptime T: type, x: T) T {
    return x;
}
