//! JSON の入力（ログ・部分ログ・並行のログ・ITF・写像・テーマ・MCP の引数）の変異。

use serde_json::{Map, Number, Value, json};

use crate::mutate::mutate_bytes;
use crate::rng::Rng;

/// 型を変える・端の値にするための値。
pub fn weird_value(rng: &mut Rng, keys: &[String]) -> Value {
    match rng.below(20) {
        0 => Value::Null,
        1 => json!(true),
        2 => json!(false),
        3 => json!(0),
        4 => json!(-1),
        5 => json!(1.5),
        6 => json!(i64::MAX),
        7 => json!(i64::MIN),
        8 => json!(u64::MAX),
        9 => Value::Number(Number::from_f64(1e308).unwrap_or_else(|| Number::from(0))),
        10 => json!(""),
        11 => json!("x"),
        12 => json!("日本語"),
        13 => json!("a".repeat(100_000)),
        14 => json!([]),
        15 => json!({}),
        16 => {
            let mut v = json!([]);
            for _ in 0..*rng.pick(&[10usize, 100, 1000]) {
                v = json!([v]);
            }
            v
        }
        17 => {
            let mut v = json!({});
            for _ in 0..*rng.pick(&[10usize, 100, 1000]) {
                v = json!({"a": v});
            }
            v
        }
        18 if !keys.is_empty() => json!(rng.pick(keys)),
        _ => json!([[], [[]], [null], [1, "a"]]),
    }
}

fn collect_keys(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                if !out.contains(k) && out.len() < 200 {
                    out.push(k.clone());
                }
                collect_keys(x, out);
            }
        }
        Value::Array(a) => {
            for x in a {
                collect_keys(x, out);
            }
        }
        Value::String(s) if out.len() < 200 && s.len() < 40 && !out.contains(s) => {
            out.push(s.clone());
        }
        _ => {}
    }
}

fn count_nodes(v: &Value) -> usize {
    match v {
        Value::Object(m) => 1 + m.values().map(count_nodes).sum::<usize>(),
        Value::Array(a) => 1 + a.iter().map(count_nodes).sum::<usize>(),
        _ => 1,
    }
}

/// 前順で `n` 番目のノードに `f` をかける。
fn visit(v: &mut Value, n: &mut usize, f: &mut dyn FnMut(&mut Value)) -> bool {
    if *n == 0 {
        f(v);
        return true;
    }
    *n -= 1;
    match v {
        Value::Object(m) => {
            for x in m.values_mut() {
                if visit(x, n, f) {
                    return true;
                }
            }
        }
        Value::Array(a) => {
            for x in a.iter_mut() {
                if visit(x, n, f) {
                    return true;
                }
            }
        }
        _ => {}
    }
    false
}

/// 構造を保った変異を 1 つ。
pub fn mutate_value(rng: &mut Rng, root: &mut Value) {
    let mut keys = Vec::new();
    collect_keys(root, &mut keys);
    let total = count_nodes(root);
    let mut target = rng.below(total);
    let op = rng.below(9);
    let wv = weird_value(rng, &keys);
    let extra_key = if keys.is_empty() {
        "k".to_string()
    } else {
        rng.pick(&keys).clone()
    };
    let r1 = rng.next_u64() as usize;
    let r2 = rng.next_u64() as usize;
    let mut f = |v: &mut Value| match op {
        0 | 1 => *v = wv.clone(),
        2 => match v {
            Value::Object(m) if !m.is_empty() => {
                let k = m.keys().nth(r1 % m.len()).cloned().unwrap_or_default();
                m.remove(&k);
            }
            Value::Array(a) if !a.is_empty() => {
                a.remove(r1 % a.len());
            }
            _ => *v = Value::Null,
        },
        3 => match v {
            Value::Array(a) if !a.is_empty() => {
                let x = a[r1 % a.len()].clone();
                let times = 1 + r2 % 50;
                for _ in 0..times {
                    a.push(x.clone());
                }
            }
            Value::Object(m) => {
                m.insert(extra_key.clone(), wv.clone());
            }
            _ => {}
        },
        4 => {
            // 配列と値の入れ替え（型を変える）
            *v = match v.take() {
                Value::Array(a) => Value::Object(
                    a.into_iter()
                        .enumerate()
                        .map(|(i, x)| (i.to_string(), x))
                        .collect::<Map<_, _>>(),
                ),
                Value::Object(m) => Value::Array(m.into_values().collect()),
                x => Value::Array(vec![x]),
            };
        }
        5 => {
            // キーの付け替え
            if let Value::Object(m) = v
                && !m.is_empty()
            {
                let k = m.keys().nth(r1 % m.len()).cloned().unwrap_or_default();
                if let Some(x) = m.remove(&k) {
                    m.insert(extra_key.clone(), x);
                }
            }
        }
        6 => {
            // 数を端に
            if let Value::Number(_) = v {
                *v = wv.clone();
            } else if let Value::String(s) = v {
                s.push_str(&extra_key);
            }
        }
        7 => {
            // 配列の並べ替え
            if let Value::Array(a) = v
                && a.len() > 1
            {
                let n = a.len();
                a.swap(r1 % n, r2 % n);
            }
        }
        _ => {
            // 文字列を端に
            if let Value::String(s) = v {
                *s = match r1 % 6 {
                    0 => String::new(),
                    1 => "\u{0}".to_string(),
                    2 => "é".repeat(1000),
                    3 => format!("{s}{s}"),
                    4 => "-1".to_string(),
                    _ => "99999999999999999999".to_string(),
                };
            } else if let Value::Array(a) = v {
                a.clear();
            }
        }
    };
    visit(root, &mut target, &mut f);
}

/// JSON のテキストを変異させる。値の変異を数回、ときどきバイト列の変異（壊れた JSON）。
pub fn make_json(rng: &mut Rng, seed_text: &str) -> String {
    let Ok(mut v) = serde_json::from_str::<Value>(seed_text) else {
        let mut b = seed_text.as_bytes().to_vec();
        mutate_bytes(rng, &mut b);
        return String::from_utf8_lossy(&b).into_owned();
    };
    for _ in 0..1 + rng.below(4) {
        mutate_value(rng, &mut v);
    }
    let mut s = if rng.one_in(2) {
        serde_json::to_string(&v).unwrap_or_default()
    } else {
        serde_json::to_string_pretty(&v).unwrap_or_default()
    };
    if rng.one_in(8) {
        let mut b = s.into_bytes();
        for _ in 0..1 + rng.below(3) {
            mutate_bytes(rng, &mut b);
        }
        s = String::from_utf8_lossy(&b).into_owned();
    }
    s
}
