# def not_me(a)
=begin
def nor_me(a)
end
=end
$counter = 0

def add(a, b = 10) = a + b

def half(x)
  x / 2.0
end

def greet(name = "stranger")
  "Hello, #{name}!"
end

def total(numbers) = numbers.sum

def double_all(numbers)
  numbers.map { |n| 2 * n }
end

def describe(person)
  "#{person["name"]} is #{person["age"]}"
end

def person(name, age)
  { name: name, age: age, tags: [:a, "b"] }
end

def is_even(n)
  n % 2 == 0
end

def nothing
end

def say(text)
  puts text
end

def count
  $counter += 1
end

def fail(text)
  raise ArgumentError, text
end

def crash
  Process.kill("ABRT", $$)
  sleep
end

def echo(value) = value

def join(*parts, sep: "-")
  parts.join(sep)
end

class Box
  attr_reader :value
  def initialize(value)
    @value = value
  end
end

def box(value) = Box.new(value)
def unbox(b) = b.value

module Tools
  def self.triple(x)
    3 * x
  end
  def not_this(x)
    x
  end
end
