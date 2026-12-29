use std::collections::HashMap;

use crate::error::KError;
use crate::regcode::{
    BundledModule, CallMeta, ConstVal, DebugSpan, FuncCode, ModelMeta, ParamMeta, Program,
    UpvalueDesc,
};
use crate::verify::verify_program;

pub const GEC_MAGIC: &[u8; 4] = b"KRL\x03";
const GEC_VERSION: u16 = 3;
/// Version 2 files have no module table but are otherwise the same.
const GEC_OLDEST_VERSION: u16 = 2;
const GEC_HEADER_BYTES: usize = 14;
const MAX_GEC_BYTES: usize = 16 * 1024 * 1024;
const MAX_TABLE_LEN: usize = 65_535;
const MAX_CODE_LEN: usize = 1_000_000;

pub fn is_gec_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && &bytes[..4] == GEC_MAGIC
}

#[rustfmt::skip]
const CRC32_NIBBLE: [u32; 16] = [
    0x0000_0000, 0x1db7_1064, 0x3b6e_20c8, 0x26d9_30ac,
    0x76dc_4190, 0x6b6b_51f4, 0x4db2_6158, 0x5005_713c,
    0xedb8_8320, 0xf00f_9344, 0xd6d6_a3e8, 0xcb61_b38c,
    0x9b64_c2b0, 0x86d3_d2d4, 0xa00a_e278, 0xbdbd_f21c,
];

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &b in bytes {
        let lo = (crc ^ u32::from(b)) & 0x0f;
        crc = CRC32_NIBBLE[lo as usize] ^ (crc >> 4);
        let hi = (crc ^ u32::from(b >> 4)) & 0x0f;
        crc = CRC32_NIBBLE[hi as usize] ^ (crc >> 4);
    }
    !crc
}

/// Encodes a verified `Program` into a versioned `.gec` binary with IEEE CRC32 checksum.
pub fn encode_gec(program: &Program) -> Result<Vec<u8>, KError> {
    verify_program(program)?;
    let mut payload = Vec::new();
    write_u16(
        &mut payload,
        u16_len(program.global_names.len(), "Global table")?,
    );
    for g in &program.global_names {
        write_str(&mut payload, g)?;
    }
    write_u32(&mut payload, program.consts.len() as u32);
    for c in &program.consts {
        match c {
            ConstVal::None => payload.push(0),
            ConstVal::Bool(b) => {
                payload.push(1);
                payload.push(u8::from(*b));
            }
            ConstVal::Int(n) => {
                payload.push(2);
                payload.extend_from_slice(&n.to_le_bytes());
            }
            ConstVal::Float(f) => {
                payload.push(3);
                payload.extend_from_slice(&f.to_le_bytes());
            }
            ConstVal::Text(s) => {
                payload.push(4);
                write_str(&mut payload, s)?;
            }
            ConstVal::Fn(fid) => {
                payload.push(5);
                write_u32(&mut payload, *fid);
            }
        }
    }
    write_u32(&mut payload, program.entry_func);
    write_u32(&mut payload, program.tests.len() as u32);
    for (name, fid) in &program.tests {
        write_str(&mut payload, name)?;
        write_u32(&mut payload, *fid);
    }
    write_u32(&mut payload, program.modules.len() as u32);
    for module in &program.modules {
        write_u32(&mut payload, module.entry);
        write_u16(&mut payload, u16_len(module.exports.len(), "Export table")?);
        for (name, slot) in &module.exports {
            write_str(&mut payload, name)?;
            write_u16(&mut payload, *slot);
        }
    }
    write_u32(&mut payload, program.funcs.len() as u32);
    for f in &program.funcs {
        write_str(&mut payload, &f.name)?;
        write_u16(&mut payload, u16_len(f.params.len(), "Param table")?);
        for p in &f.params {
            write_str(&mut payload, &p.name)?;
            payload.push(u8::from(p.has_default));
        }
        payload.push(f.max_regs);
        write_u16(&mut payload, f.ic_count);
        write_u16(&mut payload, u16_len(f.upvalues.len(), "Upvalue table")?);
        for uv in &f.upvalues {
            payload.push(u8::from(uv.is_local));
            payload.push(uv.index);
        }
        write_u32(&mut payload, f.code.len() as u32);
        for &word in f.code.iter() {
            write_u32(&mut payload, word);
        }
        write_u32(&mut payload, f.spans.len() as u32);
        for sp in &f.spans {
            write_u32(&mut payload, sp.line);
            write_u16(&mut payload, sp.col);
        }
        write_u32(&mut payload, f.call_metas.len() as u32);
        for cm in &f.call_metas {
            write_u16(&mut payload, u16_len(cm.arg_names.len(), "Call arg table")?);
            for arg in &cm.arg_names {
                match arg {
                    Some(name) => {
                        payload.push(1);
                        write_str(&mut payload, name)?;
                    }
                    None => payload.push(0),
                }
            }
        }
        write_u32(&mut payload, f.model_metas.len() as u32);
        for mm in &f.model_metas {
            write_str(&mut payload, &mm.name)?;
            write_u16(&mut payload, u16_len(mm.fields.len(), "Model field table")?);
            for (fname, def_reg) in &mm.fields {
                write_str(&mut payload, fname)?;
                match def_reg {
                    Some(r) => {
                        payload.push(1);
                        payload.push(*r);
                    }
                    None => payload.push(0),
                }
            }
            write_u16(
                &mut payload,
                u16_len(mm.methods.len(), "Model method table")?,
            );
            for (mname, fid) in &mm.methods {
                write_str(&mut payload, mname)?;
                write_u32(&mut payload, *fid);
            }
        }
    }

    if payload.len() > MAX_GEC_BYTES {
        return Err(KError::compile("Encoded .gec exceeds 16 MiB limit", 0, 0));
    }
    let checksum = crc32(&payload);
    let mut out = Vec::with_capacity(GEC_HEADER_BYTES + payload.len());
    out.extend_from_slice(GEC_MAGIC);
    write_u16(&mut out, GEC_VERSION);
    write_u32(&mut out, payload.len() as u32);
    write_u32(&mut out, checksum);
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Decodes, CRC-checks, and verifies a `.gec` bytecode binary before execution.
pub fn decode_gec(bytes: &[u8]) -> Result<Program, KError> {
    if bytes.len() < GEC_HEADER_BYTES || bytes.len() > MAX_GEC_BYTES + GEC_HEADER_BYTES {
        return Err(KError::io("Invalid .gec file size"));
    }
    if &bytes[..4] != GEC_MAGIC {
        return Err(KError::io("Invalid .gec magic header"));
    }
    let mut r = Reader {
        buf: &bytes[4..],
        pos: 0,
    };
    let ver = r.u16()?;
    if !(GEC_OLDEST_VERSION..=GEC_VERSION).contains(&ver) {
        return Err(KError::io(format!("Unsupported .gec version {ver}")));
    }
    let payload_len = r.u32()? as usize;
    let expected_crc = r.u32()?;
    if payload_len != r.buf.len() - r.pos {
        return Err(KError::io("Corrupted .gec payload length"));
    }
    let payload = &r.buf[r.pos..];
    if crc32(payload) != expected_crc {
        return Err(KError::io("Corrupted .gec checksum mismatch"));
    }
    let mut pr = Reader {
        buf: payload,
        pos: 0,
    };

    let global_count = pr.u16()? as usize;
    if global_count > MAX_TABLE_LEN {
        return Err(KError::io("Invalid .gec global table size"));
    }
    let mut program = Program {
        consts: Vec::new(),
        const_index: Default::default(),
        global_names: Vec::with_capacity(global_count),
        global_index: HashMap::with_capacity(global_count),
        funcs: Vec::new(),
        tests: Vec::new(),
        provided: Vec::new(),
        entry_func: 0,
        modules: Vec::new(),
    };
    for idx in 0..global_count {
        let name = pr.str()?;
        program.global_index.insert(name.clone(), idx as u16);
        program.global_names.push(name);
    }

    let const_count = pr.u32()? as usize;
    if const_count > MAX_TABLE_LEN {
        return Err(KError::io("Invalid .gec constant pool size"));
    }
    for _ in 0..const_count {
        let tag = pr.u8()?;
        let val = match tag {
            0 => ConstVal::None,
            1 => ConstVal::Bool(pr.u8()? != 0),
            2 => ConstVal::Int(pr.i64()?),
            3 => ConstVal::Float(pr.f64()?),
            4 => ConstVal::Text(pr.str()?),
            5 => ConstVal::Fn(pr.u32()?),
            _ => return Err(KError::io("Invalid .gec constant tag")),
        };
        program.consts.push(val);
    }

    program.entry_func = pr.u32()?;
    let test_count = pr.u32()? as usize;
    if test_count > MAX_TABLE_LEN {
        return Err(KError::io("Invalid .gec test table size"));
    }
    for _ in 0..test_count {
        let tname = pr.str()?;
        let tfid = pr.u32()?;
        program.tests.push((tname, tfid));
    }

    let module_count = if ver >= 3 { pr.u32()? as usize } else { 0 };
    if module_count > MAX_TABLE_LEN {
        return Err(KError::io("Invalid .gec module table size"));
    }
    for _ in 0..module_count {
        let entry = pr.u32()?;
        let count = pr.u16()? as usize;
        let mut exports = Vec::new();
        for _ in 0..count {
            exports.push((pr.str()?, pr.u16()?));
        }
        program.modules.push(BundledModule { entry, exports });
    }

    let func_count = pr.u32()? as usize;
    if func_count > MAX_TABLE_LEN {
        return Err(KError::io("Invalid .gec function table size"));
    }
    for _ in 0..func_count {
        let name = pr.str()?;
        let param_count = pr.u16()? as usize;
        if param_count > MAX_TABLE_LEN {
            return Err(KError::io("Invalid .gec param table size"));
        }
        let mut params = Vec::with_capacity(param_count);
        for _ in 0..param_count {
            params.push(ParamMeta {
                name: pr.str()?,
                has_default: pr.u8()? != 0,
            });
        }
        let max_regs = pr.u8()?;
        let ic_count = pr.u16()?;
        let uv_count = pr.u16()? as usize;
        if uv_count > MAX_TABLE_LEN {
            return Err(KError::io("Invalid .gec upvalue table size"));
        }
        let mut upvalues = Vec::with_capacity(uv_count);
        for _ in 0..uv_count {
            upvalues.push(UpvalueDesc {
                is_local: pr.u8()? != 0,
                index: pr.u8()?,
            });
        }
        let code_len = pr.u32()? as usize;
        if code_len > MAX_CODE_LEN {
            return Err(KError::io("Invalid .gec code size"));
        }
        let mut code = Vec::with_capacity(code_len);
        for _ in 0..code_len {
            code.push(pr.u32()?);
        }
        let span_len = pr.u32()? as usize;
        if span_len > MAX_CODE_LEN {
            return Err(KError::io("Invalid .gec debug span table size"));
        }
        let mut spans = Vec::with_capacity(span_len);
        for _ in 0..span_len {
            spans.push(DebugSpan {
                line: pr.u32()?,
                col: pr.u16()?,
            });
        }
        let call_len = pr.u32()? as usize;
        if call_len > MAX_TABLE_LEN {
            return Err(KError::io("Invalid .gec call metadata size"));
        }
        let mut call_metas = Vec::with_capacity(call_len);
        for _ in 0..call_len {
            let argc = pr.u16()? as usize;
            if argc > 255 {
                return Err(KError::io("Invalid .gec arg count"));
            }
            let mut arg_names = Vec::with_capacity(argc);
            for _ in 0..argc {
                if pr.u8()? == 1 {
                    arg_names.push(Some(pr.str()?));
                } else {
                    arg_names.push(None);
                }
            }
            call_metas.push(CallMeta { arg_names });
        }
        let model_len = pr.u32()? as usize;
        if model_len > MAX_TABLE_LEN {
            return Err(KError::io("Invalid .gec model metadata size"));
        }
        let mut model_metas = Vec::with_capacity(model_len);
        for _ in 0..model_len {
            let mname = pr.str()?;
            let flen = pr.u16()? as usize;
            if flen > MAX_TABLE_LEN {
                return Err(KError::io("Invalid .gec model field count"));
            }
            let mut fields = Vec::with_capacity(flen);
            for _ in 0..flen {
                let fname = pr.str()?;
                let def = if pr.u8()? == 1 { Some(pr.u8()?) } else { None };
                fields.push((fname, def));
            }
            let mlen = pr.u16()? as usize;
            if mlen > MAX_TABLE_LEN {
                return Err(KError::io("Invalid .gec model method count"));
            }
            let mut methods = Vec::with_capacity(mlen);
            for _ in 0..mlen {
                methods.push((pr.str()?, pr.u32()?));
            }
            model_metas.push(ModelMeta {
                name: mname,
                fields,
                methods,
            });
        }
        program.funcs.push(FuncCode {
            name,
            params,
            max_regs,
            ic_count,
            upvalues,
            code: code.into(),
            spans,
            call_metas,
            model_metas,
        });
    }
    if pr.pos != pr.buf.len() {
        return Err(KError::io("Unexpected trailing bytes in .gec file"));
    }
    verify_program(&program)?;
    Ok(program)
}

fn u16_len(n: usize, what: &str) -> Result<u16, KError> {
    u16::try_from(n).map_err(|_| KError::compile(format!("{what} exceeds 65535 entries"), 0, 0))
}

fn write_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn write_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn write_str(out: &mut Vec<u8>, s: &str) -> Result<(), KError> {
    let len = u32::try_from(s.len())
        .map_err(|_| KError::compile("String too long for .gec encoding", 0, 0))?;
    write_u32(out, len);
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], KError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| KError::io("Truncated .gec data"))?;
        if end > self.buf.len() {
            return Err(KError::io("Truncated .gec data"));
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, KError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, KError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, KError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i64(&mut self) -> Result<i64, KError> {
        let b = self.take(8)?;
        Ok(i64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn f64(&mut self) -> Result<f64, KError> {
        let b = self.take(8)?;
        Ok(f64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn str(&mut self) -> Result<String, KError> {
        let len = self.u32()? as usize;
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes)
            .map(ToString::to_string)
            .map_err(|_| KError::io("Invalid UTF-8 string in .gec file"))
    }
}
