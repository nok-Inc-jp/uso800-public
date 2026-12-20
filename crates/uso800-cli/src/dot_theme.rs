//! `uso800 dot --theme FILE` のテーマ（Round 17・A03）。ブラウザの「図の設定」と同じ JSON。
//!
//! ```json
//! {
//!   "version": 1,
//!   "defaults": { "label": "full", "field": "edge" },
//!   "sigs":   { "Order": { "color": "c2", "shape": "hexagon", "name": "注文", "label": "short", "hide": false } },
//!   "fields": { "items": { "hide": true }, "Order.status": { "as": "attr", "name": "状態", "color": "#2a7ab0", "style": "dashed" } }
//! }
//! ```
//!
//! 値の決まりは `docs/spec/web.md` の 6 章。結果 JSON は変えない（図の見た目だけ）。
//! 誤った値はエラー、知らないキーは警告（綴り間違いに気づけるように）。

use std::collections::BTreeMap;

use serde_json::Value;

pub const SHAPES: [&str; 4] = ["box", "rect", "ellipse", "hexagon"];
pub const LABELS: [&str; 2] = ["full", "short"];
pub const AS: [&str; 2] = ["edge", "attr"];
pub const LINES: [&str; 3] = ["solid", "dashed", "dotted"];

#[derive(Clone, Debug, Default)]
struct SigRaw {
    color: Option<String>,
    shape: Option<String>,
    name: Option<String>,
    label: Option<String>,
    hide: bool,
}

#[derive(Clone, Debug, Default)]
struct FieldRaw {
    hide: bool,
    as_: Option<String>,
    name: Option<String>,
    color: Option<String>,
    style: Option<String>,
}

/// 既定値を当てたあとの sig の見た目。
#[derive(Clone, Debug)]
pub struct SigStyle {
    pub color: Option<String>,
    pub shape: Option<String>,
    pub name: String,
    pub short: bool,
    pub hide: bool,
}

/// 既定値を当てたあとのフィールドの見た目。
#[derive(Clone, Debug)]
pub struct FieldStyle {
    pub hide: bool,
    pub attr: bool,
    pub name: String,
    pub color: Option<String>,
    pub style: String,
}

#[derive(Clone, Debug)]
pub struct Theme {
    default_label: String,
    default_field: String,
    sigs: BTreeMap<String, SigRaw>,
    fields: BTreeMap<String, FieldRaw>,
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            default_label: "full".into(),
            default_field: "edge".into(),
            sigs: BTreeMap::new(),
            fields: BTreeMap::new(),
        }
    }
}

pub fn is_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// `c0`〜`c7`（パレットの色）なら番号。
pub fn palette_index(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    (b.len() == 2 && b[0] == b'c' && (b'0'..=b'7').contains(&b[1])).then(|| (b[1] - b'0') as usize)
}

fn check_color(path: &str, v: &Value, errors: &mut Vec<String>) -> Option<String> {
    match v.as_str() {
        Some(s) if is_hex(s) || palette_index(s).is_some() => Some(s.to_string()),
        _ => {
            errors.push(format!(
                "{path}: 色は \"#rrggbb\" か \"c0\"〜\"c7\" で書きます（{v}）"
            ));
            None
        }
    }
}

fn check_enum(path: &str, v: &Value, allowed: &[&str], errors: &mut Vec<String>) -> Option<String> {
    match v.as_str() {
        Some(s) if allowed.contains(&s) => Some(s.to_string()),
        _ => {
            errors.push(format!(
                "{path}: {} のどれかで書きます（{v}）",
                allowed.join(" / ")
            ));
            None
        }
    }
}

fn check_name(path: &str, v: &Value, errors: &mut Vec<String>) -> Option<String> {
    match v.as_str() {
        Some(s) if !s.is_empty() => Some(s.to_string()),
        _ => {
            errors.push(format!("{path}: 空でない文字列で書きます（{v}）"));
            None
        }
    }
}

fn check_bool(path: &str, v: &Value, errors: &mut Vec<String>) -> bool {
    match v.as_bool() {
        Some(b) => b,
        None => {
            errors.push(format!("{path}: true か false で書きます（{v}）"));
            false
        }
    }
}

impl Theme {
    /// テーマの JSON を読む。`Ok((テーマ, 警告))` か、`Err(エラーの一覧)`。
    pub fn parse(v: &Value) -> Result<(Theme, Vec<String>), Vec<String>> {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        let mut t = Theme::default();
        let Some(obj) = v.as_object() else {
            return Err(vec!["テーマは JSON のオブジェクトで書きます".into()]);
        };
        for (k, val) in obj {
            match k.as_str() {
                "version" => {
                    if val.as_u64() != Some(1) {
                        errors.push(format!("version: 1 だけ読めます（{val}）"));
                    }
                }
                "defaults" => match val.as_object() {
                    None => errors.push("defaults: オブジェクトで書きます".into()),
                    Some(d) => {
                        for (dk, dv) in d {
                            match dk.as_str() {
                                "label" => {
                                    if let Some(x) =
                                        check_enum("defaults.label", dv, &LABELS, &mut errors)
                                    {
                                        t.default_label = x;
                                    }
                                }
                                "field" => {
                                    if let Some(x) =
                                        check_enum("defaults.field", dv, &AS, &mut errors)
                                    {
                                        t.default_field = x;
                                    }
                                }
                                other => {
                                    warnings.push(format!("defaults.{other}: 知らないキーです"))
                                }
                            }
                        }
                    }
                },
                "sigs" => match val.as_object() {
                    None => errors.push("sigs: オブジェクトで書きます".into()),
                    Some(m) => {
                        for (name, sv) in m {
                            let path = format!("sigs.{name}");
                            let Some(so) = sv.as_object() else {
                                errors.push(format!("{path}: オブジェクトで書きます"));
                                continue;
                            };
                            let mut s = SigRaw::default();
                            for (sk, x) in so {
                                let p = format!("{path}.{sk}");
                                match sk.as_str() {
                                    "color" => s.color = check_color(&p, x, &mut errors),
                                    "shape" => s.shape = check_enum(&p, x, &SHAPES, &mut errors),
                                    "name" => s.name = check_name(&p, x, &mut errors),
                                    "label" => s.label = check_enum(&p, x, &LABELS, &mut errors),
                                    "hide" => s.hide = check_bool(&p, x, &mut errors),
                                    _ => warnings.push(format!("{p}: 知らないキーです")),
                                }
                            }
                            t.sigs.insert(name.clone(), s);
                        }
                    }
                },
                "fields" => match val.as_object() {
                    None => errors.push("fields: オブジェクトで書きます".into()),
                    Some(m) => {
                        for (name, fv) in m {
                            let path = format!("fields.{name}");
                            let Some(fo) = fv.as_object() else {
                                errors.push(format!("{path}: オブジェクトで書きます"));
                                continue;
                            };
                            let mut f = FieldRaw::default();
                            for (fk, x) in fo {
                                let p = format!("{path}.{fk}");
                                match fk.as_str() {
                                    "hide" => f.hide = check_bool(&p, x, &mut errors),
                                    "as" => f.as_ = check_enum(&p, x, &AS, &mut errors),
                                    "name" => f.name = check_name(&p, x, &mut errors),
                                    "color" => f.color = check_color(&p, x, &mut errors),
                                    "style" => f.style = check_enum(&p, x, &LINES, &mut errors),
                                    _ => warnings.push(format!("{p}: 知らないキーです")),
                                }
                            }
                            t.fields.insert(name.clone(), f);
                        }
                    }
                },
                other => warnings.push(format!("{other}: 知らないキーです")),
            }
        }
        if errors.is_empty() {
            Ok((t, warnings))
        } else {
            Err(errors)
        }
    }

    pub fn sig(&self, sig: &str) -> SigStyle {
        let s = self.sigs.get(sig).cloned().unwrap_or_default();
        SigStyle {
            color: s.color,
            shape: s.shape,
            name: s.name.unwrap_or_else(|| sig.to_string()),
            short: s.label.as_deref().unwrap_or(&self.default_label) == "short",
            hide: s.hide,
        }
    }

    /// `Owner.name` の指定が先、なければ `name`。
    pub fn field(&self, owner: &str, name: &str) -> FieldStyle {
        let f = self
            .fields
            .get(&format!("{owner}.{name}"))
            .or_else(|| self.fields.get(name))
            .cloned()
            .unwrap_or_default();
        FieldStyle {
            hide: f.hide,
            attr: f.as_.as_deref().unwrap_or(&self.default_field) == "attr",
            name: f.name.unwrap_or_else(|| name.to_string()),
            color: f.color,
            style: f.style.unwrap_or_else(|| "solid".into()),
        }
    }
}

/// `#rrggbb` を (r, g, b) に。
pub fn rgb(hex: &str) -> (f64, f64, f64) {
    let p = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0));
    (p(1), p(3), p(5))
}

pub fn to_hex((r, g, b): (f64, f64, f64)) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        r.round() as u8,
        g.round() as u8,
        b.round() as u8
    )
}

/// 相対輝度（0〜1）。
pub fn luminance(hex: &str) -> f64 {
    let lin = |c: f64| {
        let c = c / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = rgb(hex);
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

/// `a` を `ratio` の割合で `b` に混ぜる（ブラウザの `color-mix(in srgb, a, b ratio)` と同じ）。
pub fn mix(a: &str, b: &str, ratio: f64) -> String {
    let (x, y) = (rgb(a), rgb(b));
    to_hex((
        x.0 * (1.0 - ratio) + y.0 * ratio,
        x.1 * (1.0 - ratio) + y.1 * ratio,
        x.2 * (1.0 - ratio) + y.2 * ratio,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_and_resolves_defaults() {
        let v = json!({
            "defaults": {"label": "short"},
            "sigs": {"Order": {"color": "c2", "shape": "hexagon", "name": "注文"}, "Item": {"hide": true}},
            "fields": {"status": {"as": "attr"}, "Order.status": {"as": "edge", "color": "#112233"}}
        });
        let (t, w) = Theme::parse(&v).unwrap();
        assert!(w.is_empty());
        let o = t.sig("Order");
        assert_eq!((o.name.as_str(), o.short, o.hide), ("注文", true, false));
        assert!(t.sig("Item").hide);
        assert_eq!(t.sig("Other").name, "Other");
        // Owner.name が name より優先
        assert!(!t.field("Order", "status").attr);
        assert!(t.field("Cart", "status").attr);
        assert_eq!(t.field("Order", "status").color.as_deref(), Some("#112233"));
    }

    #[test]
    fn rejects_bad_values_and_warns_on_unknown_keys() {
        let e = Theme::parse(&json!({"sigs": {"A": {"color": "red", "shape": "star", "hide": 1}}}))
            .unwrap_err();
        assert_eq!(e.len(), 3, "{e:?}");
        assert!(Theme::parse(&json!([])).is_err());
        assert!(Theme::parse(&json!({"version": 2})).is_err());
        let (_, w) = Theme::parse(&json!({"sigs": {"A": {"colour": "c1"}}, "extra": 1})).unwrap();
        assert_eq!(w.len(), 2, "{w:?}");
    }

    #[test]
    fn color_helpers() {
        assert!(is_hex("#00ff7F") && !is_hex("#00ff7") && !is_hex("00ff7f1"));
        assert_eq!(palette_index("c7"), Some(7));
        assert_eq!(palette_index("c8"), None);
        assert!(luminance("#ffffff") > 0.99 && luminance("#000000") < 0.01);
        assert_eq!(mix("#000000", "#ffffff", 0.5), "#808080");
    }
}
