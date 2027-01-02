use crate::frontend::ast::{BinaryOp, Literal, UnaryOp};
use crate::ir::IrPattern;
use std::collections::HashMap;
use std::fmt;

/// Módulo compilado a bytecode listo para ejecutarse en `BytecodeVm`.
#[derive(Debug, Clone)]
pub struct CompiledModule {
    pub functions: HashMap<String, CompiledFunction>,
    pub function_order: Vec<String>,
    /// Tabla densa indexada por `fn_id` para despacho `CallDirect` en O(1) sin clonar `CompiledFunction`.
    pub functions_vec: Vec<CompiledFunction>,
    /// Mapa nombre -> `fn_id` en `functions_vec`.
    pub fn_index: HashMap<String, usize>,
}

/// Función o `task` compilada a una secuencia lineal de instrucciones de pila.
#[derive(Debug, Clone)]
pub struct CompiledFunction {
    pub name: String,
    pub params: Vec<String>,
    pub is_task: bool,
    /// When > 0, all local variables in `code` are addressed via O(1) indexed slots instead of HashMap.
    pub local_count: usize,
    pub code: Vec<OpCode>,
}

/// Conjunto de instrucciones de pila de la Nokyma Bytecode VM (v1.0).
#[derive(Debug, Clone)]
pub enum OpCode {
    PushConst(Literal),
    PushInt(i64),
    PushStr(std::sync::Arc<String>),
    PushUnit,
    Pop,

    LoadVar(String),
    MoveVar(String),
    StoreLet(String),
    StoreAssign(String),

    LoadLocal(usize),
    MoveLocal(usize),
    StoreLocal(usize),
    DropLocal(usize),
    IncLocal(usize, i64),
    AddLocalLocal(usize, usize),
    DivLocalInt(usize, i64),
    MulAddLocalInt(usize, i64, i64),
    JumpIfLocalGeInt(usize, i64, usize),
    JumpIfLocalGeLocal(usize, usize, usize),
    JumpIfLocalLeInt(usize, i64, usize),
    JumpIfLocalGtInt(usize, i64, usize),
    JumpIfLocalGtLocal(usize, usize, usize),
    JumpIfLocalModIntNeqZero(usize, i64, usize),

    Dup(String),
    Drop(String),

    Unary(UnaryOp),
    Binary(BinaryOp),

    MakeStruct {
        name: String,
        fields: Vec<String>,
    },
    GetField(String),
    MakeList(usize),
    ListPush(String),
    IndexGet,
    MakeEnum {
        enum_name: String,
        variant: String,
        arg_count: usize,
    },
    MakeClosure {
        fn_name: String,
        capture_count: usize,
    },

    Jump(usize),
    JumpIfFalse(usize),
    Return,

    TryMatch {
        pattern: IrPattern,
        fail_jump: usize,
    },
    EndMatchArm,

    Call {
        name: String,
        arg_count: usize,
    },
    CallDirect {
        fn_id: usize,
        arg_count: usize,
    },
    Assert(String),

    Spawn {
        chunk: Vec<OpCode>,
        captures: Vec<(String, bool)>,
    },
    EnterSync,
    ExitSync,

    Trap(String),
}

impl fmt::Display for OpCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpCode::PushConst(lit) => write!(f, "PUSH_CONST {:?}", lit),
            OpCode::PushInt(n) => write!(f, "PUSH_INT {}", n),
            OpCode::PushStr(s) => write!(f, "PUSH_STR {:?}", s),
            OpCode::PushUnit => write!(f, "PUSH_UNIT"),
            OpCode::Pop => write!(f, "POP"),
            OpCode::LoadVar(n) => write!(f, "LOAD_VAR {}", n),
            OpCode::MoveVar(n) => write!(f, "MOVE_VAR {}", n),
            OpCode::StoreLet(n) => write!(f, "STORE_LET {}", n),
            OpCode::StoreAssign(n) => write!(f, "STORE_ASSIGN {}", n),
            OpCode::LoadLocal(s) => write!(f, "LOAD_LOCAL {}", s),
            OpCode::MoveLocal(s) => write!(f, "MOVE_LOCAL {}", s),
            OpCode::StoreLocal(s) => write!(f, "STORE_LOCAL {}", s),
            OpCode::DropLocal(s) => write!(f, "DROP_LOCAL {}", s),
            OpCode::IncLocal(s, d) => write!(f, "INC_LOCAL {} += {}", s, d),
            OpCode::AddLocalLocal(dst, src) => write!(f, "ADD_LOCAL_LOCAL {} += {}", dst, src),
            OpCode::DivLocalInt(s, k) => write!(f, "DIV_LOCAL_INT {} /= {}", s, k),
            OpCode::MulAddLocalInt(s, m, a) => {
                write!(f, "MUL_ADD_LOCAL_INT {} = {} * {} + {}", s, s, m, a)
            }
            OpCode::JumpIfLocalGeInt(s, k, tgt) => {
                write!(f, "JMP_IF_LOCAL_GE_INT {} >= {} -> {}", s, k, tgt)
            }
            OpCode::JumpIfLocalGeLocal(a, b, tgt) => {
                write!(f, "JMP_IF_LOCAL_GE_LOCAL {} >= {} -> {}", a, b, tgt)
            }
            OpCode::JumpIfLocalLeInt(s, k, tgt) => {
                write!(f, "JMP_IF_LOCAL_LE_INT {} <= {} -> {}", s, k, tgt)
            }
            OpCode::JumpIfLocalGtInt(s, k, tgt) => {
                write!(f, "JMP_IF_LOCAL_GT_INT {} > {} -> {}", s, k, tgt)
            }
            OpCode::JumpIfLocalGtLocal(a, b, tgt) => {
                write!(f, "JMP_IF_LOCAL_GT_LOCAL {} > {} -> {}", a, b, tgt)
            }
            OpCode::JumpIfLocalModIntNeqZero(s, k, tgt) => {
                write!(f, "JMP_IF_LOCAL_MOD_NEQ_0 ({} % {}) != 0 -> {}", s, k, tgt)
            }
            OpCode::Dup(n) => write!(f, "PERCEUS_DUP {}", n),
            OpCode::Drop(n) => write!(f, "PERCEUS_DROP {}", n),
            OpCode::Unary(op) => write!(f, "UNARY {:?}", op),
            OpCode::Binary(op) => write!(f, "BINARY {:?}", op),
            OpCode::MakeStruct { name, fields } => {
                write!(f, "MAKE_STRUCT {} [{}]", name, fields.join(", "))
            }
            OpCode::GetField(field) => write!(f, "GET_FIELD .{}", field),
            OpCode::MakeList(count) => write!(f, "MAKE_LIST {}", count),
            OpCode::ListPush(target) => write!(f, "LIST_PUSH {}", target),
            OpCode::IndexGet => write!(f, "INDEX_GET"),
            OpCode::MakeEnum {
                enum_name,
                variant,
                arg_count,
            } => write!(f, "MAKE_ENUM {}::{}({})", enum_name, variant, arg_count),
            OpCode::MakeClosure {
                fn_name,
                capture_count,
            } => write!(f, "MAKE_CLOSURE {}({})", fn_name, capture_count),
            OpCode::Jump(target) => write!(f, "JUMP {:04}", target),
            OpCode::JumpIfFalse(target) => write!(f, "JUMP_IF_FALSE {:04}", target),
            OpCode::Return => write!(f, "RETURN"),
            OpCode::TryMatch { pattern, fail_jump } => {
                write!(f, "TRY_MATCH {:?} -> fail {:04}", pattern, fail_jump)
            }
            OpCode::EndMatchArm => write!(f, "END_MATCH_ARM"),
            OpCode::Call { name, arg_count } => write!(f, "CALL {}({})", name, arg_count),
            OpCode::CallDirect { fn_id, arg_count } => {
                write!(f, "CALL_DIRECT #{}({})", fn_id, arg_count)
            }
            OpCode::Assert(msg) => write!(f, "ASSERT {:?}", msg),
            OpCode::Spawn { chunk, captures } => {
                let cap_str: Vec<String> = captures
                    .iter()
                    .map(|(n, moved)| {
                        if *moved {
                            format!("move {}", n)
                        } else {
                            n.clone()
                        }
                    })
                    .collect();
                write!(
                    f,
                    "SPAWN [captures: {}] ({} ops)",
                    cap_str.join(", "),
                    chunk.len()
                )
            }
            OpCode::EnterSync => write!(f, "ENTER_SYNC"),
            OpCode::ExitSync => write!(f, "EXIT_SYNC"),
            OpCode::Trap(msg) => write!(f, "TRAP {:?}", msg),
        }
    }
}

/// Desensambla un `CompiledModule` a un listado legible y determinista (útil para CLI `disasm` y agentes IA).
pub fn disassemble(module: &CompiledModule) -> String {
    let mut out = String::new();
    for name in &module.function_order {
        if let Some(func) = module.functions.get(name) {
            let kind = if func.is_task { "task" } else { "fn" };
            out.push_str(&format!(
                "{} {}({}):\n",
                kind,
                func.name,
                func.params.join(", ")
            ));
            for (ip, op) in func.code.iter().enumerate() {
                out.push_str(&format!("  {:04}  {}\n", ip, op));
                if let OpCode::Spawn { chunk, .. } = op {
                    for (sub_ip, sub_op) in chunk.iter().enumerate() {
                        out.push_str(&format!("        spawn:{:04}  {}\n", sub_ip, sub_op));
                    }
                }
            }
            out.push('\n');
        }
    }
    out
}

#[cfg(feature = "bench-counters")]
impl OpCode {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::PushConst(..) => "PushConst",
            Self::PushInt(..) => "PushInt",
            Self::PushStr(..) => "PushStr",
            Self::PushUnit => "PushUnit",
            Self::Pop => "Pop",
            Self::LoadVar(..) => "LoadVar",
            Self::MoveVar(..) => "MoveVar",
            Self::StoreLet(..) => "StoreLet",
            Self::StoreAssign(..) => "StoreAssign",
            Self::LoadLocal(..) => "LoadLocal",
            Self::MoveLocal(..) => "MoveLocal",
            Self::StoreLocal(..) => "StoreLocal",
            Self::DropLocal(..) => "DropLocal",
            Self::IncLocal(..) => "IncLocal",
            Self::AddLocalLocal(..) => "AddLocalLocal",
            Self::DivLocalInt(..) => "DivLocalInt",
            Self::MulAddLocalInt(..) => "MulAddLocalInt",
            Self::JumpIfLocalGeInt(..) => "JumpIfLocalGeInt",
            Self::JumpIfLocalGeLocal(..) => "JumpIfLocalGeLocal",
            Self::JumpIfLocalLeInt(..) => "JumpIfLocalLeInt",
            Self::JumpIfLocalGtInt(..) => "JumpIfLocalGtInt",
            Self::JumpIfLocalGtLocal(..) => "JumpIfLocalGtLocal",
            Self::JumpIfLocalModIntNeqZero(..) => "JumpIfLocalModIntNeqZero",
            Self::Dup(..) => "Dup",
            Self::Drop(..) => "Drop",
            Self::Unary(..) => "Unary",
            Self::Binary(..) => "Binary",
            Self::MakeStruct { .. } => "MakeStruct",
            Self::GetField(..) => "GetField",
            Self::MakeList(..) => "MakeList",
            Self::ListPush(..) => "ListPush",
            Self::IndexGet => "IndexGet",
            Self::MakeEnum { .. } => "MakeEnum",
            Self::MakeClosure { .. } => "MakeClosure",
            Self::Jump(..) => "Jump",
            Self::JumpIfFalse(..) => "JumpIfFalse",
            Self::Return => "Return",
            Self::TryMatch { .. } => "TryMatch",
            Self::EndMatchArm => "EndMatchArm",
            Self::Call { .. } => "Call",
            Self::CallDirect { .. } => "CallDirect",
            Self::Assert(..) => "Assert",
            Self::Spawn { .. } => "Spawn",
            Self::EnterSync => "EnterSync",
            Self::ExitSync => "ExitSync",
            Self::Trap(..) => "Trap",
        }
    }
}
