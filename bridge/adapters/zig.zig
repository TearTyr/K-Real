// The part of a worker for a Zig file that is the same for every file (see
// bridge/bridge.kv). The compiler puts the list of functions behind it (bridge/calls.kv).
const std = @import("std");
const user = @import("user");
const linux = std.os.linux;
const Allocator = std.mem.Allocator;

// What the functions of the file get when they ask for an allocator. Nothing is taken
// back from it: only the file knows what it still needs.
const lasting = std.heap.smp_allocator;

const Function = struct { name: []const u8, call: *const fn ([]const Value, *Writer) Failed!void };
const Failed = error{Failed};

const Value = union(enum) {
    none,
    bool: bool,
    int: i64,
    float: f64,
    text: []const u8,
    list: []const Value,
    map: []const Field,
    const Field = struct { key: []const u8, value: Value };

    fn kind(v: Value) []const u8 {
        return switch (v) {
            .none => "none",
            .bool => "a bool",
            .int => "an int",
            .float => "a float",
            .text => "a text",
            .list => "a list",
            .map => "a map",
        };
    }
    fn get(v: Value, key: []const u8) ?Value {
        if (v != .map) return null;
        for (v.map) |f| if (std.mem.eql(u8, f.key, key)) return f.value;
        return null;
    }
};

// --- memory for one call, and what went wrong ---

var room: []u8 = &.{};
var used: usize = 0;
var file: []const u8 = "";
var why_room: [600]u8 = undefined;
var why: []const u8 = "";

fn alloc(comptime T: type, n: usize) []T {
    const from = std.mem.alignForward(usize, used, @alignOf(T));
    used = from + n * @sizeOf(T);
    if (used > room.len) return lasting.alloc(T, n) catch fatal("not enough memory");
    const p: [*]T = @ptrCast(@alignCast(room.ptr + from));
    return p[0..n];
}

fn fail(comptime format: []const u8, args: anytype) Failed {
    why = std.fmt.bufPrint(&why_room, format, args) catch "something went wrong";
    return error.Failed;
}

fn wrong(name: []const u8, wanted: []const u8, v: Value) Failed {
    return fail("{s} must be {s}, not {s}", .{ name, wanted, v.kind() });
}

// --- reading JSON ---

const Reader = struct {
    text: []const u8,
    at: usize = 0,

    fn hex(r: *Reader) u21 {
        const u = std.fmt.parseInt(u16, r.text[r.at..][0..4], 16) catch 0xFFFD;
        r.at += 4;
        return u;
    }
    fn string(r: *Reader) []const u8 {
        r.at += 1;
        const from = r.at;
        while (r.text[r.at] != '"') r.at += if (r.text[r.at] == '\\') 2 else 1;
        const raw = r.text[from..r.at];
        r.at += 1;
        const after = r.at;
        defer r.at = after;
        const out = alloc(u8, raw.len);
        var n: usize = 0;
        r.at = from;
        while (r.at < from + raw.len) {
            var c = r.text[r.at];
            r.at += 1;
            if (c == '\\') {
                c = r.text[r.at];
                r.at += 1;
                if (c == 'u') {
                    var u = r.hex();
                    if (u >= 0xD800 and u < 0xDC00) {
                        r.at += 2;
                        u = 0x10000 + ((u - 0xD800) << 10) + (r.hex() - 0xDC00);
                    }
                    n += std.unicode.utf8Encode(u, out[n..]) catch 0;
                    continue;
                }
                c = switch (c) {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    'b' => 8,
                    'f' => 12,
                    else => c,
                };
            }
            out[n] = c;
            n += 1;
        }
        return out[0..n];
    }
    fn count(r: *Reader, stop: u8) usize {
        // the number of items, found by a look ahead
        var depth: usize = 0;
        var n: usize = 0;
        var i = r.at;
        if (r.text[i] == stop) return 0;
        while (true) : (i += 1) {
            switch (r.text[i]) {
                '"' => {
                    i += 1;
                    while (r.text[i] != '"') i += if (r.text[i] == '\\') 2 else 1;
                },
                '[', '{' => depth += 1,
                ']', '}' => {
                    if (depth == 0) return n + 1;
                    depth -= 1;
                },
                ',' => if (depth == 0) {
                    n += 1;
                },
                else => {},
            }
        }
    }
    fn read(r: *Reader) Value {
        switch (r.text[r.at]) {
            '"' => return .{ .text = r.string() },
            '[' => {
                r.at += 1;
                const out = alloc(Value, r.count(']'));
                for (out) |*x| {
                    x.* = r.read();
                    r.at += 1;
                }
                if (out.len == 0) r.at += 1;
                return .{ .list = out };
            },
            '{' => {
                r.at += 1;
                const out = alloc(Value.Field, r.count('}'));
                for (out) |*x| {
                    x.key = r.string();
                    r.at += 1;
                    x.value = r.read();
                    r.at += 1;
                }
                if (out.len == 0) r.at += 1;
                return .{ .map = out };
            },
            't' => {
                r.at += 4;
                return .{ .bool = true };
            },
            'f' => {
                r.at += 5;
                return .{ .bool = false };
            },
            'n' => {
                r.at += 4;
                return .none;
            },
            else => {
                const from = r.at;
                while (r.at < r.text.len and r.text[r.at] != ',' and r.text[r.at] != ']' and r.text[r.at] != '}') r.at += 1;
                const t = r.text[from..r.at];
                if (std.fmt.parseInt(i64, t, 10)) |i| return .{ .int = i } else |_| {}
                return .{ .float = std.fmt.parseFloat(f64, t) catch 0 };
            },
        }
    }
};

// --- types ---
//
// `@typeInfo` names the parts of a type differently from version to version of Zig, so
// it is asked for as little as can be.

fn fieldsOf(comptime T: type) []const [:0]const u8 {
    return std.meta.fieldNames(T);
}

fn defaultOf(comptime T: type, comptime i: usize) ?@FieldType(T, fieldsOf(T)[i]) {
    const s = @typeInfo(T).@"struct";
    if (@hasField(@TypeOf(s), "field_attrs")) return s.field_attrs[i].defaultValue(@FieldType(T, fieldsOf(T)[i]));
    return s.fields[i].defaultValue();
}

// --- from Kravo ---

fn typeName(comptime T: type) []const u8 {
    const whole = @typeName(T);
    const at = std.mem.lastIndexOfScalar(u8, whole, '.') orelse return whole;
    return whole[at + 1 ..];
}

fn take(comptime T: type, v: Value, name: []const u8) Failed!T {
    switch (@typeInfo(T)) {
        .bool => return if (v == .bool) v.bool else wrong(name, "a bool", v),
        .int => {
            const i: i64 = switch (v) {
                .int => |i| i,
                .float => |d| if (d == @trunc(d) and @abs(d) < 9e18) @intFromFloat(d) else return wrong(name, "an int", v),
                else => return wrong(name, "an int", v),
            };
            return std.math.cast(T, i) orelse fail("{s} is {d}, which does not fit into {s}", .{ name, i, @typeName(T) });
        },
        .float => return switch (v) {
            .float => |d| @floatCast(d),
            .int => |i| @floatFromInt(i),
            else => wrong(name, "a number", v),
        },
        .optional => |o| return if (v == .none) null else try take(o.child, v, name),
        .@"enum" => {
            if (v != .text) return wrong(name, "a text", v);
            return std.meta.stringToEnum(T, v.text) orelse fail("{s} cannot be '{s}'", .{ name, v.text });
        },
        .array => |a| {
            if (v != .list) return wrong(name, "a list", v);
            if (v.list.len != a.len) return fail("{s} must have {d} items, not {d}", .{ name, a.len, v.list.len });
            var out: T = undefined;
            for (&out, v.list) |*to, x| to.* = try take(a.child, x, name);
            return out;
        },
        .@"struct" => {
            if (v != .map) return wrong(name, "a map", v);
            var out: T = undefined;
            inline for (comptime fieldsOf(T), 0..) |f, i| {
                if (v.get(f)) |x| {
                    @field(out, f) = try take(@FieldType(T, f), x, f);
                } else if (comptime defaultOf(T, i)) |d| {
                    @field(out, f) = d;
                } else return fail("{s} has no '{s}'", .{ name, f });
            }
            return out;
        },
        .pointer => |p| {
            if (p.size == .slice) {
                if (p.child == u8 and v == .text) {
                    const out = alloc(u8, v.text.len + 1);
                    @memcpy(out[0..v.text.len], v.text);
                    out[v.text.len] = 0;
                    return if (p.sentinel() != null) out[0..v.text.len :0] else out[0..v.text.len];
                }
                if (v != .list) return wrong(name, if (p.child == u8) "a text" else "a list", v);
                const out = alloc(p.child, v.list.len);
                for (out, v.list) |*to, x| to.* = try take(p.child, x, name);
                return if (p.sentinel() != null) fail("{s} is a list with an end mark, which Kravo has nothing for", .{name}) else out;
            }
            // something this file gave before
            const number = v.get("__held__") orelse return wrong(name, "something this file gave before", v);
            const kind = v.get("type").?.text;
            if (!std.mem.eql(u8, kind, typeName(p.child))) return fail("{s} must be a {s}, not a {s}", .{ name, typeName(p.child), kind });
            return @ptrFromInt(@as(usize, @intCast(number.int)));
        },
        else => return fail("{s} is a {s}, which Kravo has nothing for", .{ name, @typeName(T) }),
    }
}

// --- to Kravo ---

const Writer = struct {
    out: []u8 = &.{},
    n: usize = 0,

    fn put(w: *Writer, t: []const u8) void {
        if (w.n + t.len > w.out.len) {
            const more = lasting.alloc(u8, 2 * (w.n + t.len) + 4096) catch fatal("not enough memory");
            @memcpy(more[0..w.n], w.out[0..w.n]);
            lasting.free(w.out);
            w.out = more;
        }
        @memcpy(w.out[w.n..][0..t.len], t);
        w.n += t.len;
    }
    fn print(w: *Writer, comptime format: []const u8, args: anytype) void {
        var part: [400]u8 = undefined;
        w.put(std.fmt.bufPrint(&part, format, args) catch "null");
    }
    fn quote(w: *Writer, t: []const u8) void {
        w.put("\"");
        for (t) |c| {
            if (c == '"' or c == '\\') w.put(&.{ '\\', c }) else if (c < 32) w.print("\\u{x:0>4}", .{c}) else w.put(&.{c});
        }
        w.put("\"");
    }
    fn send(w: *Writer) void {
        var at: usize = 0;
        while (at < w.n) {
            const r = linux.write(4, w.out.ptr + at, w.n - at);
            if (linux.errno(r) == .INTR) continue;
            if (linux.errno(r) != .SUCCESS) linux.exit(1);
            at += r;
        }
        w.n = 0;
    }
};

fn give(w: *Writer, x: anytype) Failed!void {
    const T = @TypeOf(x);
    switch (@typeInfo(T)) {
        .void, .null => w.put("null"),
        .bool => w.put(if (x) "true" else "false"),
        .int, .comptime_int => {
            if (x > std.math.maxInt(i64) or x < std.math.minInt(i64)) return fail("{d} is too large for Kravo", .{x});
            w.print("{d}", .{x});
        },
        .float, .comptime_float => {
            const d: f64 = @floatCast(x);
            if (!std.math.isFinite(d)) return fail("{d} cannot be sent to Kravo", .{d});
            const from = w.n;
            w.print("{d}", .{d});
            if (std.mem.indexOfScalar(u8, w.out[from..w.n], '.') == null) w.put(".0");
        },
        .optional => if (x) |y| try give(w, y) else w.put("null"),
        .@"enum" => w.quote(@tagName(x)),
        .@"struct" => |s| {
            if (s.is_tuple) return list(w, x);
            w.put("{");
            inline for (comptime fieldsOf(T), 0..) |f, i| {
                if (i > 0) w.put(",");
                w.quote(f);
                w.put(":");
                try give(w, @field(x, f));
            }
            w.put("}");
        },
        .array => |a| if (a.child == u8) w.quote(&x) else try list(w, x),
        .pointer => |p| {
            if (p.size == .slice) {
                if (p.child == u8 and std.unicode.utf8ValidateSlice(x)) return w.quote(x);
                w.put("[");
                for (x, 0..) |y, i| {
                    if (i > 0) w.put(",");
                    try give(w, y);
                }
                w.put("]");
            } else if (@typeInfo(p.child) == .array) {
                try give(w, x.*);
            } else {
                // it stays here; Kravo gets its address
                w.print("{{\"__held__\":{d},\"type\":\"{s}\"}}", .{ @intFromPtr(x), typeName(p.child) });
            }
        },
        else => return fail("it gives back a {s}, which Kravo has nothing for", .{@typeName(T)}),
    }
}

fn list(w: *Writer, x: anytype) Failed!void {
    w.put("[");
    inline for (0..x.len) |i| {
        if (i > 0) w.put(",");
        try give(w, x[i]);
    }
    w.put("]");
}

// --- the worker ---

fn one(comptime f: anytype, comptime name: []const u8) *const fn ([]const Value, *Writer) Failed!void {
    return struct {
        fn call(args: []const Value, w: *Writer) Failed!void {
            const Args = std.meta.ArgsTuple(@TypeOf(f));
            var given: Args = undefined;
            comptime var n = 0;
            inline for (comptime fieldsOf(Args)) |p| {
                if (@FieldType(Args, p) != Allocator) n += 1;
            }
            if (args.len != n) return fail(name ++ " needs {d} arguments, not {d}", .{ n, args.len });
            comptime var at = 0;
            inline for (comptime fieldsOf(Args)) |p| {
                if (@FieldType(Args, p) == Allocator) {
                    @field(given, p) = lasting;
                } else {
                    @field(given, p) = try take(@FieldType(Args, p), args[at], std.fmt.comptimePrint("argument {d}", .{at + 1}));
                    at += 1;
                }
            }
            const r = @call(.auto, f, given);
            if (@typeInfo(@TypeOf(r)) == .error_union) {
                try give(w, r catch |e| return fail("{s}", .{@errorName(e)}));
            } else try give(w, r);
        }
    }.call;
}

var answer: Writer = .{};

// A program that cannot go on says why before it ends.
fn fatal(message: []const u8) noreturn {
    answer.n = 0;
    answer.put("{\"err\":");
    answer.quote(message);
    answer.put(",\"at\":");
    answer.quote(file);
    answer.put(",\"end\":true}\n");
    answer.send();
    linux.exit_group(134);
}

fn stopped(message: []const u8, _: ?usize) noreturn {
    fatal(message);
}
pub const panic = std.debug.FullPanic(stopped);

pub fn main() void {
    room = lasting.alloc(u8, 1 << 20) catch return;
    var line: []u8 = lasting.alloc(u8, 1 << 16) catch return;
    var filled: usize = 0;
    var done: usize = 0;
    var first = true;
    while (true) {
        var end = std.mem.indexOfScalar(u8, line[done..filled], '\n');
        if (end == null) {
            std.mem.copyForwards(u8, line, line[done..filled]);
            filled -= done;
            done = 0;
        }
        while (end == null) {
            if (filled == line.len) line = lasting.realloc(line, 2 * line.len) catch return;
            const r = linux.read(3, line.ptr + filled, line.len - filled);
            if (linux.errno(r) == .INTR) continue;
            if (linux.errno(r) != .SUCCESS or r == 0) return;
            if (std.mem.indexOfScalar(u8, line[filled..][0..r], '\n')) |i| end = filled + i;
            filled += r;
        }
        const text = line[done..][0..end.?];
        done += end.? + 1;
        if (first) {
            first = false;
            file = lasting.dupe(u8, text) catch return;
            continue;
        }
        used = 0;
        var r: Reader = .{ .text = text };
        const question = r.read().list;
        answer.n = 0;
        answer.put("[");
        const f = for (functions) |f| {
            if (std.mem.eql(u8, f.name, question[0].text)) break f;
        } else null;
        const went = if (f) |g| g.call(question[1..], &answer) else fail("there is no function '{s}'", .{question[0].text});
        if (went) |_| answer.put("]\n") else |_| {
            answer.n = 0;
            answer.put("{\"err\":");
            answer.quote(why);
            answer.put(",\"at\":");
            answer.quote(file);
            answer.put("}\n");
        }
        answer.send();
    }
}
