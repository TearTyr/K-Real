package all

// func NotMe(a int) int { return a }
import (
	"errors"
	"fmt"
	"os"
)

type Person struct {
	Name string   `json:"name"`
	Age  int      `json:"age"`
	Tags []string `json:"tags"`
}

type Box struct{ value any }

var counter = 0

func Add(a, b int) int     { return a + b }
func Half(x float64) float64 { return x / 2 }
func Greet(name string) string { return "Hello, " + name + "!" }
func Total(numbers []float64) float64 {
	sum := 0.0
	for _, n := range numbers {
		sum += n
	}
	return sum
}
func DoubleAll(numbers []int) []int {
	out := make([]int, len(numbers))
	for i, n := range numbers {
		out[i] = 2 * n
	}
	return out
}
func Describe(p Person) string         { return fmt.Sprintf("%s is %d", p.Name, p.Age) }
func MakePerson(name string, age int) Person { return Person{name, age, []string{"a", "b"}} }
func IsEven(n int) bool                { return n%2 == 0 }
func Nothing()                         {}
func Say(text string)                  { fmt.Println(text) }
func Count() int                       { counter++; return counter }
func Fail(text string) error           { return errors.New(text) }
func Panic(text string)                { panic(text) }
func Crash()                           { os.Exit(9) }
func Echo(v any) any                   { return v }
func Join(parts ...string) string      { return fmt.Sprint(parts) }
func Two(n int) (int, string)          { return n, "two" }
func MakeBox(value any) *Box           { return &Box{value} }
func Unbox(b *Box) any                 { return b.value }
func Generic[T any](x T) T             { return x }
func hidden() int                      { return 1 }
