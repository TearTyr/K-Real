#!/usr/bin/env bash
# Compares K-Real with Python, Lua, LuaJIT, Blood and C on the same programs, and prints Markdown.
# Tools that are not installed are skipped with a note. Needs python3. Takes about one minute.
#
#   bash benchmarks/versus/run.sh [options]
#     --runs N            timed runs of each large program (default 3; small ones get 3 times as many)
#     --only a,b          only these programs
#     --build NAME='CMD {} -o {out}'  extra K-Real compiler: builds the .kr file {}, then {out} is run
#     --run   NAME='CMD {}'           extra K-Real command that runs the .kr file {} directly
#     --count             also count instructions with valgrind, which ignores a busy machine (2 minutes more)
#     --json FILE         every CPU time, wall time, count and size
#
# If native/build.kr exists, K-Real's own native compiler is a column without any option, as if by:
#   --build native='target/release/kreal run --allow-fs native/build.kr -- {} -o {out}'
#
# KREAL (default ./target/release/kreal), PYTHON, LUA, LUAJIT, BLOOD and CC name the programs to use.
# BLOOD_ARCHIVE names the Blood release archive, only to report its size. CPU picks the core.
# CFLAGS adds flags for the C programs, for example CFLAGS='-O1 -march=x86-64'.
set -euo pipefail
exec "${PYTHON:-python3}" "$(dirname "$0")/compare.py" "$@"
