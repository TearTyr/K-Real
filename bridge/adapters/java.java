// The part of a worker for a Java file that is the same for every file (see
// bridge/bridge.kv). It finds the public static functions of the classes beside it.
import java.io.*;
import java.lang.reflect.*;
import java.math.BigDecimal;
import java.math.BigInteger;
import java.nio.charset.StandardCharsets;
import java.util.*;

public final class KravoWorker {
    static final class Wrong extends RuntimeException {
        Wrong(String why) { super(why, null, false, false); }
    }

    // --- reading JSON ---

    static final class Reader {
        final String text;
        int at = 0;
        Reader(String text) { this.text = text; }

        String string() {
            StringBuilder out = new StringBuilder();
            at++;
            while (true) {
                char c = text.charAt(at++);
                if (c == '"') return out.toString();
                if (c == '\\') {
                    c = text.charAt(at++);
                    switch (c) {
                        case 'n': c = '\n'; break;
                        case 't': c = '\t'; break;
                        case 'r': c = '\r'; break;
                        case 'b': c = '\b'; break;
                        case 'f': c = '\f'; break;
                        case 'u': c = (char) Integer.parseInt(text.substring(at, at + 4), 16); at += 4; break;
                        default:
                    }
                }
                out.append(c);
            }
        }

        Object read() {
            char c = text.charAt(at);
            switch (c) {
                case '"': return string();
                case '[': {
                    List<Object> out = new ArrayList<>();
                    at++;
                    while (text.charAt(at) != ']') {
                        if (text.charAt(at) == ',') at++;
                        out.add(read());
                    }
                    at++;
                    return out;
                }
                case '{': {
                    Map<String, Object> out = new LinkedHashMap<>();
                    at++;
                    while (text.charAt(at) != '}') {
                        if (text.charAt(at) == ',') at++;
                        String key = string();
                        at++;
                        out.put(key, read());
                    }
                    at++;
                    return out;
                }
                case 't': at += 4; return true;
                case 'f': at += 5; return false;
                case 'n': at += 4; return null;
                default: {
                    int from = at;
                    boolean whole = true;
                    while (at < text.length() && ",]}".indexOf(text.charAt(at)) < 0) {
                        if (".eE".indexOf(text.charAt(at)) >= 0) whole = false;
                        at++;
                    }
                    String t = text.substring(from, at);
                    if (whole) return Long.parseLong(t);
                    return Double.parseDouble(t);
                }
            }
        }
    }

    // --- things that stay here; Kravo has only their number ---

    static final List<Object> held = new ArrayList<>();

    static Object heldOf(Object v) {
        if (v instanceof Map && ((Map<?, ?>) v).get("__held__") instanceof Long) {
            long n = (Long) ((Map<?, ?>) v).get("__held__");
            if (n >= 1 && n <= held.size()) return held.get((int) n - 1);
        }
        return null;
    }

    // --- from Kravo ---

    static String kind(Object v) {
        if (v == null) return "none";
        if (v instanceof Boolean) return "a bool";
        if (v instanceof Long) return "an int";
        if (v instanceof Double) return "a float";
        if (v instanceof String) return "a text";
        if (v instanceof List) return "a list";
        return "a map";
    }

    static Wrong wrong(String name, String wanted, Object v) { return new Wrong(name + " must be " + wanted + ", not " + kind(v)); }

    static Object whole(Object v, String name, String type, long least, long most) {
        long i;
        if (v instanceof Long) i = (Long) v;
        else if (v instanceof Double && (Double) v == Math.rint((Double) v) && Math.abs((Double) v) < 9e18) i = (long) (double) (Double) v;
        else throw wrong(name, "an int", v);
        if (i < least || i > most) throw new Wrong(name + " is " + i + ", which does not fit into " + type);
        return i;
    }

    static double real(Object v, String name) {
        if (v instanceof Number) return ((Number) v).doubleValue();
        throw wrong(name, "a number", v);
    }

    static Class<?> raw(Type t) {
        if (t instanceof Class) return (Class<?>) t;
        if (t instanceof ParameterizedType) return raw(((ParameterizedType) t).getRawType());
        if (t instanceof GenericArrayType) return Array.newInstance(raw(((GenericArrayType) t).getGenericComponentType()), 0).getClass();
        if (t instanceof WildcardType) return raw(((WildcardType) t).getUpperBounds()[0]);
        if (t instanceof TypeVariable) return raw(((TypeVariable<?>) t).getBounds()[0]);
        return Object.class;
    }

    static Type inside(Type t, int i) {
        if (t instanceof ParameterizedType) return ((ParameterizedType) t).getActualTypeArguments()[i];
        return Object.class;
    }

    static Object take(Object v, Type type, String name) throws ReflectiveOperationException {
        Class<?> c = raw(type);
        Object kept = heldOf(v);
        if (kept != null) {
            if (c.isInstance(kept)) return kept;
            throw new Wrong(name + " must be a " + c.getSimpleName() + ", not a " + kept.getClass().getSimpleName());
        }
        if (c == Object.class) return v;
        if (v == null) {
            if (c == Optional.class) return Optional.empty();
            if (c.isPrimitive()) throw wrong(name, c == boolean.class ? "a bool" : "a number", v);
            return null;
        }
        if (c == long.class || c == Long.class) return whole(v, name, "long", Long.MIN_VALUE, Long.MAX_VALUE);
        if (c == int.class || c == Integer.class) return (int) (long) (Long) whole(v, name, "int", Integer.MIN_VALUE, Integer.MAX_VALUE);
        if (c == short.class || c == Short.class) return (short) (long) (Long) whole(v, name, "short", Short.MIN_VALUE, Short.MAX_VALUE);
        if (c == byte.class || c == Byte.class) return (byte) (long) (Long) whole(v, name, "byte", Byte.MIN_VALUE, Byte.MAX_VALUE);
        if (c == double.class || c == Double.class) return real(v, name);
        if (c == float.class || c == Float.class) return (float) real(v, name);
        if (c == boolean.class || c == Boolean.class) {
            if (v instanceof Boolean) return v;
            throw wrong(name, "a bool", v);
        }
        if (c == char.class || c == Character.class) {
            if (v instanceof String && ((String) v).length() == 1) return ((String) v).charAt(0);
            throw wrong(name, "one letter", v);
        }
        if (c == String.class || c == CharSequence.class) {
            if (v instanceof String) return v;
            throw wrong(name, "a text", v);
        }
        if (c == Number.class && v instanceof Number) return v;
        if (c == BigInteger.class) return BigInteger.valueOf((Long) whole(v, name, "long", Long.MIN_VALUE, Long.MAX_VALUE));
        if (c == BigDecimal.class && v instanceof Number) return new BigDecimal(v.toString());
        if (c == Optional.class) return Optional.of(take(v, inside(type, 0), name));
        if (c.isEnum()) {
            for (Object x : c.getEnumConstants()) if (((Enum<?>) x).name().equals(v)) return x;
            throw new Wrong(name + " cannot be " + v + "; it is one of " + Arrays.toString(c.getEnumConstants()));
        }
        if (c.isArray()) {
            Type item = type instanceof GenericArrayType ? ((GenericArrayType) type).getGenericComponentType() : c.getComponentType();
            if (v instanceof String && item == byte.class) return ((String) v).getBytes(StandardCharsets.UTF_8);
            if (!(v instanceof List)) throw wrong(name, "a list", v);
            List<?> l = (List<?>) v;
            Object out = Array.newInstance(raw(item), l.size());
            for (int i = 0; i < l.size(); i++) Array.set(out, i, take(l.get(i), item, name + "[" + i + "]"));
            return out;
        }
        if (Iterable.class.isAssignableFrom(c)) {
            if (!(v instanceof List)) throw wrong(name, "a list", v);
            Collection<Object> out;
            if (c.isAssignableFrom(ArrayList.class)) out = new ArrayList<>();
            else if (c.isAssignableFrom(LinkedHashSet.class)) out = new LinkedHashSet<>();
            else if (c.isAssignableFrom(TreeSet.class)) out = new TreeSet<>();
            else if (c.isAssignableFrom(ArrayDeque.class)) out = new ArrayDeque<>();
            else out = collection(c);
            int i = 0;
            for (Object x : (List<?>) v) out.add(take(x, inside(type, 0), name + "[" + i++ + "]"));
            return out;
        }
        if (Map.class.isAssignableFrom(c)) {
            if (!(v instanceof Map)) throw wrong(name, "a map", v);
            Map<Object, Object> out;
            if (c.isAssignableFrom(LinkedHashMap.class)) out = new LinkedHashMap<>();
            else if (c.isAssignableFrom(TreeMap.class)) out = new TreeMap<>();
            else out = map(c);
            for (Map.Entry<?, ?> e : ((Map<?, ?>) v).entrySet()) {
                Object key = e.getKey();
                if (raw(inside(type, 0)) != String.class && raw(inside(type, 0)) != Object.class) key = take(new Reader((String) key).read(), inside(type, 0), "a key of " + name);
                out.put(key, take(e.getValue(), inside(type, 1), name + "." + e.getKey()));
            }
            return out;
        }
        if (!(v instanceof Map)) throw wrong(name, c.isRecord() || open(c) ? "a map" : "a " + c.getSimpleName() + " that this file gave before", v);
        Map<?, ?> m = (Map<?, ?>) v;
        if (c.isRecord()) {
            RecordComponent[] parts = c.getRecordComponents();
            Class<?>[] types = new Class<?>[parts.length];
            Object[] given = new Object[parts.length];
            for (int i = 0; i < parts.length; i++) {
                String key = parts[i].getName();
                types[i] = parts[i].getType();
                if (!m.containsKey(key)) throw new Wrong(name + " has no '" + key + "'");
                given[i] = take(m.get(key), parts[i].getGenericType(), name + "." + key);
            }
            Constructor<?> make = c.getDeclaredConstructor(types);
            make.setAccessible(true);
            return make.newInstance(given);
        }
        if (!open(c)) throw new Wrong(name + " must be a " + c.getSimpleName() + " that this file gave before");
        Constructor<?> make = c.getDeclaredConstructor();
        make.setAccessible(true);
        Object out = make.newInstance();
        for (Field f : parts(c)) if (m.containsKey(f.getName())) f.set(out, take(m.get(f.getName()), f.getGenericType(), name + "." + f.getName()));
        return out;
    }

    @SuppressWarnings("unchecked")
    static Collection<Object> collection(Class<?> c) throws ReflectiveOperationException { return (Collection<Object>) c.getDeclaredConstructor().newInstance(); }
    @SuppressWarnings("unchecked")
    static Map<Object, Object> map(Class<?> c) throws ReflectiveOperationException { return (Map<Object, Object>) c.getDeclaredConstructor().newInstance(); }

    static List<Field> parts(Class<?> c) {
        List<Field> out = new ArrayList<>();
        for (Field f : c.getDeclaredFields()) {
            if (Modifier.isStatic(f.getModifiers()) || f.isSynthetic()) continue;
            f.setAccessible(true);
            out.add(f);
        }
        return out;
    }

    // Whether all fields of a class are public, so that a map can stand for it.
    static boolean open(Class<?> c) {
        if (c.getSuperclass() != Object.class || c.isAnonymousClass() || !c.getName().equals(c.getName().replace("java.", ""))) return false;
        int n = 0;
        for (Field f : c.getDeclaredFields()) {
            if (Modifier.isStatic(f.getModifiers()) || f.isSynthetic()) continue;
            if (!Modifier.isPublic(f.getModifiers())) return false;
            n++;
        }
        return n > 0;
    }

    // --- to Kravo ---

    static void quote(StringBuilder o, String t) {
        o.append('"');
        for (int i = 0; i < t.length(); i++) {
            char c = t.charAt(i);
            if (c == '"' || c == '\\') o.append('\\').append(c);
            else if (c < 32) o.append(String.format("\\u%04x", (int) c));
            else o.append(c);
        }
        o.append('"');
    }

    static void list(StringBuilder o, Iterable<?> all) throws ReflectiveOperationException {
        char mark = '[';
        for (Object x : all) {
            o.append(mark);
            mark = ',';
            give(o, x);
        }
        if (mark == '[') o.append('[');
        o.append(']');
    }

    static void give(StringBuilder o, Object v) throws ReflectiveOperationException {
        if (v == null) o.append("null");
        else if (v instanceof Boolean || v instanceof Long || v instanceof Integer || v instanceof Short || v instanceof Byte) o.append(v);
        else if (v instanceof BigInteger) {
            if (((BigInteger) v).bitLength() > 63) throw new Wrong(v + " is too large for Kravo");
            o.append(v);
        } else if (v instanceof Number) {
            double d = ((Number) v).doubleValue();
            if (Double.isNaN(d) || Double.isInfinite(d)) throw new Wrong((Double.isNaN(d) ? "nan" : "infinity") + " cannot be sent to Kravo");
            o.append(d);
        } else if (v instanceof CharSequence || v instanceof Character) quote(o, v.toString());
        else if (v instanceof Enum) quote(o, ((Enum<?>) v).name());
        else if (v instanceof Optional) give(o, ((Optional<?>) v).orElse(null));
        else if (v instanceof Iterable && v instanceof Collection) list(o, (Iterable<?>) v);
        else if (v instanceof java.util.stream.BaseStream) {
            List<Object> all = new ArrayList<>();
            ((java.util.stream.BaseStream<?, ?>) v).iterator().forEachRemaining(all::add);
            list(o, all);
        } else if (v.getClass().isArray()) {
            o.append('[');
            for (int i = 0; i < Array.getLength(v); i++) {
                if (i > 0) o.append(',');
                give(o, Array.get(v, i));
            }
            o.append(']');
        } else if (v instanceof Map) {
            char mark = '{';
            Map<?, ?> m = v instanceof HashMap && !(v instanceof LinkedHashMap) ? sorted((Map<?, ?>) v) : (Map<?, ?>) v;
            for (Map.Entry<?, ?> e : m.entrySet()) {
                o.append(mark);
                mark = ',';
                quote(o, String.valueOf(e.getKey()));
                o.append(':');
                give(o, e.getValue());
            }
            if (mark == '{') o.append('{');
            o.append('}');
        } else if (v.getClass().isRecord()) {
            char mark = '{';
            for (RecordComponent p : v.getClass().getRecordComponents()) {
                o.append(mark);
                mark = ',';
                quote(o, p.getName());
                o.append(':');
                p.getAccessor().setAccessible(true);
                give(o, p.getAccessor().invoke(v));
            }
            if (mark == '{') o.append('{');
            o.append('}');
        } else if (open(v.getClass())) {
            char mark = '{';
            for (Field f : parts(v.getClass())) {
                o.append(mark);
                mark = ',';
                quote(o, f.getName());
                o.append(':');
                give(o, f.get(v));
            }
            o.append('}');
        } else {
            held.add(v);
            o.append("{\"__held__\":").append(held.size()).append(",\"type\":");
            quote(o, v.getClass().getSimpleName());
            o.append('}');
        }
    }

    // A HashMap has no order of its own: sorted, so that every run gives the same.
    static Map<?, ?> sorted(Map<?, ?> m) {
        Map<String, Object> out = new TreeMap<>();
        for (Map.Entry<?, ?> e : m.entrySet()) out.put(String.valueOf(e.getKey()), e.getValue());
        return out;
    }

    // --- the worker ---

    static final Map<String, List<Method>> functions = new HashMap<>();
    static String file = "";

    // The list of the classes was put beside them when they were compiled.
    static void find() throws ReflectiveOperationException, IOException {
        BufferedReader names = new BufferedReader(new InputStreamReader(KravoWorker.class.getResourceAsStream("/names"), StandardCharsets.UTF_8));
        String line;
        while ((line = names.readLine()) != null) {
            if (line.contains("KravoWorker")) continue;
            Class<?> c = Class.forName(line.substring(2, line.length() - 6).replace('/', '.'));
            for (Method m : c.getDeclaredMethods()) {
                if (!Modifier.isStatic(m.getModifiers()) || !Modifier.isPublic(m.getModifiers()) || m.isSynthetic()) continue;
                m.setAccessible(true);
                functions.computeIfAbsent(m.getName(), k -> new ArrayList<>()).add(m);
                functions.computeIfAbsent(c.getSimpleName() + "." + m.getName(), k -> new ArrayList<>()).add(m);
            }
        }
    }

    static Object call(Method m, List<?> given) throws ReflectiveOperationException {
        Type[] types = m.getGenericParameterTypes();
        Object[] args = new Object[types.length];
        for (int i = 0; i < types.length; i++) {
            if (m.isVarArgs() && i == types.length - 1) {
                List<?> rest = given.subList(i, given.size());
                boolean whole = rest.size() == 1 && rest.get(0) instanceof List && raw(types[i]).getComponentType() != Object.class;
                args[i] = take(whole ? rest.get(0) : rest, types[i], "argument " + (i + 1));
            } else args[i] = take(given.get(i), types[i], "argument " + (i + 1));
        }
        return m.invoke(null, args);
    }

    static String answer(String line) {
        StringBuilder o = new StringBuilder("[");
        String why, at = file;
        try {
            List<?> question = (List<?>) new Reader(line).read();
            String name = (String) question.get(0);
            List<?> given = question.subList(1, question.size());
            List<Method> all = functions.get(name);
            if (all == null) throw new Wrong("there is no function '" + name + "'");
            Wrong last = null;
            boolean done = false;
            for (Method m : all) {
                int n = m.getParameterCount();
                if (m.isVarArgs() ? given.size() < n - 1 : given.size() != n) {
                    if (last == null) last = new Wrong(name + " needs " + n + " arguments, not " + given.size());
                    continue;
                }
                try {
                    give(o, call(m, given));
                    done = true;
                    break;
                } catch (Wrong e) {
                    // perhaps another version of the function takes these
                    last = e;
                    o.setLength(1);
                }
            }
            if (!done) throw last;
            return o.append("]\n").toString();
        } catch (InvocationTargetException e) {
            Throwable t = e.getCause();
            why = t.getClass().getSimpleName() + (t.getMessage() == null ? "" : ": " + t.getMessage());
            for (StackTraceElement s : t.getStackTrace()) {
                if (file.equals(s.getFileName())) {
                    at = file + ":" + s.getLineNumber();
                    break;
                }
            }
        } catch (Wrong e) {
            why = e.getMessage();
        } catch (Throwable e) {
            why = e.toString();
        }
        o.setLength(0);
        o.append("{\"err\":");
        quote(o, why);
        o.append(",\"at\":");
        quote(o, at);
        return o.append("}\n").toString();
    }

    public static void main(String[] args) throws Exception {
        BufferedReader asked = new BufferedReader(new InputStreamReader(new FileInputStream("/proc/self/fd/3"), StandardCharsets.UTF_8), 1 << 16);
        OutputStream answers = new FileOutputStream("/proc/self/fd/4");
        String line = asked.readLine();
        if (line == null) return;
        file = line;
        while ((line = asked.readLine()) != null) {
            if (functions.isEmpty()) find();
            String o = answer(line);
            System.out.flush();
            answers.write(o.getBytes(StandardCharsets.UTF_8));
        }
        System.exit(0);
    }
}
