//! Compilador de Bytecode lineal, desensamblador determinista y máquina virtual de pila [`BytecodeVm`].
//!
//! Traduce [`crate::ir::IrModule`] a instrucciones compactas ([`OpCode`]) con saltos resueltos,
//! tablas de constantes y estadísticas de memoria Perceus (`MemoryStats`).
//!
//! ## Ejemplo: Compilar y Desensamblar un Módulo Nokyma
//!
//! ```rust
//! use nokymac::frontend::{lexer, parser};
//! use nokymac::ir::{lower, perceus};
//! use nokymac::runtime::bytecode::{disassemble, BytecodeCompiler};
//!
//! let tokens = lexer::tokenize("fn main() -> Int { return 2 + 3 }").unwrap();
//! let ast = parser::Parser::new(tokens).parse_program().unwrap();
//! let mut ir = lower::LoweringContext::new().lower_program(&ast);
//! perceus::PerceusPass::transform_module(&mut ir);
//! let compiled = BytecodeCompiler::compile_module(&ir).unwrap();
//! let asm = disassemble(&compiled);
//! assert!(asm.contains("fn main"));
//! assert!(asm.contains("BINARY Add"));
//! ```

pub mod compiler;
pub mod opcodes;
pub mod vm;

pub use compiler::BytecodeCompiler;
pub use opcodes::{CompiledFunction, CompiledModule, OpCode, disassemble};
pub use vm::BytecodeVm;
