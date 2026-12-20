//! TypeScript への書き出し: 実行できる仕様（型・`enabled`・`step`・invariant）と、過去の演算子の監視器、
//! ログの検査（`uso800 trace` と同じ判定）、fast-check の仕様ベースのテストの雛形。
//!
//! 書き方は、Node の型の剥がし（`node --experimental-strip-types`、Node 22.18 以降は既定）でそのまま動く形に限る
//! （`enum`・名前空間・引数のプロパティは使わない。`import` には `.ts` を付ける）。

use std::fmt::Write;

use uso800_core::model::Model;

use crate::Header;
use crate::expr::{Lang, Printer, upper};
use crate::layout::{AtomSig, FieldL, M, ident};
use crate::lower::{BoolE, PastK, var_name};
use crate::prepare::{ActionP, FrameP, Prepared};

fn elem_ty(at: &[AtomSig], t: usize) -> String {
    if at[t].is_enum() {
        at[t].ident.clone()
    } else {
        "number".into()
    }
}

fn field_ts_type(at: &[AtomSig], f: &FieldL) -> String {
    let e = elem_ty(at, f.target);
    match f.mult {
        M::One => format!("{e}[]"),
        M::Lone => format!("Array<{e} | null>"),
        M::Some | M::Set => format!("{e}[][]"),
    }
}

/// 値（enum の文字列・sig の番号）→ 宇宙の中の番号。
fn atom_index(at: &[AtomSig], t: usize, v: &str) -> String {
    let a = &at[t];
    if a.is_enum() {
        format!("OFF_{} + {}.indexOf({v})", upper(&a.ident), upper(&a.ident))
    } else {
        format!("OFF_{} + {v}", upper(&a.ident))
    }
}

fn row_fn(at: &[AtomSig], f: &FieldL) -> String {
    let t = &at[f.target];
    let body = match f.mult {
        M::One => format!(
            "bit({})",
            atom_index(at, f.target, &format!("s.{}[i]", f.ident))
        ),
        M::Lone => format!(
            "{{ const v = s.{}[i]; return v === null ? 0 : bit({}); }}",
            f.ident,
            atom_index(at, f.target, "v")
        ),
        M::Some | M::Set => format!(
            "s.{}[i].reduce((r: number, v) => r | bit({}), 0)",
            f.ident,
            atom_index(at, f.target, "v")
        ),
    };
    let _ = t;
    if body.starts_with('{') {
        format!(
            "export function row_{}(s: State, i: number): Bits {body}\n",
            f.ident
        )
    } else {
        format!(
            "export function row_{}(s: State, i: number): Bits {{\n  return {body};\n}}\n",
            f.ident
        )
    }
}

fn ts_param_ty(at: &[AtomSig], a: usize) -> String {
    elem_ty(at, a)
}

fn ts_params(p: &Prepared, a: &ActionP) -> String {
    a.params
        .iter()
        .map(|x| {
            format!(
                ", {}: {}",
                ident(&x.name),
                ts_param_ty(&p.lay.atoms, x.atom)
            )
        })
        .collect()
}

fn ts_param_mask(at: &[AtomSig], a: usize, name: &str) -> String {
    format!("bit({})", atom_index(at, a, name))
}

pub fn emit(model: &Model, p: &Prepared, h: &Header) -> String {
    let pr = Printer {
        lang: Lang::Ts,
        m: model,
        lay: &p.lay,
    };
    let at = &p.lay.atoms;
    let mut s = String::new();
    let w = &mut s;
    let _ = writeln!(
        w,
        "// 生成: {}（編集しない。仕様を変えたら作り直す）\n//\n// 仕様: {}（sha256 {}）\n// スコープ: {}\n//\n// 仕様の action のガード・効果・フレームを、実行できる述語にしたもの。依存なし。\n// `node --experimental-strip-types`（Node 22.18 以降は既定）でそのまま動く。\n// 原子は有界（この数まで）。集合は「宇宙の何番目の原子を含むか」のビット列。\n",
        h.command, h.source, h.sha, h.scope_text
    );
    let _ = writeln!(w, "export type Bits = number;");
    for a in at {
        let _ = writeln!(
            w,
            "export const N_{}: number = {};",
            upper(&a.ident),
            a.count
        );
        let _ = writeln!(
            w,
            "export const OFF_{}: number = {};",
            upper(&a.ident),
            a.off
        );
    }
    let _ = writeln!(w, "export const UNIV_SIZE: number = {};", p.lay.total);
    let _ = writeln!(w, "export const UNIV: Bits = {:#x};", p.lay.all_mask());
    for (i, a) in at.iter().enumerate() {
        let _ = writeln!(
            w,
            "export const ALL_{}: Bits = {:#x};",
            upper(&a.ident),
            p.lay.mask(i)
        );
    }
    let _ = writeln!(
        w,
        "\nexport const bit = (i: number): Bits => 1 << i;\nexport function atoms(m: Bits): Bits[] {{\n  const r: Bits[] = [];\n  for (let i = 0; i < UNIV_SIZE; i++) if ((m >> i) & 1) r.push(1 << i);\n  return r;\n}}\nexport const is_lone = (a: Bits): boolean => (a & (a - 1)) === 0;\nexport const is_one = (a: Bits): boolean => a !== 0 && is_lone(a);\nexport const key = (...vs: number[]): string => vs.join(\",\");\n"
    );
    for a in at.iter().filter(|a| a.is_enum()) {
        let vals = a.values.as_ref().expect("enum");
        let quoted: Vec<String> = vals.iter().map(|v| format!("\"{v}\"")).collect();
        let _ = writeln!(w, "/** `enum {}`。 */", a.name);
        let _ = writeln!(w, "export type {} = {};", a.ident, quoted.join(" | "));
        let _ = writeln!(
            w,
            "export const {}: readonly {}[] = [{}];\n",
            upper(&a.ident),
            a.ident,
            quoted.join(", ")
        );
    }
    let _ = writeln!(
        w,
        "/** 抽象の状態: 仕様のフィールドの値（持ち主の原子の番号順）。`var` でないフィールドも持つ。 */\nexport interface State {{"
    );
    for f in &p.lay.fields {
        let m = match f.mult {
            M::One => "one",
            M::Lone => "lone",
            M::Some => "some",
            M::Set => "set",
        };
        let var = if f.is_var { "var " } else { "" };
        let _ = writeln!(
            w,
            "  /** `{}.{}`: {var}{m} {} */\n  {}: {};",
            at[f.owner].name,
            f.name,
            at[f.target].name,
            f.ident,
            field_ts_type(at, f)
        );
    }
    let _ = writeln!(w, "}}\n");
    for f in &p.lay.fields {
        w.push_str(&row_fn(at, f));
        let _ = writeln!(w);
    }
    // well_formed
    let _ = writeln!(
        w,
        "/** 状態として成り立つか（長さ・原子の番号・多重度）。 */\nexport function well_formed(s: State): boolean {{\n  return ("
    );
    let mut conds: Vec<String> = Vec::new();
    for f in &p.lay.fields {
        let t = &at[f.target];
        let n = upper(&t.ident);
        let own = upper(&at[f.owner].ident);
        let valid = |v: &str| {
            if t.is_enum() {
                format!("{n}.includes({v})")
            } else {
                format!("Number.isInteger({v}) && {v} >= 0 && {v} < N_{n}")
            }
        };
        let len = format!("s.{}.length === N_{own}", f.ident);
        match f.mult {
            M::One => conds.push(format!(
                "{len} && s.{}.every((v) => {})",
                f.ident,
                valid("v")
            )),
            M::Lone => conds.push(format!(
                "{len} && s.{}.every((v) => v === null || ({}))",
                f.ident,
                valid("v")
            )),
            M::Some => conds.push(format!(
                "{len} && s.{}.every((r) => r.length > 0 && r.every((v) => {}))",
                f.ident,
                valid("v")
            )),
            M::Set => conds.push(format!(
                "{len} && s.{}.every((r) => r.every((v) => {}))",
                f.ident,
                valid("v")
            )),
        }
    }
    if conds.is_empty() {
        conds.push("true".into());
    }
    let _ = writeln!(w, "    {}\n  );\n}}\n", conds.join("\n    && "));

    for f in &p.lay.fields {
        let o = upper(&at[f.owner].ident);
        let _ = writeln!(
            w,
            "export function join_{}(s: State, x: Bits): Bits {{\n  let r = 0;\n  for (let i = 0; i < N_{o}; i++) if ((x >> (OFF_{o} + i)) & 1) r |= row_{}(s, i);\n  return r;\n}}\n",
            f.ident, f.ident
        );
    }

    for d in &p.preds {
        let params: String = d
            .params
            .iter()
            .map(|v| format!(", {}: Bits", var_name(model, *v)))
            .collect();
        let _ = writeln!(
            w,
            "export function pred_{}(c: State, n: State{params}): boolean {{\n  return {};\n}}\n",
            d.ident,
            pr.boolean(&d.body)
        );
    }
    for d in &p.funs {
        let params: String = d
            .params
            .iter()
            .map(|v| format!(", {}: Bits", var_name(model, *v)))
            .collect();
        let _ = writeln!(
            w,
            "export function fun_{}(c: State, n: State{params}): Bits {{\n  return {};\n}}\n",
            d.ident,
            pr.set(&d.body)
        );
    }

    // init・invariant
    let init = p
        .init
        .as_ref()
        .map_or("true".to_string(), |b| pr.boolean(b));
    let _ = writeln!(
        w,
        "/** 仕様の `init`。 */\nexport function init(c: State): boolean {{\n  const n = c;\n  return {init};\n}}\n"
    );
    for (i, (label, b)) in p.invariants.iter().enumerate() {
        let _ = writeln!(
            w,
            "/** 仕様の `{label}`。 */\nexport function invariant_{i}(c: State): boolean {{\n  const n = c;\n  return {};\n}}\n",
            pr.boolean(b)
        );
    }
    let all: Vec<String> = (0..p.invariants.len())
        .map(|i| format!("invariant_{i}(c)"))
        .collect();
    let _ = writeln!(
        w,
        "/** 仕様のすべての 1 状態の `invariant`。 */\nexport function invariants(c: State): boolean {{\n  return {};\n}}\n",
        if all.is_empty() {
            "true".to_string()
        } else {
            all.join(" && ")
        }
    );

    // action
    for a in &p.actions {
        emit_action(w, model, p, &pr, a);
    }
    emit_actions_table(w, p);
    emit_state_helpers(w, p);
    emit_monitor(w, model, p, &pr);
    emit_log(w, p);
    emit_sut(w);
    s
}

fn emit_action(w: &mut String, model: &Model, p: &Prepared, pr: &Printer, a: &ActionP) {
    let at = &p.lay.atoms;
    let sig = ts_params(p, a);
    let binds: String = a
        .params
        .iter()
        .map(|x| {
            format!(
                "  const {} = {};\n",
                var_name(model, x.var),
                ts_param_mask(at, x.atom, &ident(&x.name))
            )
        })
        .collect();
    let guard = if a.guard.is_empty() {
        "true".to_string()
    } else {
        a.guard
            .iter()
            .map(|g| pr.boolean(g))
            .collect::<Vec<_>>()
            .join("\n    && ")
    };
    let _ = writeln!(
        w,
        "/** `action {}` のガード（実行できる条件）。 */\nexport function guard_{}(c: State{sig}): boolean {{\n  const n = c;\n{binds}  return {guard};\n}}\n",
        a.name, a.ident
    );
    let mut parts = vec![pr.boolean(&a.body)];
    for f in &a.frames {
        match f {
            FrameP::Same(fi) => {
                let f = &p.lay.fields[*fi];
                let own = upper(&at[f.owner].ident);
                parts.push(format!(
                    "Array.from({{ length: N_{own} }}, (_, i) => i).every((i) => row_{}(c, i) === row_{}(n, i))",
                    f.ident, f.ident
                ));
            }
            FrameP::Rows(fi, idx) => {
                let f = &p.lay.fields[*fi];
                let own = upper(&at[f.owner].ident);
                let free = if idx.is_empty() {
                    "0".to_string()
                } else {
                    idx.iter()
                        .map(|&k| var_name(model, a.params[k].var))
                        .collect::<Vec<_>>()
                        .join(" | ")
                };
                parts.push(format!(
                    "Array.from({{ length: N_{own} }}, (_, i) => i).every((i) => (({free}) & bit(OFF_{own} + i)) !== 0 || row_{}(c, i) === row_{}(n, i))",
                    f.ident, f.ident
                ));
            }
        }
    }
    let _ = writeln!(
        w,
        "/** `action {}` の 1 回の遷移: 本体（ガードと効果）とフレーム（触れていない値は変わらない）。 */\nexport function step_{}(c: State, n: State{sig}): boolean {{\n{binds}  return {};\n}}\n",
        a.name,
        a.ident,
        parts.join("\n    && ")
    );
}

fn emit_actions_table(w: &mut String, p: &Prepared) {
    let at = &p.lay.atoms;
    let names: Vec<String> = p
        .actions
        .iter()
        .map(|a| format!("\"{}\"", a.name))
        .collect();
    let _ = writeln!(
        w,
        "export type ActionName = {};\nexport const ACTION_NAMES: readonly ActionName[] = [{}];",
        if names.is_empty() {
            "never".to_string()
        } else {
            names.join(" | ")
        },
        names.join(", ")
    );
    let _ = writeln!(
        w,
        "/** 操作の引数の取りうる値（sig は原子の番号、enum は値の名前）。 */\nexport const DOMAINS: Record<string, readonly (number | string)[]> = {{"
    );
    for a in at {
        if a.is_enum() {
            let _ = writeln!(w, "  {}: {},", a.ident, upper(&a.ident));
        } else {
            let _ = writeln!(
                w,
                "  {}: Array.from({{ length: N_{} }}, (_, i) => i),",
                a.ident,
                upper(&a.ident)
            );
        }
    }
    let _ = writeln!(w, "}};");
    let _ = writeln!(
        w,
        "export type Arg = number | string;\nexport interface ActionSpec {{\n  params: readonly {{ name: string; type: string }}[];\n  guard: (c: State, args: Arg[]) => boolean;\n  step: (c: State, n: State, args: Arg[]) => boolean;\n}}\nexport const ACTIONS: Record<ActionName, ActionSpec> = {{"
    );
    for a in &p.actions {
        let params: Vec<String> = a
            .params
            .iter()
            .map(|x| format!("{{ name: \"{}\", type: \"{}\" }}", x.name, at[x.atom].ident))
            .collect();
        let casts: Vec<String> = a
            .params
            .iter()
            .enumerate()
            .map(|(i, x)| format!("a[{i}] as {}", ts_param_ty(at, x.atom)))
            .collect();
        let call = |f: &str, pre: &str| {
            let mut v = vec![pre.to_string()];
            v.extend(casts.iter().cloned());
            format!("{f}({})", v.join(", "))
        };
        let _ = writeln!(
            w,
            "  {}: {{\n    params: [{}],\n    guard: (c, a) => {},\n    step: (c, n, a) => {},\n  }},",
            ident(&a.name),
            params.join(", "),
            call(&format!("guard_{}", a.ident), "c"),
            call(&format!("step_{}", a.ident), "c, n"),
        );
    }
    let _ = writeln!(w, "}};\n");
    let _ = writeln!(
        w,
        "/** 操作 1 つ（名前と引数の値）。 */\nexport interface Op {{ action: ActionName; args: Arg[] }}\n\n/** 引数の全部の組で作った、すべての操作（ガードが偽のものも含む。拒むべき操作の生成に使う）。 */\nexport function allOps(): Op[] {{\n  const out: Op[] = [];\n  for (const action of ACTION_NAMES) {{\n    let combos: Arg[][] = [[]];\n    for (const prm of ACTIONS[action].params) {{\n      combos = combos.flatMap((c) => DOMAINS[prm.type]!.map((v) => [...c, v]));\n    }}\n    for (const args of combos) out.push({{ action, args }});\n  }}\n  return out;\n}}\n\n/** この状態で、ガードが成り立つ操作の一覧。 */\nexport function enabled(c: State): Op[] {{\n  return allOps().filter((o) => ACTIONS[o.action].guard(c, o.args));\n}}\n"
    );
    let _ = writeln!(
        w,
        "/** 仕様の `option stutter`（何も変えない遷移を許すか）。 */\nexport const STUTTER: boolean = {};\n",
        p.stutter
    );
}

fn emit_state_helpers(w: &mut String, p: &Prepared) {
    let at = &p.lay.atoms;
    let mut eq: Vec<String> = Vec::new();
    for f in &p.lay.fields {
        let own = upper(&at[f.owner].ident);
        eq.push(format!(
            "Array.from({{ length: N_{own} }}, (_, i) => i).every((i) => row_{}(a, i) === row_{}(b, i))",
            f.ident, f.ident
        ));
    }
    if eq.is_empty() {
        eq.push("true".into());
    }
    let _ = writeln!(
        w,
        "/** 2 つの状態が同じか（集合は順序を問わない）。 */\nexport function same_state(a: State, b: State): boolean {{\n  return {};\n}}\n",
        eq.join("\n    && ")
    );
    let _ = writeln!(
        w,
        "export function clone_state(s: State): State {{\n  return JSON.parse(JSON.stringify(s)) as State;\n}}\n"
    );
}

fn emit_monitor(w: &mut String, model: &Model, p: &Prepared, pr: &Printer) {
    let at = &p.lay.atoms;
    let items: Vec<String> = p
        .monitored
        .iter()
        .map(|m| format!("\"{}\"", m.label.replace('"', "'")))
        .collect();
    let _ = writeln!(
        w,
        "// ---- 実行時の監視器（過去の演算子だけの性質）----\n//\n// 状態を 1 つずつ渡す（`step`）。過去の演算子ごとに、1 つ前の値だけを覚える。未来の演算子（`eventually` など）は監視できないので、\n// そういう `assert` は書き出していない。\nexport const MONITORED: readonly string[] = [{}];\n",
        items.join(", ")
    );
    let n = p.nodes.len();
    let _ = writeln!(
        w,
        "export class Monitor {{\n  private pos = 0;\n  private prev: Array<Map<string, boolean>> = Array.from({{ length: {n} }}, () => new Map());\n  private prevArg: Array<Map<string, boolean>> = Array.from({{ length: {n} }}, () => new Map());\n\n  /** 状態を 1 つ受け取って、いま破れている性質の名前を返す（なければ空）。 */\n  step(c: State): string[] {{\n    const n = c;\n    const pos = this.pos;\n    const prev = this.prev;\n    const prevArg = this.prevArg;\n    const cur: Array<Map<string, boolean>> = Array.from({{ length: {n} }}, () => new Map());\n    const arg: Array<Map<string, boolean>> = Array.from({{ length: {n} }}, () => new Map());"
    );
    for (k, nd) in p.nodes.iter().enumerate() {
        let kind = match nd.kind {
            PastK::Before => "before",
            PastK::Once => "once",
            PastK::Historically => "historically",
            PastK::Since => "since",
            PastK::Triggered => "triggered",
        };
        let _ = writeln!(w, "    // 節 {k}: {kind}");
        let mut indent = String::from("    ");
        let mut keys = Vec::new();
        for (v, t) in &nd.free {
            let name = var_name(model, *v);
            let _ = writeln!(
                w,
                "{indent}for (const {name} of atoms(ALL_{})) {{",
                upper(&at[*t].ident)
            );
            indent.push_str("  ");
            keys.push(name);
        }
        let key = format!("key({})", keys.join(", "));
        let a = pr.boolean(&nd.a);
        let b = nd.b.as_ref().map(|b| pr.boolean(b));
        let pv = format!("(pos > 0 && prev[{k}].get({key}) === true)");
        let val = match nd.kind {
            PastK::Before => format!("pos > 0 && prevArg[{k}].get({key}) === true"),
            PastK::Once => format!("({a}) || {pv}"),
            PastK::Historically => format!("({a}) && (pos === 0 || prev[{k}].get({key}) === true)"),
            PastK::Since => format!("({}) || (({a}) && {pv})", b.as_deref().unwrap_or("false")),
            PastK::Triggered => format!(
                "({}) && (({a}) || pos === 0 || prev[{k}].get({key}) === true)",
                b.as_deref().unwrap_or("true")
            ),
        };
        if nd.kind == PastK::Before {
            let _ = writeln!(w, "{indent}arg[{k}].set({key}, {a});");
        }
        let _ = writeln!(w, "{indent}cur[{k}].set({key}, {val});");
        for _ in &nd.free {
            indent.truncate(indent.len() - 2);
            let _ = writeln!(w, "{indent}}}");
        }
    }
    let _ = writeln!(
        w,
        "    this.prev = cur;\n    this.prevArg = arg;\n    this.pos = pos + 1;\n    const violated: string[] = [];"
    );
    for m in &p.monitored {
        let cond = if m.always {
            String::new()
        } else {
            "pos === 0 && ".to_string()
        };
        let _ = writeln!(
            w,
            "    if ({cond}!{}) violated.push(\"{}\");",
            pr.boolean(&m.body),
            m.label.replace('"', "'")
        );
    }
    let _ = writeln!(w, "    return violated;\n  }}\n}}\n");
    let _ = BoolE::True;
}

fn emit_log(w: &mut String, p: &Prepared) {
    let at = &p.lay.atoms;
    // 原子の名前の表と、フィールドの読み取り
    let _ = writeln!(
        w,
        "// ---- ログ（`uso800 trace` のログの形）を読んで、仕様どおりか調べる ----\n"
    );
    let sigs: Vec<String> = at
        .iter()
        .filter(|a| !a.is_enum())
        .map(|a| format!("\"{}\"", a.name))
        .collect();
    let _ = writeln!(
        w,
        "const SIG_NAMES: readonly string[] = [{}];\nconst SIG_IDENT: Record<string, string> = {{ {} }};",
        sigs.join(", "),
        at.iter()
            .filter(|a| !a.is_enum())
            .map(|a| format!("\"{}\": \"{}\"", a.name, a.ident))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        w,
        "interface FieldMeta {{ name: string; owner: string; ident: string; isVar: boolean; mult: string; target: string; targetEnum: boolean }}\nexport const FIELDS: readonly FieldMeta[] = ["
    );
    for f in &p.lay.fields {
        let m = match f.mult {
            M::One => "one",
            M::Lone => "lone",
            M::Some => "some",
            M::Set => "set",
        };
        let _ = writeln!(
            w,
            "  {{ name: \"{}\", owner: \"{}\", ident: \"{}\", isVar: {}, mult: \"{m}\", target: \"{}\", targetEnum: {} }},",
            f.name,
            at[f.owner].name,
            f.ident,
            f.is_var,
            at[f.target].name,
            at[f.target].is_enum()
        );
    }
    let _ = writeln!(w, "];");
    let enums: Vec<String> = at
        .iter()
        .filter(|a| a.is_enum())
        .map(|a| format!("\"{}\": {}", a.name, upper(&a.ident)))
        .collect();
    let counts: Vec<String> = at
        .iter()
        .map(|a| format!("\"{}\": N_{}", a.name, upper(&a.ident)))
        .collect();
    let _ = writeln!(
        w,
        "export const ENUMS: Record<string, readonly string[]> = {{ {} }};\nconst COUNTS: Record<string, number> = {{ {} }};",
        enums.join(", "),
        counts.join(", ")
    );
    let _ = writeln!(
        w,
        r#"
export interface LogAction {{ name: string; args: Record<string, string> }}
export interface DecodedLog {{ states: State[]; actions: Array<LogAction | null>; atomNames: Record<string, string[]> }}

/** ログ（JSON）を、抽象の状態のトレースにする。形が合わないときは Error（メッセージつき）。 */
export function decode_log(log: any): DecodedLog {{
  const atomNames: Record<string, string[]> = {{}};
  for (const sig of SIG_NAMES) {{
    const given: string[] | undefined = log.sigs?.[sig];
    const names = given ?? (COUNTS[sig] === 1 ? [sig] : []);
    if (names.length !== COUNTS[sig]) throw new Error(`sig ${{sig}} の原子が ${{names.length}} 個（スコープは ${{COUNTS[sig]}} 個）`);
    atomNames[sig] = names;
  }}
  const valueOf = (type: string, name: string): number | string => {{
    if (ENUMS[type]) {{
      if (!ENUMS[type]!.includes(name)) throw new Error(`enum ${{type}} に値 ${{name}} はありません`);
      return name;
    }}
    const k = atomNames[type]!.indexOf(name);
    if (k < 0) throw new Error(`原子 ${{name}} は sig ${{type}} にありません`);
    return k;
  }};
  const decodeState = (st: any): State => {{
    const s: any = {{}};
    for (const f of FIELDS) {{
      const rows: any[][] = f.isVar ? (st?.[f.name] ?? st?.[`${{f.owner}}.${{f.name}}`] ?? []) : (log.static?.[f.name] ?? log.static?.[`${{f.owner}}.${{f.name}}`] ?? []);
      const cells: Array<Array<number | string>> = Array.from({{ length: COUNTS[f.owner]! }}, () => []);
      for (const t of rows) {{
        const o = atomNames[f.owner]!.indexOf(t[0]);
        if (o < 0) throw new Error(`フィールド ${{f.name}} の持ち主 ${{t[0]}} が sig ${{f.owner}} にありません`);
        cells[o]!.push(valueOf(f.target, t[1]));
      }}
      s[f.ident] = cells.map((c) => {{
        if (f.mult === "one") {{
          if (c.length !== 1) throw new Error(`フィールド ${{f.name}} は one なのに ${{c.length}} 個の値があります`);
          return c[0];
        }}
        if (f.mult === "lone") {{
          if (c.length > 1) throw new Error(`フィールド ${{f.name}} は lone なのに ${{c.length}} 個の値があります`);
          return c.length ? c[0] : null;
        }}
        if (f.mult === "some" && c.length === 0) throw new Error(`フィールド ${{f.name}} は some なのに空です`);
        return c;
      }});
    }}
    return s as State;
  }};
  const states: State[] = (log.states ?? [{{}}]).map(decodeState);
  const actions: Array<LogAction | null> = (log.actions ?? []).map((a: any) => (a ? {{ name: a.name, args: a.args ?? {{}} }} : null));
  return {{ states, actions, atomNames }};
}}

export interface Verdict {{ conforms: boolean; at?: number; reason?: string; monitor?: string[] }}

/** ログが仕様で許されるか（`uso800 trace` と同じ判定: 各状態の構造と invariant・最初の状態の init・各遷移が操作か stutter）。 */
export function check_log(log: any, opts: {{ monitor?: boolean }} = {{}}): Verdict {{
  let d: DecodedLog;
  try {{
    d = decode_log(log);
  }} catch (e) {{
    return {{ conforms: false, reason: `ログを読めません: ${{(e as Error).message}}` }};
  }}
  const {{ states, actions, atomNames }} = d;
  const mon = opts.monitor ? new Monitor() : undefined;
  const monitor: string[] = [];
  for (let t = 0; t < states.length; t++) {{
    const s = states[t]!;
    if (!well_formed(s)) return {{ conforms: false, at: t, reason: "状態の構造が合いません" }};
    if (!invariants(s)) return {{ conforms: false, at: t, reason: "invariant が破れています" }};
    if (mon) monitor.push(...mon.step(s).map((m) => `状態 ${{t}}: ${{m}}`));
  }}
  if (!init(states[0]!)) return {{ conforms: false, at: 0, reason: "init が成り立ちません" }};
  const resolve = (a: LogAction): Op | undefined => {{
    const spec = (ACTIONS as Record<string, ActionSpec | undefined>)[a.name];
    if (!spec) return undefined;
    const args = spec.params.map((prm) => {{
      const v = a.args[prm.name];
      if (v === undefined) return undefined;
      if (ENUMS_BY_IDENT[prm.type]) return ENUMS_BY_IDENT[prm.type]!.includes(v) ? v : undefined;
      const k = atomNames[IDENT_TO_SIG[prm.type]!]!.indexOf(v);
      return k < 0 ? undefined : k;
    }});
    if (args.some((x) => x === undefined)) return undefined;
    return {{ action: a.name as ActionName, args: args as Arg[] }};
  }};
  for (let t = 0; t + 1 < states.length; t++) {{
    const c = states[t]!;
    const n = states[t + 1]!;
    const given = actions[t] ?? null;
    let ok = false;
    if (given && given.name === "stutter") {{
      ok = STUTTER && same_state(c, n);
    }} else if (given) {{
      const op = resolve(given);
      ok = op !== undefined && ACTIONS[op.action].guard(c, op.args) && ACTIONS[op.action].step(c, n, op.args);
    }} else {{
      ok = (STUTTER && same_state(c, n)) || allOps().some((op) => ACTIONS[op.action].guard(c, op.args) && ACTIONS[op.action].step(c, n, op.args));
    }}
    if (!ok) return {{ conforms: false, at: t, reason: `遷移 ${{t}} → ${{t + 1}} が、仕様のどの操作でも説明できません` }};
  }}
  return opts.monitor && monitor.length ? {{ conforms: false, monitor, reason: "監視する性質が破れています" }} : {{ conforms: true, monitor }};
}}
"#
    );
    // ENUMS_BY_IDENT / IDENT_TO_SIG は check_log の中で使う表
    let _ = writeln!(
        w,
        "const ENUMS_BY_IDENT: Record<string, readonly string[]> = {{ {} }};\nconst IDENT_TO_SIG: Record<string, string> = {{ {} }};",
        at.iter()
            .filter(|a| a.is_enum())
            .map(|a| format!("\"{}\": {}", a.ident, upper(&a.ident)))
            .collect::<Vec<_>>()
            .join(", "),
        at.iter()
            .filter(|a| !a.is_enum())
            .map(|a| format!("\"{}\": \"{}\"", a.ident, a.name))
            .collect::<Vec<_>>()
            .join(", ")
    );
}

/// fast-check の仕様ベースのテストの雛形。人が書くのは `Sut`（実装を包む）の実装。
/// 実装を包む型 `Sut` と、1 つの操作の列を仕様に照らす `run_ops`（依存なし。fast-check の雛形も、自前の乱数もこれを使う）。
fn emit_sut(w: &mut String) {
    let _ = writeln!(
        w,
        r#"// ---- 実装との突き合わせ（仕様ベースのテスト）----
//
// 任意の操作の列（**拒むべき操作も含む**）を実装に投げ、毎回、実装の状態を抽象化関数で写したものを仕様に照らす:
// 成功 ⇔ ガード、成功なら仕様の 1 回の遷移（効果とフレーム）、失敗なら状態は変わらない、invariant が保たれる。

/** 人が書く部分: 実装を包む（仕様ベースのテストの入口）。 */
export interface Sut<Impl> {{
  /** 仕様の `init` を満たす初期状態の実装を作る。 */
  create(): Impl;
  /** **抽象化関数**: 実装の状態を、仕様の状態に写す。 */
  alpha(impl: Impl): State;
  /** 操作を実行する。受け入れたら true、拒んだら false（拒んだとき状態は変わらないこと）。 */
  apply(impl: Impl, op: Op): boolean;
}}

/** 1 つの操作の列を実行して、仕様に照らす。ずれがあれば Error を投げる。 */
export function run_ops<Impl>(sut: Sut<Impl>, ops: Op[]): void {{
  const impl = sut.create();
  let s = sut.alpha(impl);
  if (!well_formed(s) || !init(s) || !invariants(s)) throw new Error("初期状態が、仕様の init・invariant を満たしません");
  const trail: string[] = [];
  for (const op of ops) {{
    trail.push(`${{op.action}}(${{op.args.join(", ")}})`);
    const spec = ACTIONS[op.action];
    const want = spec.guard(s, op.args);
    const ok = sut.apply(impl, op);
    const post = sut.alpha(impl);
    const fail = (why: string) => {{
      throw new Error(`${{why}}（${{trail.join(" → ")}}）`);
    }};
    if (ok !== want) fail(want ? "仕様は許すのに、実装が拒みました（厳しすぎる）" : "仕様は拒むのに、実装が受け入れました（ゆるすぎる）");
    if (ok) {{
      if (!spec.step(s, post, op.args)) fail("受け入れたが、結果が仕様の 1 回の遷移（効果とフレーム）と違います");
      if (!invariants(post)) fail("受け入れたあと、invariant が破れました");
    }} else if (!same_state(s, post)) {{
      fail("拒んだのに、状態が変わりました");
    }}
    s = post;
  }}
}}

"#
    );
}

pub fn emit_pbt(p: &Prepared, h: &Header, model_import: &str) -> String {
    let mut s = String::new();
    let w = &mut s;
    let _ = writeln!(
        w,
        "// 生成: {}（雛形。`Sut`（書き出したコードの中の型）を実装して使う）\n//\n// 仕様: {}（sha256 {}）\n// スコープ: {}\n//\n// 任意の操作の列（**拒むべき操作も含む**）を実装に投げて、毎回、実装の状態を抽象化関数で写したものを仕様に照らす:\n//   成功 ⇔ ガード、成功なら仕様の 1 回の遷移（効果とフレーム）、失敗なら状態は変わらない、invariant が保たれる。\n// ガードが偽の操作を生成しないと、「ゆるすぎる」間違い（拒むべき操作を受け入れる）は見つからない（docs/research/17）。\n// fast-check が要る（`npm install --save-dev fast-check`）。",
        h.command, h.source, h.sha, h.scope_text
    );
    let _ = writeln!(
        w,
        r#"import fc from "fast-check";
import * as M from "{model_import}";

// 人が書くのは `M.Sut`（実装を包む型）の実装だけ。`M.run_ops` が 1 つの操作の列を仕様に照らす。

/** fast-check で回す。`ops` は拒むべき操作も含めて、操作の全部の組から選ぶ。 */
export function model_test<Impl>(sut: M.Sut<Impl>, opts: {{ numRuns?: number; maxLength?: number; seed?: number }} = {{}}): fc.RunDetails<[M.Op[]]> {{
  const op = fc.constantFrom(...M.allOps());
  return fc.check(
    fc.property(fc.array(op, {{ maxLength: opts.maxLength ?? 30 }}), (ops) => M.run_ops(sut, ops)),
    {{ numRuns: opts.numRuns ?? 200, seed: opts.seed, verbose: 0 }},
  );
}}
"#
    );
    let _ = p;
    s
}
