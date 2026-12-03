#![forbid(unsafe_code)]
//! Cranelift SSA compiler lowering Emacs Lisp bytecode into native ARM64 / x86_64 code (`C16`).
//!
//! Operates completely in pure safe Rust (`#![forbid(unsafe_code)]`):
//! - Tier 1: emits relocation-free native machine code bytes for `MAP_JIT` / RW->RX execution,
//!   inlining unboxed 62-bit fixnum arithmetic, tag checks, car/cdr, local stack ops, branches,
//!   and direct self-recursion checks while spilling live VM stack slots around GC safepoints and
//!   propagating `NonLocalExit` cleanly via `ctx.unwind_pending`.
//! - Tier 2: wraps the identical relocation-free compiled code in a native Mach-O / ELF / COFF
//!   relocatable `.o` object file via `object::write::Object`.

use std::collections::{BTreeSet, HashMap, VecDeque};

use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{
    self, AbiParam, Block, Function, InstBuilder, MemFlags, StackSlotData, StackSlotKind, Value,
    types,
};
use cranelift_codegen::isa::CallConv;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_codegen::Context;
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use object::write::{Object, Symbol, SymbolSection};
use object::{Architecture, BinaryFormat, Endianness, SectionKind, SymbolFlags, SymbolKind, SymbolScope};

use super::runtime::{
    ARITH_OP_DIFF, ARITH_OP_MAX, ARITH_OP_MIN, ARITH_OP_MULT, ARITH_OP_PLUS, ARITH_OP_QUO,
    ARITH_OP_REM, BUF_OP0_BOBP, BUF_OP0_BOLP, BUF_OP0_CURRENT_BUFFER, BUF_OP0_CURRENT_COLUMN,
    BUF_OP0_EOBP, BUF_OP0_EOLP, BUF_OP0_FOLLOWING_CHAR, BUF_OP0_POINT, BUF_OP0_POINT_MAX,
    BUF_OP0_POINT_MIN, BUF_OP0_PRECEDING_CHAR, BUF_OP1_CHAR_AFTER, BUF_OP1_GOTO_CHAR,
    BUF_OP1_INDENT_TO, BUF_OP1_SET_BUFFER, CMP_OP_EQ_NUM, CMP_OP_GE, CMP_OP_GT, CMP_OP_LE,
    CMP_OP_LT, CTX_OFF_DEPTH_LEFT, CTX_OFF_EPOCH_PTR, CTX_OFF_EXPECTED_EPOCH, CTX_OFF_HELPERS,
    CTX_OFF_QT_VAL, CTX_OFF_QUIT_COUNTER, CTX_OFF_SELF_ENTRY, CTX_OFF_SELF_SYM, CTX_OFF_SP_SLOTS,
    CTX_OFF_UNWIND_PENDING, CTX_OFF_VECTORP, H_AREF, H_ARITH_BIN, H_ARITH_UN, H_ASET,
    H_BUFFER_OP0, H_BUFFER_OP1, H_CALL_N, H_CALL_SELF, H_CAR_SLOW, H_CDR_SLOW, H_CMP_SLOW,
    H_CONCAT_N, H_CONS, H_EQ_SLOW, H_EQUAL, H_FSET_FN, H_GET_PROP, H_INSERT_N, H_LENGTH, H_LIST_N,
    H_MEMQ, H_NTH, H_SAFEPOINT, H_SET_FN, H_SUBSTRING, H_SYMBOL_FUNCTION, H_SYMBOL_VALUE, H_UNBIND,
    H_VARBIND, H_VARREF, H_VARSET, UNARY_OP_ADD1, UNARY_OP_NEGATE, UNARY_OP_SUB1,
};

const FIXNUM_MASK: i64 = 3;
const FIXNUM_TAG: i64 = 2;
const CONS_TAG: i64 = 3;
const STRING_TAG: i64 = 4;
const VECTORLIKE_TAG: i64 = 5;
const TAG_MASK: i64 = 7;

#[derive(Clone, Copy, Debug)]
enum BcOp {
    StackRef(usize),
    VarRef(usize),
    VarSet(usize),
    VarBind(usize),
    Call(usize),
    Unbind(usize),
    Nth,
    Consp,
    Stringp,
    Listp,
    Eq,
    Memq,
    Not,
    Car,
    Cdr,
    Cons,
    ListN(usize),
    Length,
    Aref,
    Aset,
    SymbolValue,
    SymbolFunction,
    Set,
    Fset,
    Get,
    Substring,
    ConcatN(usize),
    Sub1,
    Add1,
    Eqlsign,
    Gtr,
    Lss,
    Leq,
    Geq,
    Diff,
    Negate,
    Plus,
    Max,
    Min,
    Mult,
    Quo,
    Rem,
    BufOp0(u64),
    BufOp1(u64),
    InsertN(usize),
    Constant(usize),
    Goto(usize),
    GotoIfNil(usize),
    GotoIfNonNil(usize),
    GotoIfNilElsePop(usize),
    GotoIfNonNilElsePop(usize),
    Return,
    Discard,
    Dup,
    Equal,
    CarSafe,
    CdrSafe,
    StackSet(usize),
    DiscardN { count: usize, preserve_tos: bool },
}

impl BcOp {
    fn stack_effect(self) -> Result<(isize, Option<(usize, isize)>), &'static str> {
        let out = match self {
            BcOp::StackRef(_) => (1, None),
            BcOp::VarRef(_) => (1, None),
            BcOp::VarSet(_) => (-1, None),
            BcOp::VarBind(_) => (-1, None),
            BcOp::Call(n) => (-(n as isize), None),
            BcOp::Unbind(_) => (0, None),
            BcOp::Nth => (-1, None),
            BcOp::Consp | BcOp::Stringp | BcOp::Listp | BcOp::Not => (0, None),
            BcOp::Eq | BcOp::Memq => (-1, None),
            BcOp::Car | BcOp::Cdr | BcOp::CarSafe | BcOp::CdrSafe => (0, None),
            BcOp::Cons => (-1, None),
            BcOp::ListN(n) => (1 - n as isize, None),
            BcOp::Length => (0, None),
            BcOp::Aref => (-1, None),
            BcOp::Aset => (-2, None),
            BcOp::SymbolValue | BcOp::SymbolFunction => (0, None),
            BcOp::Set | BcOp::Fset | BcOp::Get => (-1, None),
            BcOp::Substring => (-2, None),
            BcOp::ConcatN(n) => (1 - n as isize, None),
            BcOp::Sub1 | BcOp::Add1 | BcOp::Negate => (0, None),
            BcOp::Eqlsign
            | BcOp::Gtr
            | BcOp::Lss
            | BcOp::Leq
            | BcOp::Geq
            | BcOp::Diff
            | BcOp::Plus
            | BcOp::Max
            | BcOp::Min
            | BcOp::Mult
            | BcOp::Quo
            | BcOp::Rem => (-1, None),
            BcOp::BufOp0(_) => (1, None),
            BcOp::BufOp1(_) => (0, None),
            BcOp::InsertN(n) => (1 - n as isize, None),
            BcOp::Constant(_) => (1, None),
            BcOp::Goto(t) => return Ok((0, Some((t, 0)))),
            BcOp::GotoIfNil(t) | BcOp::GotoIfNonNil(t) => (-1, Some((t, -1))),
            BcOp::GotoIfNilElsePop(t) | BcOp::GotoIfNonNilElsePop(t) => (-1, Some((t, 0))),
            BcOp::Return => (-1, None),
            BcOp::Discard => (-1, None),
            BcOp::Dup => (1, None),
            BcOp::Equal => (-1, None),
            BcOp::StackSet(_) => (-1, None),
            BcOp::DiscardN { count, .. } => (-(count as isize), None),
        };
        Ok(out)
    }

    fn pops_count(self) -> usize {
        match self {
            BcOp::VarSet(_) | BcOp::VarBind(_) => 1,
            BcOp::Call(n) => n + 1,
            BcOp::Nth
            | BcOp::Eq
            | BcOp::Memq
            | BcOp::Cons
            | BcOp::Aref
            | BcOp::Set
            | BcOp::Fset
            | BcOp::Get
            | BcOp::Eqlsign
            | BcOp::Gtr
            | BcOp::Lss
            | BcOp::Leq
            | BcOp::Geq
            | BcOp::Diff
            | BcOp::Plus
            | BcOp::Max
            | BcOp::Min
            | BcOp::Mult
            | BcOp::Quo
            | BcOp::Rem
            | BcOp::Equal => 2,
            BcOp::Consp
            | BcOp::Stringp
            | BcOp::Listp
            | BcOp::Not
            | BcOp::Car
            | BcOp::Cdr
            | BcOp::CarSafe
            | BcOp::CdrSafe
            | BcOp::Length
            | BcOp::SymbolValue
            | BcOp::SymbolFunction
            | BcOp::Sub1
            | BcOp::Add1
            | BcOp::Negate
            | BcOp::BufOp1(_)
            | BcOp::GotoIfNil(_)
            | BcOp::GotoIfNonNil(_)
            | BcOp::GotoIfNilElsePop(_)
            | BcOp::GotoIfNonNilElsePop(_)
            | BcOp::Return
            | BcOp::Discard
            | BcOp::Dup => 1,
            BcOp::Aset | BcOp::Substring => 3,
            BcOp::ListN(n) | BcOp::ConcatN(n) | BcOp::InsertN(n) => n,
            BcOp::StackRef(idx) => idx + 1,
            BcOp::StackSet(off) => off + 1,
            BcOp::DiscardN { count, preserve_tos } => {
                if preserve_tos { count + 1 } else { count }
            }
            BcOp::VarRef(_)
            | BcOp::Unbind(_)
            | BcOp::BufOp0(_)
            | BcOp::Constant(_)
            | BcOp::Goto(_) => 0,
        }
    }
}

#[derive(Clone, Debug)]
struct DecodedInsn {
    pc: usize,
    next_pc: usize,
    op: BcOp,
}

#[derive(Debug)]
struct VerifiedBytecode {
    insns: Vec<DecodedInsn>,
    pc_to_idx: HashMap<usize, usize>,
    entry_depths: Vec<Option<usize>>,
    block_leaders: BTreeSet<usize>,
    max_depth: usize,
}

fn decode_u8(code: &[u8], pc: &mut usize) -> Result<usize, String> {
    if *pc >= code.len() {
        return Err("bytecode truncated (u8)".into());
    }
    let v = usize::from(code[*pc]);
    *pc += 1;
    Ok(v)
}

fn decode_u16(code: &[u8], pc: &mut usize) -> Result<usize, String> {
    if *pc + 1 >= code.len() {
        return Err("bytecode truncated (u16)".into());
    }
    let lo = usize::from(code[*pc]);
    let hi = usize::from(code[*pc + 1]);
    *pc += 2;
    Ok(lo | (hi << 8))
}

fn decode_and_verify(
    code: &[u8],
    const_len: usize,
    nargs: usize,
    max_stack: usize,
) -> Result<VerifiedBytecode, String> {
    if code.is_empty() {
        return Err("empty bytecode".into());
    }
    let mut insns = Vec::with_capacity(code.len());
    let mut pc_to_idx = HashMap::new();
    let mut pc = 0usize;

    while pc < code.len() {
        let start_pc = pc;
        let b = decode_u8(code, &mut pc)?;
        let op = match b {
            1..=5 => BcOp::StackRef(b),
            6 => BcOp::StackRef(decode_u8(code, &mut pc)?),
            7 => BcOp::StackRef(decode_u16(code, &mut pc)?),
            0o010..=0o015 => BcOp::VarRef(b - 0o010),
            0o016 => BcOp::VarRef(decode_u8(code, &mut pc)?),
            0o017 => BcOp::VarRef(decode_u16(code, &mut pc)?),
            0o020..=0o025 => BcOp::VarSet(b - 0o020),
            0o026 => BcOp::VarSet(decode_u8(code, &mut pc)?),
            0o027 => BcOp::VarSet(decode_u16(code, &mut pc)?),
            0o030..=0o035 => BcOp::VarBind(b - 0o030),
            0o036 => BcOp::VarBind(decode_u8(code, &mut pc)?),
            0o037 => BcOp::VarBind(decode_u16(code, &mut pc)?),
            0o040..=0o045 => BcOp::Call(b - 0o040),
            0o046 => BcOp::Call(decode_u8(code, &mut pc)?),
            0o047 => BcOp::Call(decode_u16(code, &mut pc)?),
            0o050..=0o055 => BcOp::Unbind(b - 0o050),
            0o056 => BcOp::Unbind(decode_u8(code, &mut pc)?),
            0o057 => BcOp::Unbind(decode_u16(code, &mut pc)?),
            0o070 => BcOp::Nth,
            0o072 => BcOp::Consp,
            0o073 => BcOp::Stringp,
            0o074 => BcOp::Listp,
            0o075 => BcOp::Eq,
            0o076 => BcOp::Memq,
            0o077 => BcOp::Not,
            0o100 => BcOp::Car,
            0o101 => BcOp::Cdr,
            0o102 => BcOp::Cons,
            0o103 => BcOp::ListN(1),
            0o104 => BcOp::ListN(2),
            0o105 => BcOp::ListN(3),
            0o106 => BcOp::ListN(4),
            0o107 => BcOp::Length,
            0o110 => BcOp::Aref,
            0o111 => BcOp::Aset,
            0o112 => BcOp::SymbolValue,
            0o113 => BcOp::SymbolFunction,
            0o114 => BcOp::Set,
            0o115 => BcOp::Fset,
            0o116 => BcOp::Get,
            0o117 => BcOp::Substring,
            0o120 => BcOp::ConcatN(2),
            0o121 => BcOp::ConcatN(3),
            0o122 => BcOp::ConcatN(4),
            0o123 => BcOp::Sub1,
            0o124 => BcOp::Add1,
            0o125 => BcOp::Eqlsign,
            0o126 => BcOp::Gtr,
            0o127 => BcOp::Lss,
            0o130 => BcOp::Leq,
            0o131 => BcOp::Geq,
            0o132 => BcOp::Diff,
            0o133 => BcOp::Negate,
            0o134 => BcOp::Plus,
            0o135 => BcOp::Max,
            0o136 => BcOp::Min,
            0o137 => BcOp::Mult,
            0o140 => BcOp::BufOp0(BUF_OP0_POINT),
            0o142 => BcOp::BufOp1(BUF_OP1_GOTO_CHAR),
            0o143 => BcOp::InsertN(1),
            0o144 => BcOp::BufOp0(BUF_OP0_POINT_MAX),
            0o145 => BcOp::BufOp0(BUF_OP0_POINT_MIN),
            0o146 => BcOp::BufOp1(BUF_OP1_CHAR_AFTER),
            0o147 => BcOp::BufOp0(BUF_OP0_FOLLOWING_CHAR),
            0o150 => BcOp::BufOp0(BUF_OP0_PRECEDING_CHAR),
            0o151 => BcOp::BufOp0(BUF_OP0_CURRENT_COLUMN),
            0o152 => BcOp::BufOp1(BUF_OP1_INDENT_TO),
            0o154 => BcOp::BufOp0(BUF_OP0_EOLP),
            0o155 => BcOp::BufOp0(BUF_OP0_EOBP),
            0o156 => BcOp::BufOp0(BUF_OP0_BOLP),
            0o157 => BcOp::BufOp0(BUF_OP0_BOBP),
            0o160 => BcOp::BufOp0(BUF_OP0_CURRENT_BUFFER),
            0o161 => BcOp::BufOp1(BUF_OP1_SET_BUFFER),
            0o201 => BcOp::Constant(decode_u16(code, &mut pc)?),
            0o202 => BcOp::Goto(decode_u16(code, &mut pc)?),
            0o203 => BcOp::GotoIfNil(decode_u16(code, &mut pc)?),
            0o204 => BcOp::GotoIfNonNil(decode_u16(code, &mut pc)?),
            0o205 => BcOp::GotoIfNilElsePop(decode_u16(code, &mut pc)?),
            0o206 => BcOp::GotoIfNonNilElsePop(decode_u16(code, &mut pc)?),
            0o207 => BcOp::Return,
            0o210 => BcOp::Discard,
            0o211 => BcOp::Dup,
            0o232 => BcOp::Equal,
            0o240 => BcOp::Set,  // handled separately if Bsetcar? keep 0o240 bailout if Bsetcar needed!
            0o242 => BcOp::CarSafe,
            0o243 => BcOp::CdrSafe,
            0o245 => BcOp::Quo,
            0o246 => BcOp::Rem,
            0o257 => {
                let n = decode_u8(code, &mut pc)?;
                if n == 0 {
                    return Err("BlistN 0 unsupported".into());
                }
                BcOp::ListN(n)
            }
            0o260 => {
                let n = decode_u8(code, &mut pc)?;
                if n == 0 {
                    return Err("BconcatN 0 unsupported".into());
                }
                BcOp::ConcatN(n)
            }
            0o261 => {
                let n = decode_u8(code, &mut pc)?;
                if n == 0 {
                    return Err("BinsertN 0 unsupported".into());
                }
                BcOp::InsertN(n)
            }
            0o262 => BcOp::StackSet(decode_u8(code, &mut pc)?),
            0o263 => BcOp::StackSet(decode_u16(code, &mut pc)?),
            0o266 => {
                let raw = decode_u8(code, &mut pc)?;
                BcOp::DiscardN {
                    count: raw & 0x7f,
                    preserve_tos: (raw & 0x80) != 0,
                }
            }
            0o300..=0o377 => BcOp::Constant(b - 0o300),
            other => return Err(format!("unsupported bytecode opcode 0o{other:o}")),
        };
        if matches!(b, 0o240) {
            return Err("Bsetcar uses bytecode slow path".into());
        }
        match op {
            BcOp::VarRef(idx) | BcOp::VarSet(idx) | BcOp::VarBind(idx) | BcOp::Constant(idx) => {
                if idx >= const_len {
                    return Err(format!("constant index {idx} out of range ({const_len})"));
                }
            }
            _ => {}
        }
        pc_to_idx.insert(start_pc, insns.len());
        insns.push(DecodedInsn {
            pc: start_pc,
            next_pc: pc,
            op,
        });
    }

    let mut entry_depths: Vec<Option<usize>> = vec![None; insns.len()];
    let mut block_leaders = BTreeSet::new();
    block_leaders.insert(0usize);
    let mut queue = VecDeque::new();

    if nargs > max_stack {
        return Err("nargs exceeds max_stack".into());
    }
    entry_depths[0] = Some(nargs);
    queue.push_back(0usize);
    let mut observed_max = nargs;

    while let Some(idx) = queue.pop_front() {
        let cur_depth = entry_depths[idx].unwrap();
        observed_max = observed_max.max(cur_depth);
        let insn = &insns[idx];
        let need_pop = insn.op.pops_count();
        if cur_depth < need_pop {
            return Err(format!("stack underflow at pc {}", insn.pc));
        }

        let (fall_delta, branch) = insn.op.stack_effect().map_err(|e| e.to_string())?;
        if let Some((target_pc, bdelta)) = branch {
            let Some(&t_idx) = pc_to_idx.get(&target_pc) else {
                return Err(format!("invalid branch target pc {target_pc}"));
            };
            let b_depth = (cur_depth as isize + bdelta) as usize;
            observed_max = observed_max.max(b_depth);
            if b_depth > max_stack {
                return Err("stack depth exceeds max_stack".into());
            }
            block_leaders.insert(t_idx);
            match entry_depths[t_idx] {
                Some(prev) if prev != b_depth => {
                    return Err(format!("stack height mismatch at pc {target_pc}"));
                }
                None => {
                    entry_depths[t_idx] = Some(b_depth);
                    queue.push_back(t_idx);
                }
                _ => {}
            }
        }

        if !matches!(insn.op, BcOp::Goto(_) | BcOp::Return) {
            let next_idx = idx + 1;
            if next_idx >= insns.len() {
                return Err("bytecode falls off end".into());
            }
            let f_depth = (cur_depth as isize + fall_delta) as usize;
            observed_max = observed_max.max(f_depth);
            if f_depth > max_stack {
                return Err("stack depth exceeds max_stack".into());
            }
            if branch.is_some() {
                block_leaders.insert(next_idx);
            }
            match entry_depths[next_idx] {
                Some(prev) if prev != f_depth => {
                    return Err(format!("fallthrough stack mismatch at idx {next_idx}"));
                }
                None => {
                    entry_depths[next_idx] = Some(f_depth);
                    queue.push_back(next_idx);
                }
                _ => {}
            }
        }
    }

    Ok(VerifiedBytecode {
        insns,
        pc_to_idx,
        entry_depths,
        block_leaders,
        max_depth: observed_max.max(max_stack),
    })
}

#[derive(Clone, Debug)]
pub struct CompiledArtifact {
    pub code: Vec<u8>,
}

fn build_host_isa() -> Result<(std::sync::Arc<dyn cranelift_codegen::isa::TargetIsa>, CallConv), String> {
    let mut flag_builder = settings::builder();
    flag_builder
        .set("opt_level", "speed")
        .map_err(|e| format!("cranelift opt_level: {e}"))?;
    flag_builder
        .set("is_pic", "true")
        .map_err(|e| format!("cranelift is_pic: {e}"))?;
    flag_builder
        .set("enable_verifier", "false")
        .map_err(|e| format!("cranelift enable_verifier: {e}"))?;
    let isa_builder =
        cranelift_native::builder().map_err(|e| format!("cranelift host isa: {e}"))?;
    let isa = isa_builder
        .finish(settings::Flags::new(flag_builder))
        .map_err(|e| format!("cranelift finish isa: {e}"))?;
    let call_conv = isa.default_call_conv();
    Ok((isa, call_conv))
}

/// Compile a bytecode closure into relocation-free native machine code bytes (`Tier 1`).
pub fn compile_bytecode(
    code: &[u8],
    const_vec_len: usize,
    _constants_raw: &[u64],
    nargs: usize,
    max_stack: usize,
    self_sym_raw: Option<u64>,
) -> Result<CompiledArtifact, String> {
    let verified = decode_and_verify(code, const_vec_len, nargs, max_stack)?;
    let (isa, call_conv) = build_host_isa()?;

    let mut sig = ir::Signature::new(call_conv);
    sig.params.push(AbiParam::new(types::I64)); // ctx
    sig.params.push(AbiParam::new(types::I64)); // args_ptr
    sig.params.push(AbiParam::new(types::I64)); // nargs
    sig.returns.push(AbiParam::new(types::I64));

    let mut func = Function::with_name_signature(ir::UserFuncName::user(0, 0), sig);
    let mut fb_ctx = FunctionBuilderContext::new();
    let mut builder = FunctionBuilder::new(&mut func, &mut fb_ctx);

    let entry_block = builder.create_block();
    builder.append_block_params_for_function_params(entry_block);
    let abort_block = builder.create_block();

    builder.switch_to_block(entry_block);
    let ctx_val = builder.block_params(entry_block)[0];
    let args_ptr_val = builder.block_params(entry_block)[1];

    let helpers_val = builder.ins().load(types::I64, MemFlags::trusted(), ctx_val, CTX_OFF_HELPERS);
    let vectorp_val = builder.ins().load(types::I64, MemFlags::trusted(), ctx_val, CTX_OFF_VECTORP);
    let sp_slots_val =
        builder.ins().load(types::I64, MemFlags::trusted(), ctx_val, CTX_OFF_SP_SLOTS);
    let qt_val = builder.ins().load(types::I64, MemFlags::trusted(), ctx_val, CTX_OFF_QT_VAL);
    let nil_val = builder.ins().iconst(types::I64, 0);

    // Common helper call signatures.
    let sig_ctx_1 = builder.import_signature(make_sig(call_conv, &[types::I64], types::I64));
    let sig_ctx_2 =
        builder.import_signature(make_sig(call_conv, &[types::I64, types::I64], types::I64));
    let sig_ctx_3 = builder.import_signature(make_sig(
        call_conv,
        &[types::I64, types::I64, types::I64],
        types::I64,
    ));
    let sig_ctx_4 = builder.import_signature(make_sig(
        call_conv,
        &[types::I64, types::I64, types::I64, types::I64],
        types::I64,
    ));

    let slot_count = verified.max_depth.max(nargs).max(1);
    let mut stack_vars: Vec<Variable> = Vec::with_capacity(slot_count);
    for _ in 0..slot_count {
        let var = builder.declare_var(types::I64);
        stack_vars.push(var);
    }
    for i in 0..nargs {
        let v = builder.ins().load(
            types::I64,
            MemFlags::trusted(),
            args_ptr_val,
            (i * 8) as i32,
        );
        builder.def_var(stack_vars[i], v);
    }
    for i in nargs..slot_count {
        builder.def_var(stack_vars[i], nil_val);
    }

    // Create a stack scratch buffer for small multi-arg helper calls (list_n / concat_n / call_n).
    let call_scratch_bytes = ((slot_count + 2) * 8) as u32;
    let call_scratch = builder.create_sized_stack_slot(StackSlotData::new(
        StackSlotKind::ExplicitSlot,
        call_scratch_bytes,
        3,
    ));

    let mut leader_blocks: HashMap<usize, Block> = HashMap::new();
    for &leader in &verified.block_leaders {
        let blk = builder.create_block();
        leader_blocks.insert(leader, blk);
    }

    let first_blk = leader_blocks[&0];
    builder.ins().jump(first_blk, &[]);

    builder.switch_to_block(abort_block);
    builder.ins().return_(&[nil_val]);

    for (idx, insn) in verified.insns.iter().enumerate() {
        let Some(entry_depth) = verified.entry_depths[idx] else {
            continue;
        };
        if let Some(&blk) = leader_blocks.get(&idx) {
            if idx != 0 {
                // Previous instruction fell through unless it already emitted a block terminator.
                let prev = &verified.insns[idx - 1];
                if verified.entry_depths[idx - 1].is_some()
                    && !matches!(
                        prev.op,
                        BcOp::Goto(_)
                            | BcOp::Return
                            | BcOp::GotoIfNil(_)
                            | BcOp::GotoIfNonNil(_)
                            | BcOp::GotoIfNilElsePop(_)
                            | BcOp::GotoIfNonNilElsePop(_)
                    )
                {
                    builder.ins().jump(blk, &[]);
                }
            }
            builder.switch_to_block(blk);
        }

        let mut depth = entry_depth;
        let pop = |d: &mut usize, b: &mut FunctionBuilder| -> Value {
            *d -= 1;
            b.use_var(stack_vars[*d])
        };
        let push = |d: &mut usize, b: &mut FunctionBuilder, v: Value| {
            b.def_var(stack_vars[*d], v);
            *d += 1;
        };
        let peek = |d: usize, off: usize, b: &mut FunctionBuilder| -> Value {
            b.use_var(stack_vars[d - 1 - off])
        };

        let spill_live = |live_d: usize, b: &mut FunctionBuilder| {
            for s in 0..live_d {
                let v = b.use_var(stack_vars[s]);
                b.ins().store(MemFlags::trusted(), v, sp_slots_val, (s * 8) as i32);
            }
        };

        let check_unwind = |b: &mut FunctionBuilder, cont_blk: Block| {
            let pend =
                b.ins()
                    .load(types::I32, MemFlags::trusted(), ctx_val, CTX_OFF_UNWIND_PENDING);
            let is_nz = b.ins().icmp_imm(IntCC::NotEqual, pend, 0);
            b.ins().brif(is_nz, abort_block, &[], cont_blk, &[]);
            b.switch_to_block(cont_blk);
        };

        match insn.op {
            BcOp::StackRef(off) => {
                let v = peek(depth, off, &mut builder);
                push(&mut depth, &mut builder, v);
            }
            BcOp::Dup => {
                let v = peek(depth, 0, &mut builder);
                push(&mut depth, &mut builder, v);
            }
            BcOp::Discard => {
                depth -= 1;
            }
            BcOp::DiscardN {
                count,
                preserve_tos,
            } => {
                if preserve_tos {
                    let tos = builder.use_var(stack_vars[depth - 1]);
                    builder.def_var(stack_vars[depth - 1 - count], tos);
                }
                depth -= count;
            }
            BcOp::StackSet(off) => {
                let v = pop(&mut depth, &mut builder);
                if off > 0 {
                    builder.def_var(stack_vars[depth - off], v);
                }
            }
            BcOp::Constant(cidx) => {
                let v = builder.ins().load(
                    types::I64,
                    MemFlags::trusted(),
                    vectorp_val,
                    (cidx * 8) as i32,
                );
                push(&mut depth, &mut builder, v);
            }
            BcOp::VarRef(cidx) => {
                let sym = builder.ins().load(
                    types::I64,
                    MemFlags::trusted(),
                    vectorp_val,
                    (cidx * 8) as i32,
                );
                spill_live(depth, &mut builder);
                let fptr =
                    builder
                        .ins()
                        .load(types::I64, MemFlags::trusted(), helpers_val, H_VARREF);
                let call = builder.ins().call_indirect(sig_ctx_2, fptr, &[ctx_val, sym]);
                let res = builder.inst_results(call)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                push(&mut depth, &mut builder, res);
            }
            BcOp::VarSet(cidx) => {
                let sym = builder.ins().load(
                    types::I64,
                    MemFlags::trusted(),
                    vectorp_val,
                    (cidx * 8) as i32,
                );
                let pre_pop_depth = depth;
                let val = pop(&mut depth, &mut builder);
                spill_live(pre_pop_depth, &mut builder);
                let fptr =
                    builder
                        .ins()
                        .load(types::I64, MemFlags::trusted(), helpers_val, H_VARSET);
                let _ = builder
                    .ins()
                    .call_indirect(sig_ctx_3, fptr, &[ctx_val, sym, val]);
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
            }
            BcOp::VarBind(cidx) => {
                let sym = builder.ins().load(
                    types::I64,
                    MemFlags::trusted(),
                    vectorp_val,
                    (cidx * 8) as i32,
                );
                let pre_pop_depth = depth;
                let val = pop(&mut depth, &mut builder);
                spill_live(pre_pop_depth, &mut builder);
                let fptr =
                    builder
                        .ins()
                        .load(types::I64, MemFlags::trusted(), helpers_val, H_VARBIND);
                let _ = builder
                    .ins()
                    .call_indirect(sig_ctx_3, fptr, &[ctx_val, sym, val]);
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
            }
            BcOp::Unbind(cnt) => {
                spill_live(depth, &mut builder);
                let fptr =
                    builder
                        .ins()
                        .load(types::I64, MemFlags::trusted(), helpers_val, H_UNBIND);
                let cnt_v = builder.ins().iconst(types::I64, cnt as i64);
                let _ = builder
                    .ins()
                    .call_indirect(sig_ctx_2, fptr, &[ctx_val, cnt_v]);
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
            }
            BcOp::Call(call_nargs) => {
                // Keep all call arguments and callee rooted in `sp_slots` across helpers.
                spill_live(depth, &mut builder);
                let base_slot = depth - 1 - call_nargs;
                let fun_val = builder.use_var(stack_vars[base_slot]);
                for s in 0..=call_nargs {
                    let v = builder.use_var(stack_vars[base_slot + s]);
                    builder.ins().stack_store(v, call_scratch, (s * 8) as i32);
                }
                depth = base_slot;
                let scratch_addr = builder.ins().stack_addr(types::I64, call_scratch, 0);
                let nargs_v = builder.ins().iconst(types::I64, call_nargs as i64);

                let res = if call_nargs == nargs && self_sym_raw.is_some() {
                    let fast_blk = builder.create_block();
                    let ep_ok_blk = builder.create_block();
                    let slow_blk = builder.create_block();
                    let merge_blk = builder.create_block();
                    builder.append_block_param(merge_blk, types::I64);

                    let expected_sym = builder.ins().load(
                        types::I64,
                        MemFlags::trusted(),
                        ctx_val,
                        CTX_OFF_SELF_SYM,
                    );
                    let sym_nonzero = builder.ins().icmp_imm(IntCC::NotEqual, expected_sym, 0);
                    let same_fun = builder.ins().icmp(IntCC::Equal, fun_val, expected_sym);
                    let sym_match = builder.ins().band(sym_nonzero, same_fun);
                    builder.ins().brif(sym_match, ep_ok_blk, &[], slow_blk, &[]);

                    builder.switch_to_block(ep_ok_blk);
                    let ep_ptr = builder.ins().load(
                        types::I64,
                        MemFlags::trusted(),
                        ctx_val,
                        CTX_OFF_EPOCH_PTR,
                    );
                    let cur_ep = builder.ins().load(types::I64, MemFlags::trusted(), ep_ptr, 0);
                    let exp_ep = builder.ins().load(
                        types::I64,
                        MemFlags::trusted(),
                        ctx_val,
                        CTX_OFF_EXPECTED_EPOCH,
                    );
                    let same_ep = builder.ins().icmp(IntCC::Equal, cur_ep, exp_ep);
                    builder.ins().brif(same_ep, fast_blk, &[], slow_blk, &[]);

                    builder.switch_to_block(fast_blk);
                    let args_addr = builder.ins().stack_addr(types::I64, call_scratch, 8);
                    let fptr_self = builder.ins().load(
                        types::I64,
                        MemFlags::trusted(),
                        helpers_val,
                        H_CALL_SELF,
                    );
                    let c_fast = builder
                        .ins()
                        .call_indirect(sig_ctx_3, fptr_self, &[ctx_val, args_addr, nargs_v]);
                    let r_fast = builder.inst_results(c_fast)[0];
                    builder.ins().jump(merge_blk, &[r_fast.into()]);

                    builder.switch_to_block(slow_blk);
                    let fptr_slow =
                        builder
                            .ins()
                            .load(types::I64, MemFlags::trusted(), helpers_val, H_CALL_N);
                    let c_slow = builder.ins().call_indirect(
                        sig_ctx_3,
                        fptr_slow,
                        &[ctx_val, scratch_addr, nargs_v],
                    );
                    let r_slow = builder.inst_results(c_slow)[0];
                    builder.ins().jump(merge_blk, &[r_slow.into()]);

                    builder.switch_to_block(merge_blk);
                    builder.block_params(merge_blk)[0]
                } else {
                    let fptr =
                        builder
                            .ins()
                            .load(types::I64, MemFlags::trusted(), helpers_val, H_CALL_N);
                    let call = builder.ins().call_indirect(
                        sig_ctx_3,
                        fptr,
                        &[ctx_val, scratch_addr, nargs_v],
                    );
                    builder.inst_results(call)[0]
                };

                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                push(&mut depth, &mut builder, res);
            }
            BcOp::Add1 | BcOp::Sub1 | BcOp::Negate => {
                let pre_pop_depth = depth;
                let x = pop(&mut depth, &mut builder);
                let fast_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I64);
                builder.set_cold_block(slow_blk);

                let tag = builder.ins().band_imm(x, FIXNUM_MASK);
                let is_fix = builder.ins().icmp_imm(IntCC::Equal, tag, FIXNUM_TAG);
                builder.ins().brif(is_fix, fast_blk, &[], slow_blk, &[]);

                builder.switch_to_block(fast_blk);
                let raw = builder.ins().sshr_imm(x, 2);
                let cand = match insn.op {
                    BcOp::Add1 => builder.ins().iadd_imm(raw, 1),
                    BcOp::Sub1 => builder.ins().iadd_imm(raw, -1),
                    _ => builder.ins().ineg(raw),
                };
                let shifted = builder.ins().ishl_imm(cand, 2);
                let roundtrip = builder.ins().sshr_imm(shifted, 2);
                let ok = builder.ins().icmp(IntCC::Equal, roundtrip, cand);
                let ok_blk = builder.create_block();
                builder.ins().brif(ok, ok_blk, &[], slow_blk, &[]);
                builder.switch_to_block(ok_blk);
                let tagged = builder.ins().bor_imm(shifted, FIXNUM_TAG);
                builder.ins().jump(merge_blk, &[tagged.into()]);

                builder.switch_to_block(slow_blk);
                spill_live(pre_pop_depth, &mut builder);
                let op_code = match insn.op {
                    BcOp::Add1 => UNARY_OP_ADD1,
                    BcOp::Sub1 => UNARY_OP_SUB1,
                    _ => UNARY_OP_NEGATE,
                };
                let op_v = builder.ins().iconst(types::I64, op_code as i64);
                let fptr =
                    builder
                        .ins()
                        .load(types::I64, MemFlags::trusted(), helpers_val, H_ARITH_UN);
                let c = builder
                    .ins()
                    .call_indirect(sig_ctx_3, fptr, &[ctx_val, op_v, x]);
                let slow_res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                builder.ins().jump(merge_blk, &[slow_res.into()]);

                builder.switch_to_block(merge_blk);
                let final_v = builder.block_params(merge_blk)[0];
                push(&mut depth, &mut builder, final_v);
            }
            BcOp::Plus | BcOp::Diff | BcOp::Mult | BcOp::Max | BcOp::Min => {
                let pre_pop_depth = depth;
                let rhs = pop(&mut depth, &mut builder);
                let lhs = pop(&mut depth, &mut builder);
                let fast_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I64);
                builder.set_cold_block(slow_blk);

                let t1 = builder.ins().band_imm(lhs, FIXNUM_MASK);
                let t2 = builder.ins().band_imm(rhs, FIXNUM_MASK);
                let c1 = builder.ins().icmp_imm(IntCC::Equal, t1, FIXNUM_TAG);
                let c2 = builder.ins().icmp_imm(IntCC::Equal, t2, FIXNUM_TAG);
                let both = builder.ins().band(c1, c2);
                builder.ins().brif(both, fast_blk, &[], slow_blk, &[]);

                builder.switch_to_block(fast_blk);
                let r1 = builder.ins().sshr_imm(lhs, 2);
                let r2 = builder.ins().sshr_imm(rhs, 2);
                match insn.op {
                    BcOp::Max => {
                        let use_lhs = builder.ins().icmp(IntCC::SignedGreaterThan, r1, r2);
                        let picked = builder.ins().select(use_lhs, lhs, rhs);
                        builder.ins().jump(merge_blk, &[picked.into()]);
                    }
                    BcOp::Min => {
                        let use_lhs = builder.ins().icmp(IntCC::SignedLessThan, r1, r2);
                        let picked = builder.ins().select(use_lhs, lhs, rhs);
                        builder.ins().jump(merge_blk, &[picked.into()]);
                    }
                    _ => {
                        let cand = match insn.op {
                            BcOp::Plus => builder.ins().iadd(r1, r2),
                            BcOp::Diff => builder.ins().isub(r1, r2),
                            BcOp::Mult => {
                                let (prod, ovf) = builder.ins().smul_overflow(r1, r2);
                                let mul_ok_blk = builder.create_block();
                                builder.ins().brif(ovf, slow_blk, &[], mul_ok_blk, &[]);
                                builder.switch_to_block(mul_ok_blk);
                                prod
                            }
                            _ => unreachable!(),
                        };
                        let shifted = builder.ins().ishl_imm(cand, 2);
                        let roundtrip = builder.ins().sshr_imm(shifted, 2);
                        let ok = builder.ins().icmp(IntCC::Equal, roundtrip, cand);
                        let ok_blk = builder.create_block();
                        builder.ins().brif(ok, ok_blk, &[], slow_blk, &[]);
                        builder.switch_to_block(ok_blk);
                        let tagged = builder.ins().bor_imm(shifted, FIXNUM_TAG);
                        builder.ins().jump(merge_blk, &[tagged.into()]);
                    }
                }

                builder.switch_to_block(slow_blk);
                spill_live(pre_pop_depth, &mut builder);
                let op_code = match insn.op {
                    BcOp::Plus => ARITH_OP_PLUS,
                    BcOp::Diff => ARITH_OP_DIFF,
                    BcOp::Mult => ARITH_OP_MULT,
                    BcOp::Max => ARITH_OP_MAX,
                    _ => ARITH_OP_MIN,
                };
                let op_v = builder.ins().iconst(types::I64, op_code as i64);
                let fptr =
                    builder
                        .ins()
                        .load(types::I64, MemFlags::trusted(), helpers_val, H_ARITH_BIN);
                let c = builder
                    .ins()
                    .call_indirect(sig_ctx_4, fptr, &[ctx_val, op_v, lhs, rhs]);
                let slow_res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                builder.ins().jump(merge_blk, &[slow_res.into()]);

                builder.switch_to_block(merge_blk);
                let final_v = builder.block_params(merge_blk)[0];
                push(&mut depth, &mut builder, final_v);
            }
            BcOp::Quo | BcOp::Rem => {
                spill_live(depth, &mut builder);
                let rhs = pop(&mut depth, &mut builder);
                let lhs = pop(&mut depth, &mut builder);
                let op_code = if matches!(insn.op, BcOp::Quo) {
                    ARITH_OP_QUO
                } else {
                    ARITH_OP_REM
                };
                let op_v = builder.ins().iconst(types::I64, op_code as i64);
                let fptr =
                    builder
                        .ins()
                        .load(types::I64, MemFlags::trusted(), helpers_val, H_ARITH_BIN);
                let c = builder
                    .ins()
                    .call_indirect(sig_ctx_4, fptr, &[ctx_val, op_v, lhs, rhs]);
                let res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                push(&mut depth, &mut builder, res);
            }
            BcOp::Eqlsign | BcOp::Lss | BcOp::Gtr | BcOp::Leq | BcOp::Geq => {
                let pre_pop_depth = depth;
                let rhs = pop(&mut depth, &mut builder);
                let lhs = pop(&mut depth, &mut builder);
                let fast_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I64);
                builder.set_cold_block(slow_blk);

                let t1 = builder.ins().band_imm(lhs, FIXNUM_MASK);
                let t2 = builder.ins().band_imm(rhs, FIXNUM_MASK);
                let c1 = builder.ins().icmp_imm(IntCC::Equal, t1, FIXNUM_TAG);
                let c2 = builder.ins().icmp_imm(IntCC::Equal, t2, FIXNUM_TAG);
                let both = builder.ins().band(c1, c2);
                builder.ins().brif(both, fast_blk, &[], slow_blk, &[]);

                builder.switch_to_block(fast_blk);
                let cc = match insn.op {
                    BcOp::Eqlsign => IntCC::Equal,
                    BcOp::Lss => IntCC::SignedLessThan,
                    BcOp::Gtr => IntCC::SignedGreaterThan,
                    BcOp::Leq => IntCC::SignedLessThanOrEqual,
                    _ => IntCC::SignedGreaterThanOrEqual,
                };
                // Tagged fixnums preserve signed order without untagging since `FIXNUM_TAG == 2`
                // on both operands (`(a << 2) + 2 < (b << 2) + 2` <=> `a < b`).
                let cond = builder.ins().icmp(cc, lhs, rhs);
                let fast_res = builder.ins().select(cond, qt_val, nil_val);
                builder.ins().jump(merge_blk, &[fast_res.into()]);

                builder.switch_to_block(slow_blk);
                spill_live(pre_pop_depth, &mut builder);
                let op_code = match insn.op {
                    BcOp::Eqlsign => CMP_OP_EQ_NUM,
                    BcOp::Lss => CMP_OP_LT,
                    BcOp::Gtr => CMP_OP_GT,
                    BcOp::Leq => CMP_OP_LE,
                    _ => CMP_OP_GE,
                };
                let op_v = builder.ins().iconst(types::I64, op_code as i64);
                let fptr =
                    builder
                        .ins()
                        .load(types::I64, MemFlags::trusted(), helpers_val, H_CMP_SLOW);
                let c = builder
                    .ins()
                    .call_indirect(sig_ctx_4, fptr, &[ctx_val, op_v, lhs, rhs]);
                let slow_res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                builder.ins().jump(merge_blk, &[slow_res.into()]);

                builder.switch_to_block(merge_blk);
                let final_v = builder.block_params(merge_blk)[0];
                push(&mut depth, &mut builder, final_v);
            }
            BcOp::Not => {
                let x = pop(&mut depth, &mut builder);
                let is_nil = builder.ins().icmp_imm(IntCC::Equal, x, 0);
                let res = builder.ins().select(is_nil, qt_val, nil_val);
                push(&mut depth, &mut builder, res);
            }
            BcOp::Consp => {
                let x = pop(&mut depth, &mut builder);
                let tag = builder.ins().band_imm(x, TAG_MASK);
                let cond = builder.ins().icmp_imm(IntCC::Equal, tag, CONS_TAG);
                let res = builder.ins().select(cond, qt_val, nil_val);
                push(&mut depth, &mut builder, res);
            }
            BcOp::Stringp => {
                let x = pop(&mut depth, &mut builder);
                let tag = builder.ins().band_imm(x, TAG_MASK);
                let cond = builder.ins().icmp_imm(IntCC::Equal, tag, STRING_TAG);
                let res = builder.ins().select(cond, qt_val, nil_val);
                push(&mut depth, &mut builder, res);
            }
            BcOp::Listp => {
                let x = pop(&mut depth, &mut builder);
                let is_nil = builder.ins().icmp_imm(IntCC::Equal, x, 0);
                let tag = builder.ins().band_imm(x, TAG_MASK);
                let is_cons = builder.ins().icmp_imm(IntCC::Equal, tag, CONS_TAG);
                let cond = builder.ins().bor(is_nil, is_cons);
                let res = builder.ins().select(cond, qt_val, nil_val);
                push(&mut depth, &mut builder, res);
            }
            BcOp::Eq => {
                let pre_pop_depth = depth;
                let rhs = pop(&mut depth, &mut builder);
                let lhs = pop(&mut depth, &mut builder);
                let same_blk = builder.create_block();
                let diff_blk = builder.create_block();
                let check_vec_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I64);
                builder.set_cold_block(check_vec_blk);

                let fast_eq = builder.ins().icmp(IntCC::Equal, lhs, rhs);
                builder.ins().brif(fast_eq, same_blk, &[], diff_blk, &[]);
                builder.switch_to_block(same_blk);
                builder.ins().jump(merge_blk, &[qt_val.into()]);

                builder.switch_to_block(diff_blk);
                let t1 = builder.ins().band_imm(lhs, TAG_MASK);
                let t2 = builder.ins().band_imm(rhs, TAG_MASK);
                let v1 = builder.ins().icmp_imm(IntCC::Equal, t1, VECTORLIKE_TAG);
                let v2 = builder.ins().icmp_imm(IntCC::Equal, t2, VECTORLIKE_TAG);
                let maybe_sympos = builder.ins().bor(v1, v2);
                let not_sympos_blk = builder.create_block();
                builder.ins().brif(maybe_sympos, check_vec_blk, &[], not_sympos_blk, &[]);

                builder.switch_to_block(not_sympos_blk);
                builder.ins().jump(merge_blk, &[nil_val.into()]);

                builder.switch_to_block(check_vec_blk);
                spill_live(pre_pop_depth, &mut builder);
                let fptr =
                    builder
                        .ins()
                        .load(types::I64, MemFlags::trusted(), helpers_val, H_EQ_SLOW);
                let c = builder
                    .ins()
                    .call_indirect(sig_ctx_3, fptr, &[ctx_val, lhs, rhs]);
                let slow_res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                builder.ins().jump(merge_blk, &[slow_res.into()]);

                builder.switch_to_block(merge_blk);
                let final_v = builder.block_params(merge_blk)[0];
                push(&mut depth, &mut builder, final_v);
            }
            BcOp::Equal => {
                spill_live(depth, &mut builder);
                let rhs = pop(&mut depth, &mut builder);
                let lhs = pop(&mut depth, &mut builder);
                let fptr =
                    builder
                        .ins()
                        .load(types::I64, MemFlags::trusted(), helpers_val, H_EQUAL);
                let call = builder
                    .ins()
                    .call_indirect(sig_ctx_3, fptr, &[ctx_val, lhs, rhs]);
                let res = builder.inst_results(call)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                push(&mut depth, &mut builder, res);
            }
            BcOp::Car | BcOp::Cdr => {
                let pre_pop_depth = depth;
                let x = pop(&mut depth, &mut builder);
                let is_cons_blk = builder.create_block();
                let not_cons_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I64);
                builder.set_cold_block(not_cons_blk);

                let tag = builder.ins().band_imm(x, TAG_MASK);
                let is_cons = builder.ins().icmp_imm(IntCC::Equal, tag, CONS_TAG);
                builder.ins().brif(is_cons, is_cons_blk, &[], not_cons_blk, &[]);

                builder.switch_to_block(is_cons_blk);
                let field_off = if matches!(insn.op, BcOp::Car) {
                    -(CONS_TAG as i32)
                } else {
                    8 - (CONS_TAG as i32)
                };
                let loaded = builder.ins().load(types::I64, MemFlags::trusted(), x, field_off);
                builder.ins().jump(merge_blk, &[loaded.into()]);

                builder.switch_to_block(not_cons_blk);
                let is_nil = builder.ins().icmp_imm(IntCC::Equal, x, 0);
                let is_nil_blk = builder.create_block();
                let err_blk = builder.create_block();
                builder.ins().brif(is_nil, is_nil_blk, &[], err_blk, &[]);
                builder.switch_to_block(is_nil_blk);
                builder.ins().jump(merge_blk, &[nil_val.into()]);

                builder.switch_to_block(err_blk);
                spill_live(pre_pop_depth, &mut builder);
                let hoff = if matches!(insn.op, BcOp::Car) {
                    H_CAR_SLOW
                } else {
                    H_CDR_SLOW
                };
                let fptr = builder.ins().load(types::I64, MemFlags::trusted(), helpers_val, hoff);
                let c = builder.ins().call_indirect(sig_ctx_2, fptr, &[ctx_val, x]);
                let slow_res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                builder.ins().jump(merge_blk, &[slow_res.into()]);

                builder.switch_to_block(merge_blk);
                let final_v = builder.block_params(merge_blk)[0];
                push(&mut depth, &mut builder, final_v);
            }
            BcOp::CarSafe | BcOp::CdrSafe => {
                let x = pop(&mut depth, &mut builder);
                let is_cons_blk = builder.create_block();
                let nil_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I64);

                let tag = builder.ins().band_imm(x, TAG_MASK);
                let is_cons = builder.ins().icmp_imm(IntCC::Equal, tag, CONS_TAG);
                builder.ins().brif(is_cons, is_cons_blk, &[], nil_blk, &[]);

                builder.switch_to_block(is_cons_blk);
                let field_off = if matches!(insn.op, BcOp::CarSafe) {
                    -(CONS_TAG as i32)
                } else {
                    8 - (CONS_TAG as i32)
                };
                let loaded = builder.ins().load(types::I64, MemFlags::trusted(), x, field_off);
                builder.ins().jump(merge_blk, &[loaded.into()]);

                builder.switch_to_block(nil_blk);
                builder.ins().jump(merge_blk, &[nil_val.into()]);

                builder.switch_to_block(merge_blk);
                let final_v = builder.block_params(merge_blk)[0];
                push(&mut depth, &mut builder, final_v);
            }
            BcOp::Cons => {
                spill_live(depth, &mut builder);
                let cdr = pop(&mut depth, &mut builder);
                let car = pop(&mut depth, &mut builder);
                let fptr =
                    builder
                        .ins()
                        .load(types::I64, MemFlags::trusted(), helpers_val, H_CONS);
                let c = builder
                    .ins()
                    .call_indirect(sig_ctx_3, fptr, &[ctx_val, car, cdr]);
                let res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                push(&mut depth, &mut builder, res);
            }
            BcOp::ListN(n) | BcOp::ConcatN(n) | BcOp::InsertN(n) => {
                spill_live(depth, &mut builder);
                let base = depth - n;
                for i in 0..n {
                    let v = builder.use_var(stack_vars[base + i]);
                    builder.ins().stack_store(v, call_scratch, (i * 8) as i32);
                }
                depth = base;
                let hoff = match insn.op {
                    BcOp::ListN(_) => H_LIST_N,
                    BcOp::ConcatN(_) => H_CONCAT_N,
                    _ => H_INSERT_N,
                };
                let fptr = builder.ins().load(types::I64, MemFlags::trusted(), helpers_val, hoff);
                let ptr_v = builder.ins().stack_addr(types::I64, call_scratch, 0);
                let n_v = builder.ins().iconst(types::I64, n as i64);
                let c = builder
                    .ins()
                    .call_indirect(sig_ctx_3, fptr, &[ctx_val, ptr_v, n_v]);
                let res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                push(&mut depth, &mut builder, res);
            }
            BcOp::Length | BcOp::SymbolValue | BcOp::SymbolFunction => {
                spill_live(depth, &mut builder);
                let x = pop(&mut depth, &mut builder);
                let hoff = match insn.op {
                    BcOp::Length => H_LENGTH,
                    BcOp::SymbolValue => H_SYMBOL_VALUE,
                    _ => H_SYMBOL_FUNCTION,
                };
                let fptr = builder.ins().load(types::I64, MemFlags::trusted(), helpers_val, hoff);
                let c = builder.ins().call_indirect(sig_ctx_2, fptr, &[ctx_val, x]);
                let res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                push(&mut depth, &mut builder, res);
            }
            BcOp::Aref | BcOp::Nth | BcOp::Memq | BcOp::Set | BcOp::Fset | BcOp::Get => {
                spill_live(depth, &mut builder);
                let arg2 = pop(&mut depth, &mut builder);
                let arg1 = pop(&mut depth, &mut builder);
                let hoff = match insn.op {
                    BcOp::Aref => H_AREF,
                    BcOp::Nth => H_NTH,
                    BcOp::Memq => H_MEMQ,
                    BcOp::Set => H_SET_FN,
                    BcOp::Fset => H_FSET_FN,
                    _ => H_GET_PROP,
                };
                let fptr = builder.ins().load(types::I64, MemFlags::trusted(), helpers_val, hoff);
                let c = builder
                    .ins()
                    .call_indirect(sig_ctx_3, fptr, &[ctx_val, arg1, arg2]);
                let res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                push(&mut depth, &mut builder, res);
            }
            BcOp::Aset | BcOp::Substring => {
                spill_live(depth, &mut builder);
                let a3 = pop(&mut depth, &mut builder);
                let a2 = pop(&mut depth, &mut builder);
                let a1 = pop(&mut depth, &mut builder);
                let hoff = if matches!(insn.op, BcOp::Aset) {
                    H_ASET
                } else {
                    H_SUBSTRING
                };
                let fptr = builder.ins().load(types::I64, MemFlags::trusted(), helpers_val, hoff);
                let c = builder
                    .ins()
                    .call_indirect(sig_ctx_4, fptr, &[ctx_val, a1, a2, a3]);
                let res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                push(&mut depth, &mut builder, res);
            }
            BcOp::BufOp0(op) => {
                spill_live(depth, &mut builder);
                let fptr = builder.ins().load(
                    types::I64,
                    MemFlags::trusted(),
                    helpers_val,
                    H_BUFFER_OP0,
                );
                let op_v = builder.ins().iconst(types::I64, op as i64);
                let c = builder
                    .ins()
                    .call_indirect(sig_ctx_2, fptr, &[ctx_val, op_v]);
                let res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                push(&mut depth, &mut builder, res);
            }
            BcOp::BufOp1(op) => {
                spill_live(depth, &mut builder);
                let arg = pop(&mut depth, &mut builder);
                let fptr = builder.ins().load(
                    types::I64,
                    MemFlags::trusted(),
                    helpers_val,
                    H_BUFFER_OP1,
                );
                let op_v = builder.ins().iconst(types::I64, op as i64);
                let c = builder
                    .ins()
                    .call_indirect(sig_ctx_3, fptr, &[ctx_val, op_v, arg]);
                let res = builder.inst_results(c)[0];
                let cont = builder.create_block();
                check_unwind(&mut builder, cont);
                push(&mut depth, &mut builder, res);
            }
            BcOp::Goto(target_pc) => {
                let target_idx = verified.pc_to_idx[&target_pc];
                let target_blk = leader_blocks[&target_idx];
                if target_pc <= insn.pc {
                    emit_backedge_safepoint(
                        &mut builder,
                        ctx_val,
                        helpers_val,
                        sig_ctx_1,
                        abort_block,
                        depth,
                        &stack_vars,
                        sp_slots_val,
                    );
                }
                builder.ins().jump(target_blk, &[]);
            }
            BcOp::GotoIfNil(target_pc) | BcOp::GotoIfNonNil(target_pc) => {
                let cond_v = pop(&mut depth, &mut builder);
                let target_idx = verified.pc_to_idx[&target_pc];
                let target_blk = leader_blocks[&target_idx];
                let fall_blk = leader_blocks[&(idx + 1)];
                let cc = if matches!(insn.op, BcOp::GotoIfNil(_)) {
                    IntCC::Equal
                } else {
                    IntCC::NotEqual
                };
                let take = builder.ins().icmp_imm(cc, cond_v, 0);
                if target_pc <= insn.pc {
                    let back_blk = builder.create_block();
                    builder.ins().brif(take, back_blk, &[], fall_blk, &[]);
                    builder.switch_to_block(back_blk);
                    emit_backedge_safepoint(
                        &mut builder,
                        ctx_val,
                        helpers_val,
                        sig_ctx_1,
                        abort_block,
                        depth,
                        &stack_vars,
                        sp_slots_val,
                    );
                    builder.ins().jump(target_blk, &[]);
                } else {
                    builder.ins().brif(take, target_blk, &[], fall_blk, &[]);
                }
            }
            BcOp::GotoIfNilElsePop(target_pc) | BcOp::GotoIfNonNilElsePop(target_pc) => {
                let cond_v = builder.use_var(stack_vars[depth - 1]);
                let target_idx = verified.pc_to_idx[&target_pc];
                let target_blk = leader_blocks[&target_idx];
                let fall_blk = leader_blocks[&(idx + 1)];
                let cc = if matches!(insn.op, BcOp::GotoIfNilElsePop(_)) {
                    IntCC::Equal
                } else {
                    IntCC::NotEqual
                };
                let take = builder.ins().icmp_imm(cc, cond_v, 0);
                if target_pc <= insn.pc {
                    let back_blk = builder.create_block();
                    builder.ins().brif(take, back_blk, &[], fall_blk, &[]);
                    builder.switch_to_block(back_blk);
                    emit_backedge_safepoint(
                        &mut builder,
                        ctx_val,
                        helpers_val,
                        sig_ctx_1,
                        abort_block,
                        depth,
                        &stack_vars,
                        sp_slots_val,
                    );
                    builder.ins().jump(target_blk, &[]);
                } else {
                    builder.ins().brif(take, target_blk, &[], fall_blk, &[]);
                }
            }
            BcOp::Return => {
                let ret = pop(&mut depth, &mut builder);
                builder.ins().return_(&[ret]);
            }
        }
    }

    builder.seal_all_blocks();
    builder.finalize();

    let mut ctx = Context::for_function(func);
    let mut ctrl_plane = ControlPlane::default();
    let compiled = ctx
        .compile(&*isa, &mut ctrl_plane)
        .map_err(|e| format!("cranelift compile error: {}", e.inner))?;

    if !compiled.buffer.relocs().is_empty() {
        return Err(format!(
            "expected relocation-free Tier1 JIT code, got {} relocs",
            compiled.buffer.relocs().len()
        ));
    }

    Ok(CompiledArtifact {
        code: compiled.code_buffer().to_vec(),
    })
}

/// Emit a native relocatable object file (`.o`) wrapping Cranelift-compiled code (`Tier 2 AOT`).
pub fn compile_bytecode_to_object(
    symbol_name: &str,
    code: &[u8],
    const_vec_len: usize,
    constants_raw: &[u64],
    nargs: usize,
    max_stack: usize,
    self_sym_raw: Option<u64>,
) -> Result<Vec<u8>, String> {
    let artifact = compile_bytecode(
        code,
        const_vec_len,
        constants_raw,
        nargs,
        max_stack,
        self_sym_raw,
    )?;

    let format = if cfg!(target_os = "macos") {
        BinaryFormat::MachO
    } else if cfg!(target_os = "windows") {
        BinaryFormat::Coff
    } else {
        BinaryFormat::Elf
    };
    let arch = if cfg!(target_arch = "aarch64") {
        Architecture::Aarch64
    } else if cfg!(target_arch = "x86_64") {
        Architecture::X86_64
    } else {
        Architecture::Aarch64
    };
    let mut obj = Object::new(format, arch, Endianness::Little);
    let text_sec = obj.section_id(object::write::StandardSection::Text);
    let offset = obj.append_section_data(text_sec, &artifact.code, 16);
    let clean_name: String = symbol_name
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '_' { ch } else { '_' })
        .collect();
    let sym = format!("femacs_aot_{clean_name}");
    obj.add_symbol(Symbol {
        name: sym.into_bytes(),
        value: offset,
        size: artifact.code.len() as u64,
        kind: SymbolKind::Text,
        scope: SymbolScope::Linkage,
        weak: false,
        section: SymbolSection::Section(text_sec),
        flags: SymbolFlags::None,
    });
    obj.write().map_err(|e| format!("object write failed: {e}"))
}

#[allow(clippy::too_many_arguments)]
fn emit_backedge_safepoint(
    builder: &mut FunctionBuilder,
    ctx_val: Value,
    helpers_val: Value,
    sig_ctx_1: ir::SigRef,
    abort_block: Block,
    depth: usize,
    stack_vars: &[Variable],
    sp_slots_val: Value,
) {
    let qc = builder.ins().load(
        types::I32,
        MemFlags::trusted(),
        ctx_val,
        CTX_OFF_QUIT_COUNTER,
    );
    let next_qc = builder.ins().iadd_imm(qc, 1);
    builder
        .ins()
        .store(MemFlags::trusted(), next_qc, ctx_val, CTX_OFF_QUIT_COUNTER);
    let masked = builder.ins().band_imm(next_qc, 255);
    let due = builder.ins().icmp_imm(IntCC::Equal, masked, 0);

    let call_blk = builder.create_block();
    let after_blk = builder.create_block();
    builder.set_cold_block(call_blk);
    builder.ins().brif(due, call_blk, &[], after_blk, &[]);

    builder.switch_to_block(call_blk);
    for s in 0..depth {
        let v = builder.use_var(stack_vars[s]);
        builder.ins().store(MemFlags::trusted(), v, sp_slots_val, (s * 8) as i32);
    }
    let fptr = builder
        .ins()
        .load(types::I64, MemFlags::trusted(), helpers_val, H_SAFEPOINT);
    let _ = builder.ins().call_indirect(sig_ctx_1, fptr, &[ctx_val]);
    let pend = builder.ins().load(
        types::I32,
        MemFlags::trusted(),
        ctx_val,
        CTX_OFF_UNWIND_PENDING,
    );
    let is_nz = builder.ins().icmp_imm(IntCC::NotEqual, pend, 0);
    builder.ins().brif(is_nz, abort_block, &[], after_blk, &[]);

    builder.switch_to_block(after_blk);
}

fn make_sig(call_conv: CallConv, params: &[ir::Type], ret: ir::Type) -> ir::Signature {
    let mut s = ir::Signature::new(call_conv);
    for &p in params {
        s.params.push(AbiParam::new(p));
    }
    s.returns.push(AbiParam::new(ret));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compile_tier1_and_tier2_object_emit_reloc_free_code() {
        // Bytecode: Constant(0); Add1; Return.
        let code = [0o300, 0o124, 0o207];
        let consts = [0x04u64];
        let tier1 = compile_bytecode(&code, consts.len(), &consts, 0, 4, None)
            .expect("Tier 1 Cranelift compile failed");
        assert!(!tier1.code.is_empty());

        let obj = compile_bytecode_to_object(
            "femacs_jit_test_fn",
            &code,
            consts.len(),
            &consts,
            0,
            4,
            None,
        )
        .expect("Tier 2 Cranelift object emit failed");
        assert!(obj.len() > 64);
        #[cfg(target_os = "macos")]
        assert_eq!(&obj[..4], &[0xcf, 0xfa, 0xed, 0xfe]);
    }

    #[test]
    fn malformed_or_out_of_range_bytecode_bails_out_cleanly() {
        assert!(compile_bytecode(&[0o300, 0o207], 0, &[], 0, 2, None).is_err());
        assert!(compile_bytecode(&[0o277, 0o207], 0, &[], 0, 2, None).is_err());
    }
}
