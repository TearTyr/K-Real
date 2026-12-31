// The part of a worker for a C# file that is the same for every file (see
// bridge/bridge.kv). It finds the public static functions of the classes beside it.
global using System;
global using System.Collections.Generic;
global using System.IO;
global using System.Linq;
global using System.Net.Http;
global using System.Threading;
global using System.Threading.Tasks;
using System.Collections;
using System.Diagnostics;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;

public static class KravoWorker
{
    sealed class Wrong : Exception { public Wrong(string why) : base(why) { } }

    // Things that stay here; Kravo has only their number.
    static readonly List<object> Held = new();

    static object? HeldOf(JsonElement v)
    {
        if (v.ValueKind == JsonValueKind.Object && v.TryGetProperty("__held__", out var n) && n.TryGetInt32(out var i) && i >= 1 && i <= Held.Count) return Held[i - 1];
        return null;
    }

    // --- from Kravo ---

    static bool Whole(JsonElement v) => v.GetRawText().IndexOfAny(new[] { '.', 'e', 'E' }) < 0;

    static string Kind(JsonElement v) => v.ValueKind switch
    {
        JsonValueKind.True or JsonValueKind.False => "a bool",
        JsonValueKind.Number => Whole(v) ? "an int" : "a float",
        JsonValueKind.String => "a text",
        JsonValueKind.Array => "a list",
        JsonValueKind.Object => "a map",
        _ => "none",
    };

    static Wrong Not(string name, string wanted, JsonElement v) => new($"{name} must be {wanted}, not {Kind(v)}");

    static object Int(JsonElement v, Type t, string name)
    {
        long i;
        if (v.ValueKind == JsonValueKind.Number && v.TryGetInt64(out var n)) i = n;
        else if (v.ValueKind == JsonValueKind.Number && v.GetDouble() is var d && d == Math.Truncate(d) && Math.Abs(d) < 9e18) i = (long)d;
        else throw Not(name, "an int", v);
        try { return Convert.ChangeType(i, t, CultureInfo.InvariantCulture); }
        catch (OverflowException) { throw new Wrong($"{name} is {i}, which does not fit into {t.Name}"); }
    }

    // The value as C# has it when the function does not say a type.
    static object? Free(JsonElement v) => v.ValueKind switch
    {
        JsonValueKind.True => true,
        JsonValueKind.False => false,
        JsonValueKind.Number => v.TryGetInt64(out var i) ? (object)i : v.GetDouble(),
        JsonValueKind.String => v.GetString(),
        JsonValueKind.Array => v.EnumerateArray().Select(Free).ToList(),
        JsonValueKind.Object => HeldOf(v) ?? v.EnumerateObject().ToDictionary(p => p.Name, p => Free(p.Value)),
        _ => null,
    };

    static bool Find(JsonElement v, string key, out JsonElement x)
    {
        if (v.TryGetProperty(key, out x)) return true;
        foreach (var p in v.EnumerateObject())
            if (string.Equals(p.Name, key, StringComparison.OrdinalIgnoreCase)) { x = p.Value; return true; }
        return false;
    }

    static object? Take(JsonElement v, Type t, string name)
    {
        var kept = HeldOf(v);
        if (kept != null)
        {
            if (t.IsInstanceOfType(kept)) return kept;
            throw new Wrong($"{name} must be a {t.Name}, not a {kept.GetType().Name}");
        }
        if (t == typeof(object)) return Free(v);
        if (t == typeof(JsonElement)) return v.Clone();
        var maybe = Nullable.GetUnderlyingType(t);
        if (v.ValueKind == JsonValueKind.Null)
        {
            if (maybe != null || !t.IsValueType) return null;
            throw Not(name, t == typeof(bool) ? "a bool" : "a value", v);
        }
        if (maybe != null) return Take(v, maybe, name);
        if (t == typeof(string)) return v.ValueKind == JsonValueKind.String ? v.GetString() : throw Not(name, "a text", v);
        if (t == typeof(bool)) return v.ValueKind is JsonValueKind.True or JsonValueKind.False ? v.GetBoolean() : throw Not(name, "a bool", v);
        if (t.IsEnum)
        {
            if (v.ValueKind == JsonValueKind.String && Enum.TryParse(t, v.GetString(), out var word)) return word;
            throw new Wrong($"{name} must be one of {string.Join(", ", Enum.GetNames(t))}");
        }
        if (t == typeof(char)) return v.ValueKind == JsonValueKind.String && v.GetString()!.Length == 1 ? v.GetString()![0] : throw Not(name, "one letter", v);
        if (t == typeof(double) || t == typeof(float) || t == typeof(decimal))
        {
            if (v.ValueKind != JsonValueKind.Number) throw Not(name, "a number", v);
            return t == typeof(double) ? v.GetDouble() : t == typeof(float) ? (float)v.GetDouble() : v.GetDecimal();
        }
        if (t.IsPrimitive) return Int(v, t, name);
        if (t == typeof(byte[]) && v.ValueKind == JsonValueKind.String) return Encoding.UTF8.GetBytes(v.GetString()!);
        if (t.IsArray)
        {
            if (v.ValueKind != JsonValueKind.Array) throw Not(name, "a list", v);
            var item = t.GetElementType()!;
            var array = Array.CreateInstance(item, v.GetArrayLength());
            int i = 0;
            foreach (var x in v.EnumerateArray()) { array.SetValue(Take(x, item, $"{name}[{i}]"), i); i++; }
            return array;
        }
        if (typeof(ITuple).IsAssignableFrom(t))
        {
            var types = t.GetGenericArguments();
            if (v.ValueKind != JsonValueKind.Array || v.GetArrayLength() != types.Length) throw Not(name, $"a list of {types.Length}", v);
            return Activator.CreateInstance(t, v.EnumerateArray().Select((x, i) => Take(x, types[i], $"{name}[{i}]")).ToArray());
        }
        if (typeof(IDictionary).IsAssignableFrom(t) || Generic(t, typeof(IDictionary<,>)) || Generic(t, typeof(IReadOnlyDictionary<,>)))
        {
            if (v.ValueKind != JsonValueKind.Object) throw Not(name, "a map", v);
            var types = t.IsGenericType ? t.GetGenericArguments() : new[] { typeof(string), typeof(object) };
            var real = t.IsInterface || t.IsAbstract ? typeof(Dictionary<,>).MakeGenericType(types) : t;
            var map = (IDictionary)Activator.CreateInstance(real)!;
            foreach (var p in v.EnumerateObject())
                map.Add(types[0] == typeof(string) ? p.Name : Convert.ChangeType(p.Name, types[0], CultureInfo.InvariantCulture), Take(p.Value, types[1], $"{name}.{p.Name}"));
            return map;
        }
        if (typeof(IEnumerable).IsAssignableFrom(t))
        {
            if (v.ValueKind != JsonValueKind.Array) throw Not(name, "a list", v);
            var item = t.IsGenericType ? t.GetGenericArguments()[0] : typeof(object);
            var list = (IList)Activator.CreateInstance(typeof(List<>).MakeGenericType(item))!;
            int i = 0;
            foreach (var x in v.EnumerateArray()) { list.Add(Take(x, item, $"{name}[{i}]")); i++; }
            return t.IsInstanceOfType(list) ? list : Activator.CreateInstance(t.IsInterface ? typeof(HashSet<>).MakeGenericType(item) : t, list);
        }
        if (v.ValueKind != JsonValueKind.Object) throw Not(name, Open(t) ? "a map" : $"a {t.Name} that this file gave before", v);
        // a record or class: through its longest constructor, then what can be set
        var make = t.GetConstructors().Where(c => c.GetParameters() is var p && !(p.Length == 1 && p[0].ParameterType == t)).OrderByDescending(c => c.GetParameters().Length).FirstOrDefault();
        if (make == null && !t.IsValueType) throw new Wrong($"{name} must be a {t.Name} that this file gave before");
        var used = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        object? out_;
        if (make == null) out_ = Activator.CreateInstance(t);
        else out_ = make.Invoke(make.GetParameters().Select(p =>
        {
            used.Add(p.Name!);
            if (Find(v, p.Name!, out var x)) return Take(x, p.ParameterType, $"{name}.{p.Name}");
            return p.HasDefaultValue ? p.DefaultValue : throw new Wrong($"{name} has no '{p.Name}'");
        }).ToArray());
        foreach (var p in t.GetProperties(BindingFlags.Instance | BindingFlags.Public))
            if (p.CanWrite && !used.Contains(p.Name) && p.GetIndexParameters().Length == 0 && Find(v, p.Name, out var x)) p.SetValue(out_, Take(x, p.PropertyType, $"{name}.{p.Name}"));
        foreach (var f in t.GetFields(BindingFlags.Instance | BindingFlags.Public))
            if (!f.IsInitOnly && !used.Contains(f.Name) && Find(v, f.Name, out var x)) f.SetValue(out_, Take(x, f.FieldType, $"{name}.{f.Name}"));
        return out_;
    }

    static bool Generic(Type t, Type what) => t.IsGenericType && t.GetGenericTypeDefinition() == what;

    // --- to Kravo ---

    static void Quote(StringBuilder o, string t)
    {
        o.Append('"');
        foreach (char c in t)
        {
            if (c == '"' || c == '\\') o.Append('\\').Append(c);
            else if (c < 32) o.Append($"\\u{(int)c:x4}");
            else o.Append(c);
        }
        o.Append('"');
    }

    // Whether everything in an object can be seen from outside, so that a map can stand for it.
    static bool Open(Type t)
    {
        if (t.Namespace != null && t.Namespace.StartsWith("System") || t.BaseType != typeof(object) && t.BaseType != typeof(ValueType)) return false;
        var fields = t.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
        foreach (var f in fields)
        {
            if (f.IsPublic) continue;
            // the hidden field behind a property that can be read
            var of = f.Name.StartsWith('<') ? t.GetProperty(f.Name[1..f.Name.IndexOf('>')]) : null;
            if (of?.GetMethod == null || !of.GetMethod.IsPublic) return false;
        }
        return fields.Length > 0;
    }

    static void Give(StringBuilder o, object? v)
    {
        switch (v)
        {
            case null: o.Append("null"); return;
            case bool b: o.Append(b ? "true" : "false"); return;
            case string s: Quote(o, s); return;
            case char c: Quote(o, c.ToString()); return;
            case Enum e: Quote(o, e.ToString()); return;
            case ulong u when u > long.MaxValue: throw new Wrong($"{u} is too large for Kravo");
            case float or double or decimal:
                double d = v is float f ? f : Convert.ToDouble(v, CultureInfo.InvariantCulture);
                if (!double.IsFinite(d)) throw new Wrong($"{(double.IsNaN(d) ? "nan" : "infinity")} cannot be sent to Kravo");
                string t = d.ToString("R", CultureInfo.InvariantCulture);
                o.Append(t);
                if (t.IndexOfAny(new[] { '.', 'E' }) < 0) o.Append(".0");
                return;
            case sbyte or byte or short or ushort or int or uint or long or ulong: o.Append(Convert.ToString(v, CultureInfo.InvariantCulture)); return;
            case System.Numerics.BigInteger big:
                if (big > long.MaxValue || big < long.MinValue) throw new Wrong($"{big} is too large for Kravo");
                o.Append(big.ToString());
                return;
            case JsonElement j: o.Append(j.GetRawText()); return;
            case IDictionary map:
            {
                char mark = '{';
                foreach (DictionaryEntry e in map)
                {
                    o.Append(mark);
                    mark = ',';
                    Quote(o, Convert.ToString(e.Key, CultureInfo.InvariantCulture)!);
                    o.Append(':');
                    Give(o, e.Value);
                }
                if (mark == '{') o.Append('{');
                o.Append('}');
                return;
            }
            case ITuple tuple:
                o.Append('[');
                for (int i = 0; i < tuple.Length; i++) { if (i > 0) o.Append(','); Give(o, tuple[i]); }
                o.Append(']');
                return;
            case IEnumerable all:
            {
                char mark = '[';
                foreach (var x in all) { o.Append(mark); mark = ','; Give(o, x); }
                if (mark == '[') o.Append('[');
                o.Append(']');
                return;
            }
        }
        var type = v.GetType();
        if (!Open(type))
        {
            Held.Add(v);
            o.Append($"{{\"__held__\":{Held.Count},\"type\":");
            Quote(o, type.Name);
            o.Append('}');
            return;
        }
        char first = '{';
        foreach (var f in type.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic))
        {
            o.Append(first);
            first = ',';
            Quote(o, f.Name.StartsWith('<') ? f.Name[1..f.Name.IndexOf('>')] : f.Name);
            o.Append(':');
            Give(o, f.GetValue(v));
        }
        o.Append('}');
    }

    // --- the worker ---

    static readonly Dictionary<string, List<MethodInfo>> Functions = new();
    static string file = "";

    static void FindFunctions()
    {
        foreach (var t in Assembly.GetExecutingAssembly().GetTypes())
        {
            if (t == typeof(KravoWorker) || t.DeclaringType == typeof(KravoWorker)) continue;
            foreach (var m in t.GetMethods(BindingFlags.Static | BindingFlags.Public | BindingFlags.DeclaredOnly))
            {
                if (m.IsSpecialName || m.IsGenericMethod) continue;
                foreach (var name in new[] { m.Name, $"{t.Name}.{m.Name}" })
                {
                    if (!Functions.TryGetValue(name, out var list)) Functions[name] = list = new();
                    list.Add(m);
                }
            }
        }
    }

    static object? Call(MethodInfo m, List<JsonElement> given)
    {
        var ps = m.GetParameters();
        var args = new object?[ps.Length];
        for (int i = 0; i < ps.Length; i++)
        {
            string name = ps[i].Name ?? $"argument {i + 1}";
            if (ps[i].IsDefined(typeof(ParamArrayAttribute)))
            {
                var item = ps[i].ParameterType.GetElementType()!;
                var rest = given.Skip(i).ToList();
                if (rest.Count == 1 && rest[0].ValueKind == JsonValueKind.Array && item != typeof(object)) rest = rest[0].EnumerateArray().ToList();
                var array = Array.CreateInstance(item, rest.Count);
                for (int k = 0; k < rest.Count; k++) array.SetValue(Take(rest[k], item, $"{name}[{k}]"), k);
                args[i] = array;
            }
            else args[i] = i < given.Count ? Take(given[i], ps[i].ParameterType, name) : ps[i].DefaultValue;
        }
        var r = m.Invoke(null, args);
        // what comes later is waited for
        if (r is ValueTask plain) r = plain.AsTask();
        else if (r != null && Generic(r.GetType(), typeof(ValueTask<>))) r = r.GetType().GetMethod("AsTask")!.Invoke(r, null);
        if (r is Task task)
        {
            task.GetAwaiter().GetResult();
            var result = m.ReturnType.IsGenericType ? task.GetType().GetProperty("Result") : null;
            r = result?.GetValue(task);
        }
        return r;
    }

    static bool Fits(MethodInfo m, int n)
    {
        var ps = m.GetParameters();
        bool rest = ps.Length > 0 && ps[^1].IsDefined(typeof(ParamArrayAttribute));
        return n >= ps.Count(p => !p.HasDefaultValue && !p.IsDefined(typeof(ParamArrayAttribute))) && (rest || n <= ps.Length);
    }

    static string Answer(string line)
    {
        var o = new StringBuilder("[");
        string why, at = file;
        try
        {
            using var read = JsonDocument.Parse(line);
            var question = read.RootElement.EnumerateArray().ToList();
            string name = question[0].GetString()!;
            var given = question.Skip(1).ToList();
            if (!Functions.TryGetValue(name, out var all)) throw new Wrong($"there is no function '{name}'");
            Wrong? last = null;
            foreach (var m in all)
            {
                if (!Fits(m, given.Count)) { last ??= new($"{name} needs {m.GetParameters().Length} arguments, not {given.Count}"); continue; }
                try
                {
                    Give(o, Call(m, given));
                    return o.Append("]\n").ToString();
                }
                // perhaps another version of the function takes these
                catch (Wrong e) { last = e; o.Length = 1; }
            }
            throw last!;
        }
        catch (Wrong e) { why = e.Message; }
        catch (Exception e)
        {
            var t = e is TargetInvocationException && e.InnerException != null ? e.InnerException : e;
            why = $"{t.GetType().Name}: {t.Message}";
            foreach (var f in new StackTrace(t, true).GetFrames())
                if (Path.GetFileName(f.GetFileName() ?? "") == file) { at = $"{file}:{f.GetFileLineNumber()}"; break; }
        }
        o.Clear().Append("{\"err\":");
        Quote(o, why);
        o.Append(",\"at\":");
        Quote(o, at);
        return o.Append("}\n").ToString();
    }

    public static void Main()
    {
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        using var asked = new StreamReader(new FileStream(new Microsoft.Win32.SafeHandles.SafeFileHandle(3, false), FileAccess.Read, 1), new UTF8Encoding(false), false, 1 << 16);
        using var answers = new FileStream(new Microsoft.Win32.SafeHandles.SafeFileHandle(4, false), FileAccess.Write, 1);
        var line = asked.ReadLine();
        if (line == null) return;
        file = line;
        while ((line = asked.ReadLine()) != null)
        {
            if (Functions.Count == 0) FindFunctions();
            var o = Answer(line);
            Console.Out.Flush();
            answers.Write(Encoding.UTF8.GetBytes(o));
            answers.Flush();
        }
        Environment.Exit(0);
    }
}
