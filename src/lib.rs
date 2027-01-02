//! # `nokymac` — Compilador, Runtime Perceus y Servidor MCP del Lenguaje AI-First **Nokyma**
//!
//! `nokymac` implementa el pipeline completo de compilación, análisis estático de contratos y memoria lineal,
//! máquina virtual de bytecode y herramientas de introspección para agentes LLM.
//!
//! ## Arquitectura del Pipeline
//!
//! 1. **[`frontend`]**: Tokenizador ([`frontend::lexer`]), cargador determinista multi-módulo ([`frontend::loader`])
//!    y parser recursivo descendente LL(1) ([`frontend::parser`]) con soporte nativo para `///` doc-comments.
//! 2. **[`semantic`]**: Verificador de tipos ([`semantic::typecheck::TypeChecker`]), interfaces con herencia Liskov
//!    de contratos (`requires`/`ensures`), linealidad estricta (`unique`/`borrow`) y aislamiento *Share-Nothing*.
//! 3. **[`ir`]**: Representación intermedia ([`ir::IrModule`]) y pase de conteo de referencias sin recolector
//!    de basura **Perceus** ([`ir::perceus::PerceusPass`]), responsable tanto de reutilización *in-place* en [`stdlib::tensor`]
//!    como del `ROLLBACK` automático en `Drop` sobre transacciones `PgTx` y `KvTx`.
//! 4. **[`runtime`]**: Compilador y máquina virtual de pila [`runtime::bytecode::BytecodeVm`] con presupuestos
//!    deterministas ([`runtime::vm::VmLimits`]) y paridad 100% con el evaluador IR de referencia ([`runtime::vm::VirtualMachine`]).
//! 5. **[`stdlib`]**: Más de 120 primitivas Zero-Trust confinadas por capacidades (`FsCap`, `NetCap`, `EnvCap`, `ConfigCap`,
//!    `PgCap`, `MongoCap`, `QueueCap`, `SftpCap`, `EmailCap`) documentadas en [`stdlib::docs_catalog`].
//! 6. **[`mcp`] y [`docgen`]**: Servidor oficial Model Context Protocol (JSON-RPC 2.0 `stdio`) y generador
//!    automático de portales HTML, especificaciones OpenAPI 3.1 y corpus de entrenamiento JSONL para LLMs.
//!
//! ## Ejemplo Completo: Compilar y Ejecutar Código Nokyma desde Rust
//!
//! ```rust
//! use nokymac::frontend::{lexer, parser};
//! use nokymac::ir::{lower, perceus};
//! use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
//! use nokymac::runtime::vm::Value;
//! use nokymac::semantic::typecheck::TypeChecker;
//!
//! let source = r#"
//! type Positivo = Int where value > 0
//!
//! fn triplicar(x: Positivo) -> Int
//!     ensures result > x
//! {
//!     return x * 3
//! }
//!
//! fn main() -> Int {
//!     return 14 |> triplicar
//! }
//! "#;
//!
//! let tokens = lexer::tokenize(source).expect("tokenización válida");
//! let ast = parser::Parser::new(tokens).parse_program().expect("AST válido");
//!
//! let mut checker = TypeChecker::new();
//! checker.check_program(&ast).expect("chequeo estático superado");
//!
//! let mut lowerer = lower::LoweringContext::new();
//! let mut ir = lowerer.lower_program(&ast);
//! perceus::PerceusPass::transform_module(&mut ir);
//!
//! let compiled = BytecodeCompiler::compile_module(&ir).expect("bytecode válido");
//! let mut vm = BytecodeVm::new(compiled);
//! let res = vm.execute_function("main", vec![]).expect("ejecución exitosa");
//! assert!(matches!(res, Value::Int(42)));
//! ```
//!
//! ## Ejemplo: Introspección AI-First de Contratos y Capacidades
//!
//! ```rust
//! use nokymac::frontend::{lexer, parser};
//! use nokymac::mcp::inspect_program;
//!
//! let src = r#"
//! /// Suma segura sin efectos laterales.
//! fn sumar(a: Int, b: Int) -> Int { return a + b }
//! "#;
//! let tokens = lexer::tokenize(src).unwrap();
//! let prog = parser::Parser::new(tokens).parse_program().unwrap();
//! let manifest = inspect_program("math.nk", &prog);
//! assert!(manifest.pure_computation);
//! assert!(manifest.capabilities_required.is_empty());
//! ```

pub mod codegen;
pub mod context;
pub mod diagnostics;
pub mod docgen;
pub mod eval;
pub mod fmt;
pub mod i18n;
pub mod lsp;
pub mod mcp;
pub mod migrate;
pub mod pkg;
pub mod repair;
pub mod repro;
pub mod sandbox;
pub mod scaffold;
pub mod stdlib;
pub mod test_runner;
pub mod wasm_policy;

/// Análisis léxico, carga de módulos `import` y árbol sintáctico abstracto (AST).
pub mod frontend {
    pub mod ast;
    pub mod lexer;
    pub mod loader;
    pub mod parser;
}

/// Verificación estática de tipos, interfaces Liskov, linealidad `unique`/`borrow` y concurrencia *Share-Nothing*.
pub mod semantic {
    pub mod try_protocol;
    pub mod typecheck;
}

pub mod ir;

/// Motores de ejecución: `BytecodeVm` de producción y `VirtualMachine` IR de referencia.
pub mod runtime {
    pub mod bytecode;
    pub mod vm;
}
