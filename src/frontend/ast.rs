//! Definición serializable del Árbol Sintáctico Abstracto (AST) de Nokyma (`.nk`).
//!
//! Todas las declaraciones de primer nivel ([`InterfaceDecl`], [`ImplDecl`], [`StructDecl`],
//! [`TypeDecl`], [`FnDecl`], [`TaskDecl`]) preservan su ubicación [`Span`] y sus comentarios
//! de documentación estructurados `///` (`docs: Vec<String>`).

use serde::{Deserialize, Serialize};

pub type Span = std::ops::Range<usize>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spanned<T> {
    pub node: T,
    pub span: Span,
}

/// Unidad sintáctica raíz compuesta por declaraciones ordenadas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub declarations: Vec<Spanned<TopLevelDecl>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TopLevelDecl {
    Import(String),
    Interface(InterfaceDecl),
    Impl(ImplDecl),
    Type(TypeDecl),
    Fn(FnDecl),
    Task(TaskDecl),
    Struct(StructDecl),
    Test(TestDecl),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InterfaceDecl {
    #[serde(default)]
    pub docs: Vec<String>,
    pub name: String,
    pub methods: Vec<InterfaceMethod>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InterfaceMethod {
    #[serde(default)]
    pub docs: Vec<String>,
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: Option<TypeExpr>,
    pub contracts: Vec<ContractClause>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImplDecl {
    #[serde(default)]
    pub docs: Vec<String>,
    pub interface_name: Option<String>,
    pub target_type: String,
    pub methods: Vec<FnDecl>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructDecl {
    #[serde(default)]
    pub docs: Vec<String>,
    pub name: String,
    #[serde(default)]
    pub generics: Vec<String>,
    pub fields: Vec<FieldDecl>,
    #[serde(default)]
    pub is_newtype: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypeDecl {
    #[serde(default)]
    pub docs: Vec<String>,
    pub name: String,
    #[serde(default)]
    pub generics: Vec<String>,
    pub type_expr: TypeExpr,
    pub refinement: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LinearQualifier {
    Unique,
    Borrow,
    MutableBorrow,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TypeExpr {
    Simple {
        qualifier: Option<LinearQualifier>,
        name: String,
        generics: Vec<TypeExpr>,
    },
    Sum(Vec<Variant>),
    Product(Vec<FieldDecl>),
    Channel(Box<TypeExpr>),
    Fn {
        params: Vec<TypeExpr>,
        ret: Box<TypeExpr>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    pub name: String,
    pub parameters: Vec<TypeExpr>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldDecl {
    pub name: String,
    pub type_expr: TypeExpr,
    #[serde(default)]
    pub constraint: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub qualifier: Option<LinearQualifier>,
    pub name: String,
    pub type_expr: TypeExpr,
    #[serde(default)]
    pub default_value: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ContractClause {
    Requires(Expr),
    Ensures(Expr),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FnDecl {
    #[serde(default)]
    pub docs: Vec<String>,
    pub name: String,
    #[serde(default)]
    pub generics: Vec<String>,
    #[serde(default)]
    pub generic_bounds: Vec<(String, Vec<String>)>,
    pub params: Vec<Param>,
    pub return_type: Option<TypeExpr>,
    pub contracts: Vec<ContractClause>,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskDecl {
    #[serde(default)]
    pub docs: Vec<String>,
    pub name: String,
    pub params: Vec<Param>,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestDecl {
    #[serde(default)]
    pub docs: Vec<String>,
    pub name: String,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub statements: Vec<Spanned<Statement>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ForPattern {
    Ident(String),
    Tuple(String, String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ForIter {
    Expr(Expr),
    Range {
        start: Expr,
        end: Expr,
        inclusive: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Statement {
    Let {
        name: String,
        mutable: bool,
        type_expr: Option<TypeExpr>,
        value: Expr,
    },
    LetTuple {
        names: Vec<String>,
        mutable: bool,
        type_expr: Option<TypeExpr>,
        value: Expr,
    },
    Assignment {
        target: String,
        value: Expr,
    },
    IndexAssignment {
        target: String,
        index: Expr,
        value: Expr,
    },
    While {
        condition: Expr,
        body: Block,
    },
    For {
        pattern: ForPattern,
        iter: ForIter,
        body: Block,
    },
    Break,
    Continue,
    Expr(Expr),
    Sync(Block),
    Return(Option<Expr>),
    Spawn(Expr),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Expr {
    Literal(Literal),
    Variable(String),
    Tuple(Vec<Expr>),
    Call {
        callee: Box<Expr>,
        #[serde(default)]
        type_args: Vec<TypeExpr>,
        args: Vec<Expr>,
    },
    NamedArg {
        name: String,
        value: Box<Expr>,
    },
    FieldAccess {
        base: Box<Expr>,
        field: String,
    },
    Pipeline {
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Match {
        target: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Block(Block),

    // --- NUEVAS CAPACIDADES ---
    // 1. Condicional lógico
    If {
        condition: Box<Expr>,
        then_branch: Block,
        else_branch: Option<Block>,
    },

    // 2. Creación / Inicialización de Structs (ej. PetEvent { id: "1" })
    StructInit {
        name: String,
        fields: Vec<(String, Expr)>,
    },
    /// Functional immutable struct update (`base with { field: value, ... }`)
    StructUpdate {
        base: Box<Expr>,
        updates: Vec<(String, Expr)>,
    },

    // 3. Colecciones (List[T]) e indexación (Hito 5)
    ListLiteral(Vec<Expr>),
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },

    // 4. Constructores de variantes y rutas asociadas (ej. Result::Ok(10), Color::Rojo)
    Path {
        type_name: String,
        member: String,
        args: Option<Vec<Expr>>,
    },

    // 5. Early-propagation operator (`expr?`) for Result-like sum types
    Try(Box<Expr>),

    // 6. First-class closures / lambdas: `(x: Int) => x * 2`
    Lambda {
        params: Vec<Param>,
        body: Box<Expr>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub body: Expr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Pattern {
    Wildcard,
    Literal(Literal),
    Variable(String),
    Variant {
        enum_name: Option<String>,
        name: String,
        subpatterns: Vec<Pattern>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Literal {
    Int(i64),
    Float(f64),
    String(String),
    Bool(bool),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Mod,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UnaryOp {
    Not,
    Neg,
}
