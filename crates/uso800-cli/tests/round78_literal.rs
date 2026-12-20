//! Round 78 の CLI: B61。幅に入らない整数のリテラル（9 bits で `300` など）が、「反例なし」を黙って作る。
//! 桁あふれの警告（E0333）は、`plus`・`minus`・`mul`・`sum` だけを見ていたので、リテラルのせいで見落とした反例は警告されなかった。

use std::process::Command;

use serde_json::Value;

fn tmp(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("uso800-r78-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let p = dir.join(format!("{n}-{name}"));
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn json_of(args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_uso800"))
        .args(args)
        .output()
        .unwrap();
    let o = String::from_utf8(out.stdout).unwrap();
    let v: Value = serde_json::from_str(&o).unwrap_or_else(|x| panic!("{x}: {o}"));
    v["results"][0].clone()
}

fn codes(v: &Value) -> Vec<String> {
    v["diagnostics"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|d| d["code"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

const SPEC_BIG: &str =
    "sig C { n: one Int }\nassert Never { all c: C | c.n >= 300 }\ncheck Never for 2 C, 9 bits\n";

/// 9 bits（-256〜255）に入らない `300` を使う「反例なし」には、幅を上げれば反例が出ると警告する。
#[test]
fn literal_outside_width_warns() {
    let f = tmp("big.uso", SPEC_BIG);
    let v = json_of(&["check", &f, "--all", "--json"]);
    assert_eq!(v["status"], "ok", "{v}");
    let c = codes(&v);
    assert!(c.contains(&"E0333".to_string()), "{c:?}");
    let msg = v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == "E0333")
        .unwrap()["message"]
        .to_string();
    assert!(msg.contains("リテラル"), "{msg}");
}

/// 幅に入るリテラルでは、警告を足さない。
#[test]
fn literal_inside_width_is_quiet() {
    let f = tmp(
        "small.uso",
        "sig C { n: one Int }\nassert Never { all c: C | c.n >= 100 }\ncheck Never for 2 C, 9 bits\n",
    );
    let v = json_of(&["check", &f, "--all", "--json"]);
    assert!(!codes(&v).contains(&"E0333".to_string()), "{v}");
}

/// 幅に入るリテラルで「反例なし」になるときは、幅を上げて反例が出ても警告しない（リテラルが桁あふれしないため）。
#[test]
fn literal_inside_width_holding_is_quiet() {
    let f = tmp(
        "hold.uso",
        "sig C { n: one Int }\nassert Always { all c: C | c.n <= 255 }\ncheck Always for 2 C, 9 bits\n",
    );
    let v = json_of(&["check", &f, "--all", "--json"]);
    assert_eq!(v["status"], "ok", "{v}");
    assert!(!codes(&v).contains(&"E0333".to_string()), "{v}");
}
