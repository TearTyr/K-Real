// The part of a worker for a C++ file that is the same for every file (see
// bridge/bridge.kv). The compiler puts the file itself in front and the calls behind
// (bridge/calls.kv).
#include <array>
#include <cerrno>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cxxabi.h>
#include <functional>
#include <iostream>
#include <list>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <string_view>
#include <tuple>
#include <type_traits>
#include <typeinfo>
#include <unistd.h>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

namespace kravo {

struct Error : std::runtime_error { using std::runtime_error::runtime_error; };

struct Value {
    enum Kind { None, Bool, Int, Float, Text, List, Map } kind = None;
    long long i = 0;
    double d = 0;
    std::string s;
    std::vector<Value> items;                          // of a list
    std::vector<std::pair<std::string, Value>> fields;  // of a map
    const char *name() const {
        static const char *const names[] = {"none", "a bool", "an int", "a float", "a text", "a list", "a map"};
        return names[kind];
    }
    const Value *find(std::string_view key) const {
        for (auto &f : fields) if (f.first == key) return &f.second;
        return nullptr;
    }
};

struct Reader {
    const char *at;
    unsigned hex() {
        unsigned code = 0;
        for (int i = 0; i < 4; i++) { char c = *at++; code = code * 16 + (c <= '9' ? c - '0' : (c | 32) - 'a' + 10); }
        return code;
    }
    std::string text() {
        std::string out;
        for (at++; *at != '"';) {
            const char *from = at;
            while (*at != '"' && *at != '\\') at++;
            out.append(from, at);
            if (*at == '"') break;
            char c = at[1];
            at += 2;
            if (c != 'u') { out += c == 'n' ? '\n' : c == 't' ? '\t' : c == 'r' ? '\r' : c == 'b' ? '\b' : c == 'f' ? '\f' : c; continue; }
            unsigned u = hex();
            if (u >= 0xD800 && u < 0xDC00) { at += 2; u = 0x10000 + ((u - 0xD800) << 10) + hex() - 0xDC00; }
            if (u < 0x80) out += char(u);
            else if (u < 0x800) { out += char(0xC0 | u >> 6); out += char(0x80 | (u & 63)); }
            else if (u < 0x10000) { out += char(0xE0 | u >> 12); out += char(0x80 | (u >> 6 & 63)); out += char(0x80 | (u & 63)); }
            else { out += char(0xF0 | u >> 18); out += char(0x80 | (u >> 12 & 63)); out += char(0x80 | (u >> 6 & 63)); out += char(0x80 | (u & 63)); }
        }
        at++;
        return out;
    }
    Value read() {
        Value v;
        char c = *at;
        if (c == '"') { v.kind = Value::Text; v.s = text(); return v; }
        if (c == '[') {
            v.kind = Value::List;
            for (at++; *at != ']';) { if (*at == ',') at++; v.items.push_back(read()); }
            at++;
            return v;
        }
        if (c == '{') {
            v.kind = Value::Map;
            for (at++; *at != '}';) { if (*at == ',') at++; std::string k = text(); at++; v.fields.emplace_back(std::move(k), read()); }
            at++;
            return v;
        }
        if (c == 't') { at += 4; v.kind = Value::Bool; v.i = 1; return v; }
        if (c == 'f') { at += 5; v.kind = Value::Bool; return v; }
        if (c == 'n') { at += 4; return v; }
        const char *p = at + (c == '-');
        while (*p >= '0' && *p <= '9') p++;
        char *end;
        if (*p == '.' || *p == 'e' || *p == 'E') { v.kind = Value::Float; v.d = std::strtod(at, &end); }
        else { v.kind = Value::Int; v.i = std::strtoll(at, &end, 10); }
        at = end;
        return v;
    }
};

inline void quote(std::string &out, std::string_view t) {
    out += '"';
    for (unsigned char c : t) {
        if (c == '"' || c == '\\') { out += '\\'; out += char(c); }
        else if (c < 32) { char code[8]; std::snprintf(code, sizeof code, "\\u%04x", c); out += code; }
        else out += char(c);
    }
    out += '"';
}

template <class T> std::string type_name() {
    int status = 0;
    std::unique_ptr<char, void (*)(void *)> t(abi::__cxa_demangle(typeid(T).name(), nullptr, nullptr, &status), std::free);
    return status == 0 ? t.get() : typeid(T).name();
}

[[noreturn]] inline void wrong(int n, const char *wanted, const Value &v) {
    throw Error("argument " + std::to_string(n) + " must be " + wanted + ", not " + v.name());
}

// Things that stay here; Kravo has only their number.
inline std::vector<std::shared_ptr<void>> held;

template <class T> std::shared_ptr<T> from_held(const Value &v, int n) {
    const Value *number = v.find("__held__"), *type = v.find("type");
    if (!number || !type) wrong(n, "something this file gave before", v);
    if (type->s != type_name<T>()) throw Error("argument " + std::to_string(n) + " must be a " + type_name<T>() + ", not a " + type->s);
    return std::static_pointer_cast<T>(held.at(number->i - 1));
}
template <class T> void put_held(std::string &out, std::shared_ptr<T> p) {
    if (!p) { out += "null"; return; }
    held.push_back(std::const_pointer_cast<std::remove_const_t<T>>(p));
    out += "{\"__held__\":" + std::to_string(held.size()) + ",\"type\":";
    quote(out, type_name<std::remove_const_t<T>>());
    out += '}';
}

template <class T> using Plain = std::remove_cv_t<std::remove_reference_t<T>>;

// For a struct whose fields are all public: each(f, x) calls f(name, field) for them.
template <class T> struct Fields { static constexpr bool known = false; };

// --- From Kravo (`From<T>::get`) and to Kravo (`To<T>::put`), for each kind of type ---

// What has no other rule is a struct or class of the file. With known fields it is a map
// in Kravo; any other stays here.
template <class T, class = void> struct From {
    static constexpr bool kept = !Fields<T>::known;
    static T get(const Value &v, int n) {
        if constexpr (Fields<T>::known && std::is_default_constructible_v<T>) {
            if (v.kind != Value::Map) wrong(n, "a map", v);
            T out{};
            Fields<T>::each([&](const char *name, auto &x) {
                const Value *f = v.find(name);
                if (!f) throw Error("argument " + std::to_string(n) + " has no '" + name + "'");
                x = From<Plain<decltype(x)>>::get(*f, n);
            }, out);
            return out;
        } else if constexpr (std::is_copy_constructible_v<T>) {
            return T(*from_held<T>(v, n));
        } else {
            throw Error("argument " + std::to_string(n) + " cannot be copied");
        }
    }
};
template <class T, class = void> struct To {
    static void put(std::string &out, const T &v) {
        if constexpr (Fields<T>::known) {
            char mark = '{';
            Fields<T>::each([&](const char *name, const auto &x) {
                out += mark;
                mark = ',';
                quote(out, name);
                out += ':';
                To<Plain<decltype(x)>>::put(out, x);
            }, const_cast<T &>(v));
            out += '}';
        } else if constexpr (std::is_copy_constructible_v<T>) {
            put_held<T>(out, std::make_shared<T>(v));
        } else {
            throw Error("a " + type_name<T>() + " cannot be copied");
        }
    }
};
template <class T, class = void> struct Kept : std::false_type {};
template <class T> struct Kept<T, std::void_t<decltype(From<T>::kept)>> : std::bool_constant<From<T>::kept> {};

template <> struct From<bool> {
    static bool get(const Value &v, int n) { if (v.kind != Value::Bool) wrong(n, "a bool", v); return v.i != 0; }
};
template <> struct From<char> {
    static char get(const Value &v, int n) { if (v.kind != Value::Text || v.s.size() != 1) wrong(n, "one letter", v); return v.s[0]; }
};
template <class T> struct From<T, std::enable_if_t<std::is_integral_v<T> && !std::is_same_v<T, bool> && !std::is_same_v<T, char>>> {
    static T get(const Value &v, int n) {
        long long i = v.i;
        if (v.kind == Value::Float && std::fabs(v.d) < 9e18 && double((long long)v.d) == v.d) i = (long long)v.d;
        else if (v.kind != Value::Int) wrong(n, "an int", v);
        if ((std::is_unsigned_v<T> && i < 0) || (long long)T(i) != i)
            throw Error("argument " + std::to_string(n) + " is " + std::to_string(i) + ", which does not fit into " + type_name<T>());
        return T(i);
    }
};
template <class T> struct From<T, std::enable_if_t<std::is_floating_point_v<T>>> {
    static T get(const Value &v, int n) {
        if (v.kind == Value::Float) return T(v.d);
        if (v.kind != Value::Int) wrong(n, "a number", v);
        if (std::llabs(v.i) > (1ll << 53) && (long long)double(v.i) != v.i) throw Error(std::to_string(v.i) + " is too large to be a float");
        return T(v.i);
    }
};
template <class T> struct From<T, std::enable_if_t<std::is_enum_v<T>>> {
    static T get(const Value &v, int n) { return T(From<std::underlying_type_t<T>>::get(v, n)); }
};
template <> struct From<std::string> {
    static std::string get(const Value &v, int n) { if (v.kind != Value::Text) wrong(n, "a text", v); return v.s; }
};
template <> struct From<std::string_view> {
    static std::string_view get(const Value &v, int n) { if (v.kind != Value::Text) wrong(n, "a text", v); return v.s; }
};
template <> struct From<const char *> {
    static const char *get(const Value &v, int n) {
        if (v.kind == Value::None) return nullptr;
        if (v.kind != Value::Text) wrong(n, "a text", v);
        return v.s.c_str();
    }
};
template <class T> struct From<std::optional<T>> {
    static std::optional<T> get(const Value &v, int n) { if (v.kind == Value::None) return std::nullopt; return From<T>::get(v, n); }
};
template <class C, class T> C list_from(const Value &v, int n) {
    if (v.kind != Value::List) wrong(n, "a list", v);
    C out;
    for (auto &x : v.items) out.insert(out.end(), From<T>::get(x, n));
    return out;
}
template <class T, class A> struct From<std::vector<T, A>> { static std::vector<T, A> get(const Value &v, int n) { return list_from<std::vector<T, A>, T>(v, n); } };
template <class T, class A> struct From<std::list<T, A>> { static std::list<T, A> get(const Value &v, int n) { return list_from<std::list<T, A>, T>(v, n); } };
template <class T, class A, class B> struct From<std::set<T, A, B>> { static std::set<T, A, B> get(const Value &v, int n) { return list_from<std::set<T, A, B>, T>(v, n); } };
template <class T, class A, class B, class C> struct From<std::unordered_set<T, A, B, C>> { static std::unordered_set<T, A, B, C> get(const Value &v, int n) { return list_from<std::unordered_set<T, A, B, C>, T>(v, n); } };
template <class T, size_t N> struct From<std::array<T, N>> {
    static std::array<T, N> get(const Value &v, int n) {
        if (v.kind != Value::List) wrong(n, "a list", v);
        if (v.items.size() != N) throw Error("argument " + std::to_string(n) + " must have " + std::to_string(N) + " items, not " + std::to_string(v.items.size()));
        std::array<T, N> out{};
        for (size_t i = 0; i < N; i++) out[i] = From<T>::get(v.items[i], n);
        return out;
    }
};
template <class M> M map_from(const Value &v, int n) {
    if (v.kind != Value::Map) wrong(n, "a map", v);
    M out;
    for (auto &f : v.fields) out.emplace(f.first, From<typename M::mapped_type>::get(f.second, n));
    return out;
}
template <class T, class A, class B> struct From<std::map<std::string, T, A, B>> { static auto get(const Value &v, int n) { return map_from<std::map<std::string, T, A, B>>(v, n); } };
template <class T, class A, class B, class C> struct From<std::unordered_map<std::string, T, A, B, C>> { static auto get(const Value &v, int n) { return map_from<std::unordered_map<std::string, T, A, B, C>>(v, n); } };
template <class A, class B> struct From<std::pair<A, B>> {
    static std::pair<A, B> get(const Value &v, int n) {
        if (v.kind != Value::List || v.items.size() != 2) wrong(n, "a list of two", v);
        return {From<A>::get(v.items[0], n), From<B>::get(v.items[1], n)};
    }
};

template <class T> struct From<T *, std::enable_if_t<!std::is_same_v<std::remove_const_t<T>, char>>> {
    static T *get(const Value &v, int n) { return v.kind == Value::None ? nullptr : from_held<std::remove_const_t<T>>(v, n).get(); }
};
template <class T> struct From<std::shared_ptr<T>> {
    static std::shared_ptr<T> get(const Value &v, int n) { return v.kind == Value::None ? nullptr : from_held<T>(v, n); }
};

template <> struct To<bool> { static void put(std::string &out, bool v) { out += v ? "true" : "false"; } };
template <> struct To<char> { static void put(std::string &out, char v) { quote(out, {&v, 1}); } };
template <class T> struct To<T, std::enable_if_t<std::is_integral_v<T> && !std::is_same_v<T, bool> && !std::is_same_v<T, char>>> {
    static void put(std::string &out, T v) {
        if constexpr (std::is_unsigned_v<T>) if ((unsigned long long)v > 9223372036854775807ull) throw Error(std::to_string(v) + " is too large for Kravo");
        out += std::to_string((long long)v);
    }
};
template <class T> struct To<T, std::enable_if_t<std::is_floating_point_v<T>>> {
    static void put(std::string &out, T x) {
        double v = double(x);
        if (!std::isfinite(v)) throw Error(std::isnan(v) ? "nan cannot be sent to Kravo" : "infinity cannot be sent to Kravo");
        char t[40];
        std::snprintf(t, sizeof t, "%.15g", v);
        if (std::strtod(t, nullptr) != v) std::snprintf(t, sizeof t, "%.17g", v);
        out += t;
        if (!std::strpbrk(t, ".e")) out += ".0";
    }
};
template <class T> struct To<T, std::enable_if_t<std::is_enum_v<T>>> { static void put(std::string &out, T v) { To<std::underlying_type_t<T>>::put(out, std::underlying_type_t<T>(v)); } };
template <> struct To<std::string> { static void put(std::string &out, const std::string &v) { quote(out, v); } };
template <> struct To<std::string_view> { static void put(std::string &out, std::string_view v) { quote(out, v); } };
template <> struct To<const char *> { static void put(std::string &out, const char *v) { if (v) quote(out, v); else out += "null"; } };
template <> struct To<char *> { static void put(std::string &out, const char *v) { To<const char *>::put(out, v); } };
template <> struct To<std::nullopt_t> { static void put(std::string &out, std::nullopt_t) { out += "null"; } };
template <class T> struct To<std::optional<T>> { static void put(std::string &out, const std::optional<T> &v) { if (v) To<T>::put(out, *v); else out += "null"; } };
template <class C> void put_list(std::string &out, const C &v) {
    out += '[';
    bool more = false;
    for (const auto &x : v) {
        if (more) out += ',';
        more = true;
        To<typename C::value_type>::put(out, x);
    }
    out += ']';
}
template <class T, class A> struct To<std::vector<T, A>> { static void put(std::string &out, const std::vector<T, A> &v) { put_list(out, v); } };
template <class T, class A> struct To<std::list<T, A>> { static void put(std::string &out, const std::list<T, A> &v) { put_list(out, v); } };
template <class T, class A, class B> struct To<std::set<T, A, B>> { static void put(std::string &out, const std::set<T, A, B> &v) { put_list(out, v); } };
template <class T, class A, class B, class C> struct To<std::unordered_set<T, A, B, C>> { static void put(std::string &out, const std::unordered_set<T, A, B, C> &v) { put_list(out, v); } };
template <class T, size_t N> struct To<std::array<T, N>> { static void put(std::string &out, const std::array<T, N> &v) { put_list(out, v); } };
template <class M> void put_map(std::string &out, const M &v) {
    out += '{';
    bool more = false;
    for (const auto &f : v) {
        if (more) out += ',';
        more = true;
        if constexpr (std::is_arithmetic_v<typename M::key_type>) quote(out, std::to_string(f.first)); else quote(out, f.first);
        out += ':';
        To<typename M::mapped_type>::put(out, f.second);
    }
    out += '}';
}
template <class K, class T, class A, class B> struct To<std::map<K, T, A, B>> { static void put(std::string &out, const std::map<K, T, A, B> &v) { put_map(out, v); } };
template <class K, class T, class A, class B, class C> struct To<std::unordered_map<K, T, A, B, C>> { static void put(std::string &out, const std::unordered_map<K, T, A, B, C> &v) { put_map(out, v); } };
template <class A, class B> struct To<std::pair<A, B>> {
    static void put(std::string &out, const std::pair<A, B> &v) { out += '['; To<A>::put(out, v.first); out += ','; To<B>::put(out, v.second); out += ']'; }
};
template <class... T> struct To<std::tuple<T...>> {
    static void put(std::string &out, const std::tuple<T...> &v) {
        out += '[';
        std::apply([&](const T &...x) { size_t i = 0; ((out += i++ ? "," : "", To<T>::put(out, x)), ...); }, v);
        out += ']';
    }
};
template <class T> struct To<T *, std::enable_if_t<!std::is_same_v<std::remove_const_t<T>, char>>> {
    static void put(std::string &out, T *v) { put_held<T>(out, std::shared_ptr<T>(v, [](T *) {})); }
};
template <class T> struct To<std::shared_ptr<T>> { static void put(std::string &out, const std::shared_ptr<T> &v) { put_held<T>(out, v); } };
template <class T> struct To<std::unique_ptr<T>> { static void put(std::string &out, std::unique_ptr<T> &v) { put_held<T>(out, std::shared_ptr<T>(std::move(v))); } };

// --- calling ---

template <class T> constexpr bool changes = std::is_lvalue_reference_v<T> && !std::is_const_v<std::remove_reference_t<T>> && !Kept<Plain<T>>::value;

// An argument for a parameter of type P, and how it is handed over.
template <class P> struct Slot {
    using T = Plain<P>;
    std::conditional_t<Kept<T>::value, std::shared_ptr<T>, T> x;
    Slot(const Value &v, int n) : x([&] { if constexpr (Kept<T>::value) return from_held<T>(v, n); else return From<T>::get(v, n); }()) {}
    P &&pass() { if constexpr (Kept<T>::value) return static_cast<P &&>(*x); else return static_cast<P &&>(x); }
};

template <class R, class... A, size_t... I>
void call_with(std::string &out, R (*f)(A...), const std::vector<Value> &args, std::index_sequence<I...>) {
    if (args.size() != sizeof...(A) + 1)
        throw Error("it needs " + std::to_string(sizeof...(A)) + " arguments, not " + std::to_string(args.size() - 1));
    std::tuple<Slot<A>...> given{Slot<A>(args[I + 1], int(I + 1))...};
    if constexpr (std::is_void_v<R>) {
        f(std::get<I>(given).pass()...);
        // What a function changes instead of giving back is its result.
        if constexpr ((int(changes<A>) + ... + 0) == 1) {
            auto put = [&](auto &slot, auto changed) { if constexpr (decltype(changed)::value) To<Plain<decltype(slot.x)>>::put(out, slot.x); };
            (put(std::get<I>(given), std::bool_constant<changes<A>>{}), ...);
        } else out += "null";
    } else if constexpr (Kept<Plain<R>>::value) {
        if constexpr (std::is_reference_v<R>) {
            std::remove_reference_t<R> &r = f(std::get<I>(given).pass()...);
            put_held(out, std::shared_ptr<std::remove_reference_t<R>>(&r, [](auto *) {}));
        } else put_held(out, std::make_shared<Plain<R>>(f(std::get<I>(given).pass()...)));
    } else {
        Plain<R> r = f(std::get<I>(given).pass()...);
        To<Plain<R>>::put(out, r);
    }
}

template <class R, class... A> void call(std::string &out, R (*f)(A...), const std::vector<Value> &args) {
    call_with(out, f, args, std::index_sequence_for<A...>{});
}
template <class R, class... A> void call(std::string &out, R (*f)(A...) noexcept, const std::vector<Value> &args) {
    call(out, static_cast<R (*)(A...)>(f), args);
}
[[noreturn]] inline void wrong_count(size_t least, size_t most, size_t n) {
    std::string wanted = std::to_string(least);
    if (most != least) wanted += " to " + std::to_string(most);
    throw Error("it needs " + wanted + " arguments, not " + std::to_string(n));
}

using Functions = std::map<std::string, void (*)(std::string &, const std::vector<Value> &)>;

inline int serve(const Functions &functions) {
    std::string in, file;
    size_t done = 0;
    bool first = true;
    for (;;) {
        size_t end = in.find('\n', done);
        while (end == std::string::npos) {
            in.erase(0, done);
            done = 0;
            char part[65536];
            ssize_t n = read(3, part, sizeof part);
            if (n < 0 && errno == EINTR) continue;
            if (n <= 0) return 0;
            size_t seen = in.size();
            in.append(part, size_t(n));
            end = in.find('\n', seen);
        }
        in[end] = 0;
        const char *line = in.data() + done;
        done = end + 1;
        if (first) { file = line; first = false; continue; }
        std::string out;
        try {
            Value question = Reader{line}.read();
            auto f = functions.find(question.items[0].s);
            if (f == functions.end()) throw Error("there is no function '" + question.items[0].s + "'");
            out = "[";
            f->second(out, question.items);
            out += "]\n";
        } catch (const Error &e) {
            out = "{\"err\":"; quote(out, e.what()); out += ",\"at\":"; quote(out, file); out += "}\n";
        } catch (const std::exception &e) {
            int status = 0;
            std::unique_ptr<char, void (*)(void *)> t(abi::__cxa_demangle(typeid(e).name(), nullptr, nullptr, &status), std::free);
            out = "{\"err\":"; quote(out, std::string(t ? t.get() : "error") + ": " + e.what()); out += ",\"at\":"; quote(out, file); out += "}\n";
        } catch (...) {
            out = "{\"err\":\"something that is not an exception was thrown\",\"at\":"; quote(out, file); out += "}\n";
        }
        std::cout.flush();
        std::fflush(stdout);
        for (size_t at = 0; at < out.size();) {
            ssize_t n = write(4, out.data() + at, out.size() - at);
            if (n < 0 && errno != EINTR) return 0;
            if (n > 0) at += size_t(n);
        }
    }
}

}  // namespace kravo
