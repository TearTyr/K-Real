use crate::error::KError;

const ELF_LOAD_BASE: u64 = 0x0040_0000;
const ELF_HDR_SIZE: usize = 64;
const PHDR_SIZE: usize = 56;
const CODE_OFF: usize = ELF_HDR_SIZE + PHDR_SIZE;
const PAGE_ALIGN: u64 = 0x10000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfArch {
    Arm64,
    X86_64,
}

/// Wraps a zero-argument native function body into a standalone W^X (`PF_R | PF_X`) ELF64 binary.
/// `_start` calls the function and exits with its low 8-bit return value via direct syscall.
pub fn wrap_elf64_exit(arch: ElfArch, func_code: &[u8]) -> Result<Vec<u8>, KError> {
    if func_code.is_empty() {
        return Err(KError::compile("Cannot wrap empty machine code", 0, 0));
    }
    let (e_machine, stub): (u16, &[u8]) = match arch {
        ElfArch::Arm64 => {
            if func_code.len() % 4 != 0 {
                return Err(KError::compile("ARM64 code must be 4-byte aligned", 0, 0));
            }
            // BL +3 ; MOVZ X8, #93 (SYS_exit) ; SVC #0
            (
                183,
                &[
                    0x03, 0x00, 0x00, 0x94, 0xa8, 0x0b, 0x80, 0xd2, 0x01, 0x00, 0x00, 0xd4,
                ],
            )
        }
        ElfArch::X86_64 => {
            // CALL +10 ; MOV rdi, rax ; MOV eax, 60 (SYS_exit) ; SYSCALL
            (
                62,
                &[
                    0xe8, 0x0a, 0x00, 0x00, 0x00, 0x48, 0x89, 0xc7, 0xb8, 0x3c, 0x00, 0x00, 0x00,
                    0x0f, 0x05,
                ],
            )
        }
    };

    let total_len = CODE_OFF
        .checked_add(stub.len())
        .and_then(|n| n.checked_add(func_code.len()))
        .ok_or_else(|| KError::compile("ELF64 binary size overflow", 0, 0))?;
    let entry_vaddr = ELF_LOAD_BASE + CODE_OFF as u64;

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&e_machine.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&entry_vaddr.to_le_bytes());
    out.extend_from_slice(&(ELF_HDR_SIZE as u64).to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(ELF_HDR_SIZE as u16).to_le_bytes());
    out.extend_from_slice(&(PHDR_SIZE as u16).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&5u32.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&ELF_LOAD_BASE.to_le_bytes());
    out.extend_from_slice(&ELF_LOAD_BASE.to_le_bytes());
    out.extend_from_slice(&(total_len as u64).to_le_bytes());
    out.extend_from_slice(&(total_len as u64).to_le_bytes());
    out.extend_from_slice(&PAGE_ALIGN.to_le_bytes());

    out.extend_from_slice(stub);
    out.extend_from_slice(func_code);
    Ok(out)
}
