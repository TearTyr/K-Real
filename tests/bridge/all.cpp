// int notMe(int a) { return a; }
#include <cstdlib>
#include <iostream>
#include <map>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

struct Person {
    std::string name;
    int age;
    std::vector<std::string> tags;
};

static int counter = 0;

long long add(long long a, long long b) { return a + b; }
double half(double x) { return x / 2; }
std::string greet(const std::string &name) { return "Hello, " + name + "!"; }
double total(const std::vector<double> &numbers) {
    double sum = 0;
    for (double n : numbers) sum += n;
    return sum;
}
std::vector<long long> double_all(std::vector<long long> numbers) {
    for (auto &n : numbers) n *= 2;
    return numbers;
}
std::string describe(const Person &p) { return p.name + " is " + std::to_string(p.age); }
Person person(std::string name, int age) { return {name, age, {"a", "b"}}; }
bool is_even(int n) { return n % 2 == 0; }
void nothing() {}
void say(const char *text) { std::cout << text << "\n"; }
int count() { return ++counter; }
void fail(const std::string &text) { throw std::invalid_argument(text); }
void crash() { std::abort(); }
std::map<std::string, int> lengths(const std::vector<std::string> &words) {
    std::map<std::string, int> out;
    for (auto &w : words) out[w] = (int)w.size();
    return out;
}
std::optional<int> find(const std::vector<int> &list, int x) {
    for (size_t i = 0; i < list.size(); i++) if (list[i] == x) return (int)i;
    return std::nullopt;
}
template <class T> T generic(T x) { return x; }
