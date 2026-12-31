# not_me() { }
counter=0

greet() {
  echo "Hello, ${1:-stranger}!"
}
function add { echo $(($1 + $2)); }
lines() { printf '%s\n' "$@"; }
count() { counter=$((counter + 1)); echo "$counter"; }
fail() { echo "$1" >&2; return 3; }
nothing() { :; }
crash() { exit 9; }
