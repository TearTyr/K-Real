// Answers what a Kravo program asks of a PHP file (see bridge/bridge.kv).
namespace KravoBridge;

ini_set("display_errors", "0");
ini_set("html_errors", "0");
error_reporting(E_ALL);
set_error_handler(function ($level, $text, $path, $line) {
    if (!(error_reporting() & $level)) return false;
    throw new \ErrorException($text, 0, $level, $path, $line);
});

$asked = fopen("php://fd/3", "r");
$told = fopen("php://fd/4", "w");
$start = json_decode(fgets($asked) ?: "{}", true);
$held = [];

/** What JSON does not know, as something it does. */
function plain($v) {
    global $held;
    if (is_float($v) && !is_finite($v)) throw new \RangeException("$v cannot be sent to Kravo");
    if (is_array($v)) return array_map(__NAMESPACE__ . "\\plain", $v);
    if ($v instanceof \stdClass) return array_map(__NAMESPACE__ . "\\plain", (array)$v) ?: new \stdClass;
    if ($v instanceof \BackedEnum) return $v->value;
    if ($v instanceof \JsonSerializable) return plain($v->jsonSerialize());
    if ($v instanceof \DateTimeInterface) return $v->format(DATE_ATOM);
    if ($v instanceof \Traversable && !($v instanceof \ArrayAccess)) return plain(iterator_to_array($v, false));
    if (is_object($v) || is_resource($v)) {
        $held[] = $v;
        return ["__held__" => count($held), "type" => get_debug_type($v)];
    }
    return $v;
}

function back($v) {
    global $held;
    if (!is_array($v)) return $v;
    if (isset($v["__held__"])) return $held[$v["__held__"] - 1];
    return array_map(__NAMESPACE__ . "\\back", $v);
}

function load(string $path, string $text) {
    // The file itself when it is there and the same, so its own `include`s work.
    if (@file_get_contents($path) === $text) {
        (static function () use ($path) {
            foreach (array_keys(get_defined_vars()) as $n) unset($$n);
            ob_start();
            include func_get_arg(0);
            ob_end_flush();
        })($path);
    } else {
        eval("namespace; ?>" . $text);
    }
}

function where(\Throwable $e): string {
    global $start;
    if ($e->getFile() === $start["path"]) return $start["file"] . ":" . $e->getLine();
    foreach ($e->getTrace() as $t) {
        if (($t["file"] ?? "") === $start["path"]) return $start["file"] . ":" . $t["line"];
    }
    return $start["file"];
}

$loaded = false;
$broken = null;
while (($line = fgets($asked)) !== false) {
    try {
        if ($broken) throw $broken;
        if (!$loaded) {
            try {
                chdir(dirname($start["path"])) ;
            } catch (\Throwable $e) {}
            try {
                // At the top level, so that its variables are global.
                $loaded = true;
                if (@file_get_contents($start["path"]) === $start["text"]) {
                    include $start["path"];
                } else {
                    eval("?>" . $start["text"]);
                }
            } catch (\Throwable $e) {
                $broken = $e;
                throw $e;
            }
        }
        $args = json_decode($line, true, 512, JSON_THROW_ON_ERROR);
        $name = array_shift($args);
        if (str_contains($line, '"__held__"')) $args = back($args);
        if (!function_exists("\\$name")) throw new \BadFunctionCallException("there is no function '$name'");
        $answer = json_encode([plain(("\\$name")(...$args))],
            JSON_THROW_ON_ERROR | JSON_PRESERVE_ZERO_FRACTION | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
    } catch (\Throwable $e) {
        $answer = json_encode(["err" => get_class($e) . ": " . $e->getMessage(), "at" => where($e)],
            JSON_INVALID_UTF8_SUBSTITUTE | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
    }
    flush();
    fwrite($told, $answer . "\n");
}
