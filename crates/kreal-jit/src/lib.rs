//! Isolated W^X executable-memory shim keeping core `kreal` `#![forbid(unsafe_code)]`.

#[cfg(any(target_os = "linux", target_os = "android"))]
mod unix {
    const PROT_READ: i32 = 1;
    const PROT_WRITE: i32 = 2;
    const PROT_EXEC: i32 = 4;
    const MAP_PRIVATE: i32 = 2;
    const MAP_ANONYMOUS: i32 = 0x20;
    const PAGE_ALIGN: usize = 65_536;

    unsafe extern "C" {
        fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut u8;
        fn mprotect(addr: *mut u8, len: usize, prot: i32) -> i32;
        fn munmap(addr: *mut u8, len: usize) -> i32;
    }

    /// Two integers come back in `rax:rdx` or `x0:x1`.
    #[repr(C)]
    struct Checked {
        value: i64,
        trapped: i64,
    }

    pub struct JitCode {
        ptr: *mut u8,
        len: usize,
    }

    impl JitCode {
        pub fn compile_bytes(bytes: &[u8]) -> Result<Self, String> {
            if bytes.is_empty() {
                return Err("Cannot map empty machine code".to_string());
            }
            let len = bytes.len().next_multiple_of(PAGE_ALIGN);
            // SAFETY: Anonymous private RW mapping with non-zero page-aligned size.
            let ptr = unsafe {
                mmap(
                    std::ptr::null_mut(),
                    len,
                    PROT_READ | PROT_WRITE,
                    MAP_PRIVATE | MAP_ANONYMOUS,
                    -1,
                    0,
                )
            };
            if ptr.is_null() || ptr as usize == usize::MAX {
                return Err("mmap(RW) failed".to_string());
            }
            // SAFETY: `bytes.len() <= len` and `ptr` is freshly mapped writable memory.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
            }
            // SAFETY: Transition mapping strictly from RW to RX (W^X).
            let rc = unsafe { mprotect(ptr, len, PROT_READ | PROT_EXEC) };
            if rc != 0 {
                unsafe {
                    munmap(ptr, len);
                }
                return Err("mprotect(RX) failed".to_string());
            }
            #[cfg(target_arch = "aarch64")]
            unsafe {
                flush_icache(ptr, bytes.len());
            }
            Ok(Self { ptr, len })
        }

        /// # Safety
        /// The code must come from `emit_x64_checked` or `emit_arm64_checked`
        /// for the running architecture.
        pub unsafe fn call_checked(&self, a: i64, depth: i64) -> (i64, bool) {
            let f: extern "C" fn(i64, i64) -> Checked = unsafe { std::mem::transmute(self.ptr) };
            let out = f(a, depth);
            (out.value, out.trapped != 0)
        }

        /// # Safety
        /// Caller guarantees mapped code follows the platform C ABI for `fn() -> i64`.
        pub unsafe fn call0(&self) -> i64 {
            let f: extern "C" fn() -> i64 = unsafe { std::mem::transmute(self.ptr) };
            f()
        }

        /// # Safety
        /// Caller guarantees mapped code follows the platform C ABI for `fn(i64) -> i64`.
        pub unsafe fn call1(&self, a: i64) -> i64 {
            let f: extern "C" fn(i64) -> i64 = unsafe { std::mem::transmute(self.ptr) };
            f(a)
        }

        /// # Safety
        /// Caller guarantees mapped code follows the platform C ABI for `fn(i64, i64) -> i64`.
        pub unsafe fn call2(&self, a: i64, b: i64) -> i64 {
            let f: extern "C" fn(i64, i64) -> i64 = unsafe { std::mem::transmute(self.ptr) };
            f(a, b)
        }
    }

    impl Drop for JitCode {
        fn drop(&mut self) {
            // SAFETY: `self.ptr` and `self.len` were returned by `mmap`.
            unsafe {
                munmap(self.ptr, self.len);
            }
        }
    }

    #[cfg(target_arch = "aarch64")]
    unsafe fn flush_icache(start: *const u8, len: usize) {
        let ctr: u64;
        unsafe {
            std::arch::asm!("mrs {0}, ctr_el0", out(reg) ctr, options(nomem, nostack));
        }
        let dline = 4usize << ((ctr >> 16) & 0xf);
        let iline = 4usize << (ctr & 0xf);
        let begin = start as usize;
        let end = begin.saturating_add(len);
        let mut addr = begin & !(dline - 1);
        while addr < end {
            unsafe {
                std::arch::asm!("dc cvau, {0}", in(reg) addr, options(nostack));
            }
            addr += dline;
        }
        unsafe {
            std::arch::asm!("dsb ish", options(nostack));
        }
        let mut addr = begin & !(iline - 1);
        while addr < end {
            unsafe {
                std::arch::asm!("ic ivau, {0}", in(reg) addr, options(nostack));
            }
            addr += iline;
        }
        unsafe {
            std::arch::asm!("dsb ish", "isb", options(nostack));
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub use unix::JitCode;

#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub mod native;
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod ranges;

#[cfg(all(
    test,
    any(target_os = "linux", target_os = "android"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod tests {
    use super::JitCode;
    use kreal::lir::lower_to_lir;
    use kreal::ssa::{lower_func, optimize, verify_ssa};

    fn compile_jit(src: &str, name: &str) -> JitCode {
        let prog = kreal::compile_source(src).expect("compile");
        let fc = prog.funcs.iter().find(|f| f.name == name).expect("fn");
        let mut ssa = lower_func(fc, &prog);
        let _ = optimize(&mut ssa);
        verify_ssa(&ssa).expect("verify ssa");
        let lir = lower_to_lir(&ssa);
        #[cfg(target_arch = "x86_64")]
        let bytes = kreal::emit_x64::emit_x64_func(&lir).expect("emit x64");
        #[cfg(target_arch = "aarch64")]
        let bytes = kreal::emit_arm64::emit_arm64_func(&lir).expect("emit arm64");
        JitCode::compile_bytes(&bytes).expect("jit map")
    }

    #[test]
    fn jit_matches_vm_on_arithmetic_branches_and_loops() {
        let src = r#"
when add_check(a, b):
    return (a + b) * 2
end
when sum_to(n):
    i = 0
    s = 0
    while i < n:
        s += i
        i += 1
    end
    return s
end
when neg_x(x):
    return -x
end
when exact_div(a, b):
    return a / b
end
when rem_x(a, b):
    return a % b
end
when branch_max(a, b):
    if a > b:
        return a
    end
    return b
end
when const_exit():
    return 42
end
when fib(n):
    if n < 2:
        return n
    end
    return fib(n - 1) + fib(n - 2)
end
"#;
        unsafe {
            assert_eq!(compile_jit(src, "add_check").call2(2, 3), 10);
            assert_eq!(compile_jit(src, "add_check").call2(-10, 4), -12);
            assert_eq!(compile_jit(src, "sum_to").call1(10), 45);
            assert_eq!(compile_jit(src, "sum_to").call1(100), 4950);
            assert_eq!(compile_jit(src, "neg_x").call1(7), -7);
            assert_eq!(compile_jit(src, "neg_x").call1(-13), 13);
            assert_eq!(compile_jit(src, "exact_div").call2(20, 4), 5);
            assert_eq!(compile_jit(src, "exact_div").call2(-20, 5), -4);
            assert_eq!(compile_jit(src, "rem_x").call2(-7, 3), -1);
            assert_eq!(compile_jit(src, "rem_x").call2(17, 5), 2);
            assert_eq!(compile_jit(src, "branch_max").call2(3, 9), 9);
            assert_eq!(compile_jit(src, "branch_max").call2(12, 4), 12);
            assert_eq!(compile_jit(src, "const_exit").call0(), 42);
            let fib = compile_jit(src, "fib");
            assert_eq!(fib.call1(0), 0);
            assert_eq!(fib.call1(1), 1);
            assert_eq!(fib.call1(10), 55);
            assert_eq!(fib.call1(28), 317_811);
        }
    }
}
