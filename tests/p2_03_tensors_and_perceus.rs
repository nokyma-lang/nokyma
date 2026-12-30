mod common;

use common::{
    assert_compile_err, assert_parity_int, assert_parity_str, assert_runtime_err, compile_to_ir,
};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::VmLimits;

#[test]
fn test_algebra_matricial_matmul_transpuesta_identidad_y_dot() {
    let source = r#"
        fn main() -> String {
            // A (2x3) = [[1, 2, 3], [4, 5, 6]]
            let a = matrix_from_list(2, 3, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0])
            // B (3x2) = [[7, 8], [9, 10], [11, 12]]
            let b = matrix_from_list(3, 2, [7.0, 8.0, 9.0, 10.0, 11.0, 12.0])

            // C = A * B = [[58, 64], [139, 154]], suma = 415
            let c = matrix_matmul(a, b)
            let id = matrix_identity(2)
            let c2 = matrix_matmul(c, id)

            let bt = matrix_transpose(b)
            let prod_punto = matrix_dot(a, bt)

            let r00 = to_int(matrix_get(c2, 0, 0))
            let r11 = to_int(matrix_get(c2, 1, 1))
            let suma = to_int(matrix_sum(c2))

            return to_string(c2.length) + ":" + to_string(r00) + ":" + to_string(r11) + ":" + to_string(suma) + ":" + to_string(to_int(prod_punto))
        }
    "#;

    // a = [1,2,3, 4,5,6], bt = [[7,9,11],[8,10,12]] -> dot = 1*7+2*9+3*11 + 4*8+5*10+6*12 = 58 + 154 = 212
    assert_parity_str(source, "4:58:154:415:212");
}

#[test]
fn test_perceus_reutiliza_buffer_in_place_sin_realojar() {
    let source = r#"
        fn main() -> Int {
            let bias = matrix_fill(2, 2, -5.0)
            let m = matrix_from_list(2, 2, [1.0, 4.0, 6.0, 10.0])
            // Cada etapa consume `unique Matrix` con MoveVar: el buffer Vec<f64> se reutiliza 4 veces in-place
            let out = m
                |> matrix_scale(2.0)
                |> matrix_add(bias)
                |> matrix_relu
                |> matrix_set(0, 0, 100.0)

            // m*2 = [2, 8, 12, 20] -> +(-5) = [-3, 3, 7, 15] -> relu = [0, 3, 7, 15] -> set(0,0,100) = [100, 3, 7, 15] -> sum = 125
            return to_int(matrix_sum(out))
        }
    "#;

    let stats = assert_parity_int(source, 125);
    assert!(
        stats.in_place_reuses >= 4,
        "Perceus debía reutilizar el buffer de Matrix al menos 4 veces in-place, obtuvo {}",
        stats.in_place_reuses
    );
}

#[test]
fn test_inferencia_matricial_concurrente_share_nothing_entre_hilos() {
    let source = r#"
        task evaluar_lote(salida: Channel[Float], unique x: Matrix, unique w: Matrix, unique sesgo: Matrix) {
            let z = matrix_matmul(x, w)
            let activacion = z |> matrix_add(sesgo) |> matrix_relu
            send(salida, matrix_sum(activacion))
        }

        fn main() -> Int {
            let ch: Channel[Float] = channel()

            let x1 = matrix_from_list(1, 3, [1.0, 2.0, 3.0])
            let w1 = matrix_from_list(3, 2, [1.0, -1.0, 2.0, 0.0, 1.0, 1.0])
            let b1 = matrix_from_list(1, 2, [-2.0, -5.0])

            let x2 = matrix_from_list(1, 3, [2.0, 0.0, 4.0])
            let w2 = matrix_from_list(3, 2, [1.0, 2.0, 0.0, 1.0, 1.0, 1.0])
            let b2 = matrix_from_list(1, 2, [0.0, -2.0])

            sync {
                spawn evaluar_lote(ch, x1, w1, b1)
                spawn evaluar_lote(ch, x2, w2, b2)
            }

            let r1 = recv(ch)
            let r2 = recv(ch)
            return to_int(r1 + r2)
        }
    "#;

    // Lote 1: x1*w1 = [1+4+3, -1+0+3] = [8, 2] -> +b1 = [6, -3] -> relu = [6, 0] -> sum = 6
    // Lote 2: x2*w2 = [2+0+4, 4+0+4] = [6, 8] -> +b2 = [6, 6] -> relu = [6, 6] -> sum = 12
    // Total = 18
    assert_parity_int(source, 18);
}

#[test]
fn test_matrix_errores_linealidad_dimensiones_y_cuota_memoria() {
    // 1. Use-after-move estático sobre unique Matrix
    let bad_move = r#"
        fn main() -> Float {
            let m = matrix_zeros(2, 2)
            let m2 = matrix_scale(m, 3.0)
            return matrix_sum(m) + matrix_sum(m2)
        }
    "#;
    assert_compile_err(bad_move, "use-after-move");

    // 2. Dimensiones incompatibles en matmul
    let bad_dims = r#"
        fn main() -> Float {
            let a = matrix_zeros(2, 3)
            let b = matrix_zeros(4, 2)
            let c = matrix_matmul(a, b)
            return matrix_sum(c)
        }
    "#;
    assert_runtime_err(bad_dims, "dimensiones incompatibles");

    // 3. Bomba de memoria con matriz gigante bloqueada por VmLimits
    let huge_matrix = r#"
        fn main() -> Int {
            let m = matrix_zeros(1000, 1000)
            return m.length
        }
    "#;
    let ir = compile_to_ir(huge_matrix).unwrap();
    let compiled = BytecodeCompiler::compile_module(&ir).unwrap();
    let mut vm = BytecodeVm::new(compiled).with_limits(VmLimits {
        max_steps: Some(10_000),
        max_collection_items: Some(4096),
        ..VmLimits::default()
    });
    let err = vm.execute_function("main", vec![]).unwrap_err();
    assert!(err.contains("CUOTA DE MEMORIA VM EXCEDIDA"), "err: {}", err);
}
