mod common;

use common::run_both_vms;
use nokymac::runtime::vm::Value;

#[test]
fn test_nokyma_i18n_money_dates_plurals_and_clock_cap_in_both_vms() {
    let src = r#"
fn main() -> String {
    let clk = clock_fixed(1764860356000)
    let now_ms = clock_now_ms(clk)
    let iso = i18n_format_iso8601(now_ms, "Europe/Madrid")

    let base = money_parse("100.00", "EUR")
    let with_vat = money_mul(base, "1.21")
    let fmt_es = money_format("es-ES", with_vat, "symbol")
    let jpy = money_convert(base, "162.5", "JPY")
    let fmt_ja = money_format("ja-JP", jpy, "symbol")

    let d_es = i18n_format_date("es-ES", now_ms, "Europe/Madrid", "long")
    let msg = i18n_format_message("en-US", "{n, plural, one {# pet} other {# pets}}", "{\"n\":3}")
    let neg = i18n_negotiate_lang("fr-CA;q=0.9, es;q=0.8", ["en", "es", "fr"], "en")
    let col = i18n_collate_cmp("es", "nube", "ñandú")
    let folded = i18n_fold_diacritics("Niño")

    return iso + "|" + fmt_es + "|" + fmt_ja + "|" + d_es + "|" + msg + "|" + neg + "|" + to_string(col) + "|" + folded
}
"#;
    let (bc, ir, _stats) = run_both_vms(src, vec![]);
    let res = bc.expect("i18n stdlib should run on Bytecode VM");
    let res_ir = ir.expect("i18n stdlib should run on IR VM");
    let (Value::String(out), Value::String(out_ir)) = (res, res_ir) else {
        panic!("expected String from both VMs");
    };
    assert_eq!(out, out_ir, "Bytecode VM and IR VM must match 100%");
    assert!(
        out.contains("2025-12-04") || out.contains("+01:00"),
        "iso: {}",
        out
    );
    assert!(out.contains("121,00\u{a0}€"), "fmt_es: {}", out);
    assert!(out.contains("￥16,250"), "fmt_ja: {}", out);
    assert!(out.contains("3 pets"), "msg: {}", out);
    assert!(out.contains("|fr|-1|Nino"), "tail: {}", out);
}
