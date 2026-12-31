import java.util.*;

// public static int notMe(int a) { return a; }
public class All {
    public record Person(String name, int age, List<String> tags) {}
    static class Box { Object value; Box(Object v) { value = v; } }
    private static int counter = 0;

    public static long add(long a, long b) { return a + b; }
    public static double half(double x) { return x / 2; }
    public static String greet(String name) { return "Hello, " + name + "!"; }
    public static double total(double[] numbers) { return Arrays.stream(numbers).sum(); }
    public static List<Long> doubleAll(List<Long> numbers) {
        return numbers.stream().map(n -> 2 * n).toList();
    }
    public static String describe(Map<String, Object> p) { return p.get("name") + " is " + p.get("age"); }
    public static Person person(String name, int age) { return new Person(name, age, List.of("a", "b")); }
    public static boolean isEven(int n) { return n % 2 == 0; }
    public static void nothing() {}
    public static void say(String text) { System.out.println(text); }
    public static int count() { return ++counter; }
    public static void fail(String text) { throw new IllegalArgumentException(text); }
    public static void crash() { Runtime.getRuntime().halt(9); }
    public static Object echo(Object value) { return value; }
    public static String join(String... parts) { return String.join("-", parts); }
    public static Box box(Object value) { return new Box(value); }
    public static Object unbox(Box b) { return b.value; }
    public static <T> T generic(T x) { return x; }
    private static int hidden() { return 1; }
}
