mod common;

use common::{assert_parity_int, assert_parity_str, compile_to_ir, make_temp_dir};
use nokymac::codegen::{compile_native_binary, emit_c11_program};
use std::process::Command;

#[test]
fn test_aot_especializacion_escalar_contratos_y_paridad_triple_elf() {
    let src = r#"
type Positivo = Int where value > 0

fn fib(n: Int) -> Int
    requires n >= 0
{
    if n <= 1 {
        return n
    }
    return fib(n - 1) + fib(n - 2)
}

fn collatz_pasos(inicio: Positivo) -> Int
    ensures result >= 0
{
    let mut x = inicio
    let mut pasos = 0
    while x > 1 {
        if x % 2 == 0 {
            x = x / 2
        } else {
            x = x * 3 + 1
        }
        pasos = pasos + 1
    }
    return pasos
}

fn main() -> Int {
    return fib(20) + collatz_pasos(27)
}
"#;
    // 1. Verificar paridad IR VM == Bytecode VM (fib(20)=6765, collatz(27)=111 -> 6876)
    assert_parity_int(src, 6876);

    // 2. Verificar que el emisor C11 generó las funciones escalares desempacadas `nk_raw_*`
    let ir = compile_to_ir(src).expect("IR válido");
    let c_code = emit_c11_program(&ir).expect("Emisión C11 exitosa");
    assert!(
        c_code.contains("static int64_t nk_raw_fib(int64_t")
            || c_code.contains("static inline int64_t nk_raw_fib(int64_t"),
        "fib debe especializarse a int64_t nativo sin boxing"
    );
    assert!(
        c_code.contains("static int64_t nk_raw_collatz_5fpasos(int64_t")
            || c_code.contains("static inline int64_t nk_raw_collatz_5fpasos(int64_t"),
        "collatz_pasos debe especializarse a int64_t nativo"
    );

    // 3. Compilar a binario ELF nativo (-O3 -march=native) y verificar salida idéntica
    let dir = make_temp_dir("aot_scalar");
    let bin_path = dir.join("bench_scalar");
    compile_native_binary(&ir, &bin_path, None).expect("Compilación gcc -O3 exitosa");

    let out = Command::new(&bin_path)
        .output()
        .expect("Ejecución nativa ELF");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "6876");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_aot_adts_match_interfaces_listas_y_matrix_simd_perceus_in_place() {
    let src = r#"
type Respuesta = Exito(String, Int) | Fallo(String)

interface Calculador {
    fn transformar(borrow self: Self, base: Int) -> Int
        requires base > 0
}

struct Multiplicador { factor: Int }

impl Calculador for Multiplicador {
    fn transformar(borrow self: Self, base: Int) -> Int {
        return base * self.factor
    }
}

fn evaluar_pipeline_matricial() -> Float {
    let m0 = matrix_from_list(2, 2, [-2.0, 3.0, 4.0, -1.0])
    // Cadena lineal unique: Perceus inyecta MoveVar -> reutilización in-place del mismo buffer double*!
    let m1 = m0 |> matrix_relu |> matrix_scale(2.0)
    let id = matrix_identity(2)
    let m2 = matrix_add(m1, id)
    let prod = matrix_matmul(m2, m2)
    return matrix_sum(prod)
}

fn main() -> String {
    let calc = Multiplicador { factor: 3 }
    let mut xs: List[Int] = [10, 20]
    xs.push(calc.transformar(4))

    let r = Respuesta::Exito("OK", xs[0] + xs[1] + xs[2])
    let texto = match r {
        Respuesta::Exito(tag, total) => tag + ":" + to_string(total),
        Respuesta::Fallo(err) => err,
    }
    let suma_mat = evaluar_pipeline_matricial()
    return texto + "|MAT=" + to_string(suma_mat)
}
"#;
    // m0 -> relu: [0, 3; 4, 0] -> scale(2): [0, 6; 8, 0] -> +I: [1, 6; 8, 1]
    // prod = [1,6;8,1]^2 = [49, 12; 16, 49] -> sum = 126
    assert_parity_str(src, "OK:42|MAT=126");

    let ir = compile_to_ir(src).unwrap();
    let dir = make_temp_dir("aot_matrix");
    let bin_path = dir.join("aot_matrix_bin");
    compile_native_binary(&ir, &bin_path, None).expect("Compilación nativa Matrix SIMD");

    let out = Command::new(&bin_path)
        .env("NOKYMA_AOT_STATS", "1")
        .output()
        .expect("Ejecución binario nativo");
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "OK:42|MAT=126"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("in_place_reuses=3"),
        "El binario nativo AOT debe reutilizar el buffer Matrix 3 veces in-place vía Perceus, stderr: {}",
        stderr
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_aot_violacion_contrato_aborta_con_codigo_2_y_cli_build() {
    let src_bad = r#"
fn dividir_positivo(a: Int, b: Int) -> Int
    requires b > 0
{
    return a / b
}

fn main() -> Int {
    return dividir_positivo(10, 0)
}
"#;
    let dir = make_temp_dir("aot_cli");
    let nk_file = dir.join("bad_contract.nk");
    let bin_file = dir.join("bad_contract_bin");
    std::fs::write(&nk_file, src_bad).unwrap();

    let build_out = Command::new(env!("CARGO_BIN_EXE_nokymac"))
        .args([
            "build",
            "--native",
            "-o",
            bin_file.to_str().unwrap(),
            nk_file.to_str().unwrap(),
        ])
        .output()
        .expect("CLI nokymac build");
    assert!(
        build_out.status.success(),
        "nokymac build falló: {}",
        String::from_utf8_lossy(&build_out.stderr)
    );

    let run_bad = Command::new(&bin_file).output().unwrap();
    assert_eq!(run_bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&run_bad.stderr).contains("Violación de contrato AOT"));

    let _ = std::fs::remove_dir_all(&dir);
}
