//! Representación Intermedia (`Nokyma IR`) y análisis de ciclo de vida determinista **Perceus**.
//!
//! El pase [`perceus::PerceusPass`] analiza en orden inverso la vivacidad de cada variable para insertar:
//! - [`IrStmt::Dup`]: incremento explícito cuando un valor se comparte.
//! - [`IrStmt::Drop`]: liberación inmediata al dejar de usarse (disparando `ROLLBACK` en `PgTx`/`KvTx` o HTTP 500 en `HttpReply`).
//! - [`IrExpr::Move`]: transferencia sin copia en el último uso (habilitando mutación *in-place* en `Matrix`).
//!
//! ```rust
//! use nokymac::frontend::{lexer, parser};
//! use nokymac::ir::{lower, perceus, IrStmt};
//!
//! let src = "fn demo(s: KvStore) -> Int { let tx = kv_begin(s)\n return 0 }";
//! let tokens = lexer::tokenize(src).unwrap();
//! let ast = parser::Parser::new(tokens).parse_program().unwrap();
//! let mut ir = lower::LoweringContext::new().lower_program(&ast);
//! perceus::PerceusPass::transform_module(&mut ir);
//! // Perceus inserta automáticamente `Drop("tx")` antes del `return 0` temprano:
//! assert!(ir.functions[0].body.iter().any(|st| matches!(st, IrStmt::Drop(v) if v == "tx")));
//! ```

use crate::frontend::ast::{BinaryOp, LinearQualifier, Literal, UnaryOp};
use serde::{Deserialize, Serialize};

pub mod lower;
pub mod perceus;

/// Módulo IR completo listo para ser ejecutado en `VirtualMachine` o compilado por `BytecodeCompiler`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IrModule {
    pub functions: Vec<IrFunction>,
    pub types: Vec<IrTypeDef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IrTypeDef {
    pub name: String,
    // Por ahora simplificamos la definición a un alias de tipo IR
    pub base_type: IrType,
    pub refinement: Option<IrExpr>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IrType {
    Named(String),
    Unique(Box<IrType>),
    Borrow(Box<IrType>),
    BorrowMut(Box<IrType>),
    Unit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IrParam {
    pub name: String,
    pub ty: IrType,
    pub qualifier: Option<LinearQualifier>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IrFunction {
    pub name: String,
    pub params: Vec<IrParam>,
    pub return_type: IrType,
    pub is_task: bool,
    pub body: Vec<IrStmt>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IrStmt {
    Let {
        name: String,
        value: IrExpr,
    },
    Assert {
        condition: IrExpr,
        message: String,
    },
    Assign {
        target: String,
        value: IrExpr,
    },
    ListPush {
        target: String,
        value: IrExpr,
    },
    While {
        condition: IrExpr,
        body: Vec<IrStmt>,
    },
    Break,
    Continue,
    Expr(IrExpr),
    Return(Option<IrExpr>),
    Sync(Vec<IrStmt>),
    Spawn(IrExpr),

    // Primitivas de Perceus (se inyectarán en la siguiente pasada)
    Dup(String),
    Drop(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IrMatchArm {
    pub pattern: IrPattern,
    pub body: Vec<IrStmt>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IrPattern {
    Wildcard,
    Literal(Literal),
    Variable(String),
    Variant {
        enum_name: Option<String>,
        variant: String,
        subpatterns: Vec<IrPattern>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IrExpr {
    Literal(Literal),
    Var(String),
    Move(String), // Consumo destructivo de una variable
    FieldAccess {
        base: Box<IrExpr>,
        field: String,
    },
    Call {
        callee: Box<IrExpr>,
        args: Vec<IrExpr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<IrExpr>,
        right: Box<IrExpr>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<IrExpr>,
    },
    If {
        condition: Box<IrExpr>,
        then_branch: Vec<IrStmt>,
        else_branch: Option<Vec<IrStmt>>,
    },
    StructInit {
        name: String,
        fields: Vec<(String, IrExpr)>,
    },
    ListLiteral(Vec<IrExpr>),
    Index {
        base: Box<IrExpr>,
        index: Box<IrExpr>,
    },
    EnumInit {
        enum_name: String,
        variant: String,
        args: Vec<IrExpr>,
    },
    Block(Vec<IrStmt>),
    Match {
        target: Box<IrExpr>,
        arms: Vec<IrMatchArm>,
    },
    Closure {
        fn_name: String,
        captures: Vec<String>,
    },
}
