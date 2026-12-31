# Answers what a Kravo program asks of a shell file (see bridge/bridge.kv). A question
# is a line that the shell itself understands: the function and its arguments, quoted.
# The answer is the exit code, then what the function printed, both on one line.
exec 5<&3 6>&4 3<&- 4>&-
IFS= read -r kravo_file <&5
IFS= read -r kravo_text <&5
kravo_loaded=
kravo_quote() {
  kravo_out=${kravo_out//\\/\\\\}
  kravo_out=${kravo_out//\"/\\\"}
  kravo_out=${kravo_out//$'\n'/\\n}
  kravo_out=${kravo_out//$'\t'/\\t}
  kravo_out=${kravo_out//$'\r'/\\r}
}
while IFS= read -r kravo_line <&5; do
  if [ -z "$kravo_loaded" ]; then
    # What functions print and what they complain about, in files without a name.
    kravo_out=$(mktemp) && kravo_err=$(mktemp) || exit 1
    exec 7>>"$kravo_out" 9>>"$kravo_err"
    rm -f "$kravo_out" "$kravo_err"
    kravo_loaded=1
    eval "$(printf '%b' "$kravo_text")"
  fi
  : >/proc/self/fd/7
  : >/proc/self/fd/9
  # The function runs in this shell, so its variables stay.
  eval "$kravo_line" >&7 2>&9 5<&- 6>&-
  kravo_code=$?
  kravo_out=$(</proc/self/fd/7)
  kravo_err=$(</proc/self/fd/9)
  if [ "$kravo_code" = 0 ]; then
    [ -n "$kravo_err" ] && printf '%s\n' "$kravo_err" >&2
    kravo_quote
    printf '["%s"]\n' "$kravo_out" >&6
  else
    kravo_out=$kravo_err
    kravo_quote
    [ -n "$kravo_out" ] && kravo_out="$kravo_out "
    printf '{"err":"%s(exit code %s)","at":"%s"}\n' "$kravo_out" "$kravo_code" "$kravo_file" >&6
  fi
done
