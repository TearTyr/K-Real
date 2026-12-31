using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;

// public static int NotMe(int a) => a;
namespace Tests;

public record Person(string Name, int Age, string[] Tags);
public class Box { public object? Value; }

public static class All
{
    static int counter = 0;
    public static long Add(long a, long b = 10) => a + b;
    public static double Half(double x) { return x / 2; }
    public static string Greet(string name = "stranger") => $"Hello, {name}!";
    public static double Total(double[] numbers) => numbers.Sum();
    public static List<long> DoubleAll(List<long> numbers) => numbers.Select(n => 2 * n).ToList();
    public static string Describe(Person p) => $"{p.Name} is {p.Age}";
    public static Person MakePerson(string name, int age) => new(name, age, new[] { "a", "b" });
    public static bool IsEven(int n) => n % 2 == 0;
    public static void Nothing() { }
    public static void Say(string text) => Console.WriteLine(text);
    public static int Count() => ++counter;
    public static void Fail(string text) => throw new ArgumentException(text);
    public static void Crash() => Environment.Exit(9);
    public static object? Echo(object? value) => value;
    public static string Join(params string[] parts) => string.Join("-", parts);
    public static async Task<int> Later(int x) { await Task.Delay(5); return x + 1; }
    public static Box MakeBox(object value) => new Box { Value = value };
    public static object? Unbox(Box b) => b.Value;
    public static T Generic<T>(T x) => x;
    static int Hidden() => 1;
}
