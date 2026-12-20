//! Round 77（B60。ある事例の検査。（非公開の事例） の U1）:
//! `uso800 trace` で、操作の更新の式（`S.x' = mul[S.x, 100]` など）の整数の演算が、ログの `bits` の幅からあふれたとき、
//! 「次の状態が更新の式と合いません」としか言わなかった。ログの値は正しく、式の値が（桁あふれで）決まらないだけなのに、
//! 仕様かログのどちらが間違っているか分からず、原因（幅が足りない）に気づけなかった。
//! 直し: 桁あふれのせいで決まらない更新に、そのことと直し方（幅を上げる・途中の積が収まる形に直す）を足す。
//! JSON には `candidates[].overflowed_updates`（桁あふれで決まらなかった更新の式）を足した。判定は変えない。

use std::process::Command;

fn run(args: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    (
        format!(
            "{}{}",
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap()
        ),
        out.status.code().unwrap_or(-1),
    )
}

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r77-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

const SPEC: &str =
    "one sig S { var x: one Int }\ninit { S.x = 1 }\naction grow { S.x' = mul[S.x, 20] }\n";
// 6 bits は -32〜31。1 → 20 は収まるが、20 → 400 はあふれる（ログの 3 つめの値 30 は、式の値が決まらないので合わない）
const LOG_OVERFLOW: &str = r#"{"bits":6,"sigs":{},"static":{},"states":[{"S.x":[["S",1]]},{"S.x":[["S",20]]},{"S.x":[["S",30]]}]}"#;
const LOG_FIT: &str =
    r#"{"bits":6,"sigs":{},"static":{},"states":[{"S.x":[["S",1]]},{"S.x":[["S",20]]}]}"#;

#[test]
fn overflowed_update_says_so_and_how_to_fix() {
    let f = tmp("grow.uso", SPEC);
    let l = tmp("grow_overflow.json", LOG_OVERFLOW);
    let (all, code) = run(&["trace", &f, &l, "--plain"]);
    assert_ne!(code, 0, "{all}");
    assert!(all.contains("更新の式と合いません"), "{all}");
    // 桁あふれが原因だと言う
    assert!(all.contains("桁あふれ"), "{all}");
    assert!(all.contains("6 bits"), "{all}");
    // 直し方（幅を上げる・式を直す）
    assert!(all.contains("bits"), "{all}");
}

#[test]
fn overflowed_update_is_in_the_json() {
    let f = tmp("grow_json.uso", SPEC);
    let l = tmp("grow_overflow_json.json", LOG_OVERFLOW);
    let (all, _) = run(&["trace", &f, &l, "--json"]);
    assert!(all.contains("\"overflowed_updates\""), "{all}");
    assert!(all.contains("mul[S.x, 20]"), "{all}");
}

#[test]
fn a_plain_mismatch_does_not_blame_overflow() {
    // 値が合わないだけ（桁あふれしていない）更新には、桁あふれの説明を足さない
    let f = tmp(
        "grow_plain.uso",
        "one sig S { var x: one Int }\ninit { S.x = 1 }\naction grow { S.x' = plus[S.x, 1] }\n",
    );
    let l = tmp("grow_plain.json", LOG_FIT);
    let (all, code) = run(&["trace", &f, &l, "--plain"]);
    assert_ne!(code, 0, "{all}");
    assert!(all.contains("更新の式と合いません"), "{all}");
    assert!(!all.contains("桁あふれ"), "{all}");
    let (j, _) = run(&["trace", &f, &l, "--json"]);
    assert!(!j.contains("overflowed_updates"), "{j}");
}

#[test]
fn a_fitting_update_still_conforms() {
    let f = tmp("grow_fit.uso", SPEC);
    let l = tmp("grow_fit.json", LOG_FIT);
    let (all, code) = run(&["trace", &f, &l, "--plain"]);
    assert_eq!(code, 0, "{all}");
}
