mod common;

use common::{assert_parity_str, compile_to_ir, make_temp_dir};
use nokymac::runtime::bytecode::{BytecodeCompiler, BytecodeVm};
use nokymac::runtime::vm::{VirtualMachine, VmLimits};
use std::fs;

#[test]
fn test_vectores_oficiales_nist_sha256_y_rfc4231_hmac() {
    let source = r#"
        fn main() -> String {
            let h_empty = sha256("")
            let h_abc = sha256("abc")
            let h_long = sha256("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")
            let mac = hmac_sha256("Jefe", "what do ya want for nothing?")

            let ok1 = constant_time_eq(h_empty, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
            let ok2 = constant_time_eq(h_abc, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
            let ok3 = constant_time_eq(h_long, "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1")
            let ok4 = constant_time_eq(mac, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843")

            if ok1 and ok2 and ok3 and ok4 {
                return "NIST_RFC_OK"
            }
            return "FAIL"
        }
    "#;

    assert_parity_str(source, "NIST_RFC_OK");
}

#[test]
fn test_sobre_criptografico_bloquea_intruso_mitm_y_replay_entre_agentes() {
    let source = r#"
        task agente_honesto(ch: Channel[String], secreto: String) {
            let s1 = seal_envelope(secreto, "agente:alfa", 1, "ORDEN=TRANSFERIR:100")
            let s2 = seal_envelope(secreto, "agente:alfa", 2, "ORDEN=CONFIRMAR")
            send(ch, s1)
            send(ch, s2)
        }

        task agente_intruso(ch: Channel[String], sobre_capturado: String) {
            // 1. Intento MITM: altera el payload sin conocer la clave secreta
            let falsificado = sobre_capturado + "000"
            send(ch, falsificado)
            // 2. Intento Replay: reenvía un sobre legítimo pero con secuencia antigua (seq=1)
            send(ch, sobre_capturado)
        }

        fn main() -> String {
            let secreto = "clave-maestra-enjambre-2026"
            let ch: Channel[String] = channel()
            let sobre_seq1 = seal_envelope(secreto, "agente:alfa", 1, "ORDEN=TRANSFERIR:100")

            sync {
                spawn agente_honesto(ch, secreto)
            }

            let m1 = recv(ch)
            let m2 = recv(ch)

            sync {
                spawn agente_intruso(ch, sobre_seq1)
            }
            let m3 = recv(ch)
            let m4 = recv(ch)

            let mut aceptados = 0
            let mut bloqueados_firma = 0
            let mut bloqueados_replay = 0
            let mut min_seq = 1

            let lote = [m1, m2, m3, m4]
            let mut i = 0
            while i < lote.length {
                match verify_envelope(secreto, lote[i], min_seq) {
                    EnvelopeResult::Verified(emisor, seq, carga) => {
                        aceptados = aceptados + 1
                        min_seq = seq + 1
                    }
                    EnvelopeResult::Rejected(motivo) => {
                        if motivo == "firma_invalida_posible_intruso" {
                            bloqueados_firma = bloqueados_firma + 1
                        } else if motivo == "replay_detectado_secuencia_antigua" {
                            bloqueados_replay = bloqueados_replay + 1
                        }
                    }
                }
                i = i + 1
            }

            return "ok=" + to_string(aceptados) + ",mitm=" + to_string(bloqueados_firma) + ",replay=" + to_string(bloqueados_replay)
        }
    "#;

    assert_parity_str(source, "ok=2,mitm=1,replay=1");
}

#[test]
fn test_capacidades_fscap_netcap_atenuacion_y_bloqueo_escalada() {
    let dir = make_temp_dir("caps");
    let root_str = dir.to_str().unwrap();

    let ok_source = r#"
        fn main(root_cap: FsCap, net_padre: NetCap) -> Int {
            let sub_cap = fs_narrow(root_cap, "agente_b")
            let ro_cap = fs_readonly(sub_cap)

            let net_hijo = net_narrow(net_padre, ["127.0.0.1:8080"])

            if not fs_is_readonly(root_cap) and fs_is_readonly(ro_cap) and net_allows(net_hijo, "127.0.0.1:8080") and not net_allows(net_hijo, "api.nokyma.internal:443") {
                return 1
            }
            return 0
        }
        "#;
    let (ir_res, bc_res, _) = common::run_both_vms(
        ok_source,
        vec![
            common::host_fs_cap(root_str),
            common::host_net_cap(&["127.0.0.1:8080", "api.nokyma.internal:443"]),
        ],
    );
    assert!(matches!(ir_res, Ok(nokymac::runtime::vm::Value::Int(1))));
    assert!(matches!(bc_res, Ok(nokymac::runtime::vm::Value::Int(1))));

    // Intento de escape con '..' en fs_narrow debe fallar
    let escape_fs = r#"
        fn main(root_cap: FsCap) -> Int {
            let mal = fs_narrow(root_cap, "../etc")
            return 0
        }
        "#;
    common::assert_runtime_err_with_args(
        escape_fs,
        vec![common::host_fs_cap(root_str)],
        "Violación FsCap",
    );

    // Intento de escalada de privilegios en net_narrow hacia un dominio no autorizado
    let escalate_net = r#"
        fn main(padre: NetCap) -> Int {
            let intruso = net_narrow(padre, ["attacker.evil:9999"])
            return 0
        }
    "#;
    common::assert_runtime_err_with_args(
        escalate_net,
        vec![common::host_net_cap(&["127.0.0.1:8080"])],
        "Violación NetCap",
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_presupuestos_vm_fuel_cpu_hilos_y_cuota_memoria() {
    // 1. Bucle infinito detenido deterministamente por max_steps (tanto en main como en hilo spawn)
    let infinite_spawn = r#"
        task bucle_malicioso(semilla: Int) {
            let mut x = semilla
            while true {
                x = x + 1
            }
        }

        fn main() -> Int {
            sync {
                spawn bucle_malicioso(1)
            }
            return 0
        }
    "#;

    let ir = compile_to_ir(infinite_spawn).expect("Debe compilar");
    let main_fn = ir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .unwrap()
        .clone();
    let strict_fuel = VmLimits {
        max_steps: Some(250),
        max_collection_items: None,
        ..VmLimits::default()
    };

    let mut ir_vm = VirtualMachine::new(&ir).with_limits(strict_fuel);
    let ir_err = ir_vm.execute_function(&main_fn, vec![]).unwrap_err();
    assert!(
        ir_err.contains("PRESUPUESTO VM EXCEDIDO"),
        "IR err: {}",
        ir_err
    );

    let compiled = BytecodeCompiler::compile_module(&ir).unwrap();
    let mut bc_vm = BytecodeVm::new(compiled).with_limits(strict_fuel);
    let bc_err = bc_vm.execute_function("main", vec![]).unwrap_err();
    assert!(
        bc_err.contains("PRESUPUESTO VM EXCEDIDO"),
        "BC err: {}",
        bc_err
    );

    // 2. Bomba de memoria (List.push sin fin) detenida por max_collection_items
    let memory_bomb = r#"
        fn main() -> Int {
            let mut datos: List[Int] = []
            let mut i = 0
            while i < 1000 {
                datos.push(i)
                i = i + 1
            }
            return datos.length
        }
    "#;

    let ir_mem = compile_to_ir(memory_bomb).unwrap();
    let compiled_mem = BytecodeCompiler::compile_module(&ir_mem).unwrap();
    let mut bc_mem = BytecodeVm::new(compiled_mem).with_limits(VmLimits {
        max_steps: Some(50_000),
        max_collection_items: Some(32),
        ..VmLimits::default()
    });
    let mem_err = bc_mem.execute_function("main", vec![]).unwrap_err();
    assert!(
        mem_err.contains("CUOTA DE MEMORIA VM EXCEDIDA"),
        "Mem err: {}",
        mem_err
    );
}
