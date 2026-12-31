a = []; (1..1000000).each { |i| a << (i % 3 == 0 ? "x" : i / 7.0) }; puts a.length
