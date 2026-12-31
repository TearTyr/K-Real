//! Leaves stack-unwinding tables out of the release `kreal` on glibc Linux.
//!
//! A release build aborts on panic and carries no symbols, so the tables could
//! only turn `RUST_BACKTRACE=1` into a list of bare addresses. They cost 90 KB.
//! The panic message, with its file and line, does not need them. Debug builds,
//! tests and other systems keep them: musl's start-up code refers to them, and
//! linking for Android this way is untested.
//!
//! The linker must accept a small linker script, as GNU ld and lld do. For one
//! that does not (mold, wild), set `KREAL_UNWIND_TABLES=1`.

use std::{env, fs, path::Path};

const SCRIPT: &str = "SECTIONS
{
  /DISCARD/ : { *(.eh_frame) *(.gcc_except_table .gcc_except_table.*) }
}
INSERT AFTER .text;
";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=KREAL_UNWIND_TABLES");
    let var = |name: &str| env::var(name).unwrap_or_default();
    let glibc = var("CARGO_CFG_TARGET_OS") == "linux" && var("CARGO_CFG_TARGET_ENV") == "gnu";
    if !glibc || var("PROFILE") != "release" || var("KREAL_UNWIND_TABLES") == "1" {
        return;
    }
    let script = Path::new(&var("OUT_DIR")).join("no-unwind.ld");
    match fs::write(&script, SCRIPT) {
        // Without the script the build still works, only larger.
        Ok(()) => println!("cargo:rustc-link-arg-bins=-Wl,-T,{}", script.display()),
        Err(e) => println!("cargo:warning=unwind tables kept: {e}"),
    }
}
