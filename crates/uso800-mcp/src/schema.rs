//! 出力の JSON Schema（`outputSchema`）に使う、中身が JSON のままの型。
//!
//! 結果 JSON（`uso800_core::result`）などは core の型をそのまま `serde_json::Value` にして返す。
//! core に schemars を入れないため、スキーマは手で書く。`required` は、どの応答にも必ずあるものだけにする。

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::Serialize;
use serde_json::Value;

macro_rules! raw_json {
    ($(#[$m:meta])* $name:ident, $schema:tt) => {
        $(#[$m])*
        #[derive(Clone, Debug, Serialize, PartialEq)]
        #[serde(transparent)]
        pub struct $name(pub Value);

        impl JsonSchema for $name {
            fn schema_name() -> Cow<'static, str> {
                stringify!($name).into()
            }

            fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
                json_schema!($schema)
            }

            fn inline_schema() -> bool {
                true
            }
        }
    };
}

raw_json!(
    /// 診断 1 件（counterexample-json.md の 3 章）。
    DiagnosticObj,
    {
        "type": "object",
        "description": "診断（エラー・警告）。位置は 1 始まりの行と桁",
        "required": ["code", "severity", "message", "message_en", "span"],
        "properties": {
            "code": { "type": "string", "description": "診断コード（例: E0303）" },
            "severity": { "enum": ["error", "warning", "info"] },
            "message": { "type": "string", "description": "日本語のメッセージ" },
            "message_en": { "type": "string" },
            "span": {
                "type": "object",
                "required": ["file", "line", "col", "end_line", "end_col"],
                "properties": {
                    "file": { "type": "string" },
                    "line": { "type": "integer" },
                    "col": { "type": "integer" },
                    "end_line": { "type": "integer" },
                    "end_col": { "type": "integer" }
                }
            },
            "expected": { "type": "string" },
            "found": { "type": "string" },
            "fix": {
                "type": "object",
                "description": "機械的に当てられる修正",
                "required": ["span", "replacement", "title"],
                "properties": {
                    "span": { "type": "object" },
                    "replacement": { "type": "string" },
                    "title": { "type": "string" }
                }
            }
        }
    }
);

raw_json!(
    /// 結果 JSON（`result_id` などを足したもの）。
    ResultObj,
    {
        "type": "object",
        "description": "コマンド 1 つの結果（counterexample-json.md）。result_id・truncated・omitted を足してある",
        "required": [
            "schema_version", "tool", "source", "command", "status", "bounds",
            "diagnostics", "stats", "result_id", "truncated", "omitted"
        ],
        "properties": {
            "schema_version": { "type": "string" },
            "result_id": { "type": "string", "description": "explain と eval で結果を指す id" },
            "truncated": { "type": "boolean", "description": "大きいので一部を省いたか" },
            "omitted": {
                "type": "object",
                "description": "省いた数",
                "required": ["atoms", "tuples", "states"],
                "properties": {
                    "atoms": { "type": "integer" },
                    "tuples": { "type": "integer" },
                    "states": { "type": "integer" }
                }
            },
            "tool": { "type": "object" },
            "source": { "type": "object" },
            "command": {
                "type": "object",
                "properties": {
                    "index": { "type": ["integer", "null"] },
                    "kind": { "enum": ["check", "run", "test", "example"] },
                    "name": { "type": ["string", "null"] }
                }
            },
            "status": {
                "enum": [
                    "ok", "violation", "sat", "unsat", "deadlock", "syntax_error", "type_error",
                    "timeout", "resource_limit", "unsupported", "internal_error"
                ]
            },
            "bounds": {
                "type": "object",
                "description": "どこまで調べたか（有界の検査。complete は常に false）",
                "properties": {
                    "scopes": { "type": "object" },
                    "exact": { "type": "array", "items": { "type": "string" } },
                    "steps": { "type": ["integer", "null"] },
                    "bits": { "type": "integer" },
                    "complete": { "type": "boolean" }
                }
            },
            "diagnostics": { "type": "array", "items": { "type": "object" } },
            "result": { "type": ["object", "null"], "description": "instance か trace、violation など" },
            "stats": { "type": "object" }
        }
    }
);

raw_json!(
    /// `test expect` 1 件の結果。
    TestEntryObj,
    {
        "type": "object",
        "required": ["name", "expect", "outcome", "status"],
        "properties": {
            "name": { "type": "string" },
            "expect": { "enum": ["sat", "unsat", "theorem", "example"] },
            "outcome": { "enum": ["pass", "fail", "skipped"] },
            "status": { "type": "string" },
            "bounds": { "type": ["object", "null"] },
            "diagnostics": { "type": "array", "items": { "type": "object" } }
        }
    }
);

raw_json!(
    /// 式の値（`uso800_core::query::QueryValue`）。
    QueryValueObj,
    {
        "type": "object",
        "description": "式の値。kind は bool・int・set",
        "required": ["kind"],
        "properties": {
            "kind": { "enum": ["bool", "int", "set"] },
            "value": { "description": "bool のときは真偽値、int のときは整数か null（未定義）" },
            "undefined": { "type": "boolean" },
            "arity": { "type": "integer" },
            "tuples": {
                "type": "array",
                "description": "set のとき。組は atom（id と label）の並び",
                "items": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "label"],
                        "properties": { "id": { "type": "string" }, "label": { "type": "string" } }
                    }
                }
            },
            "count": { "type": "integer" },
            "truncated": { "type": "boolean" },
            "omitted": { "type": "integer" }
        }
    }
);

raw_json!(
    /// トレースの検査の結果（conformance.md の 5 章）。
    TraceCheckObj,
    {
        "type": "object",
        "description": "トレースの検査の結果（docs/spec/conformance.md）。status は conforms（ずれなし）・diverges（ずれあり）・invalid_log（ログが読めない）。有限のログなので活性は調べない（result.not_checked）",
        "required": ["schema_version", "tool", "source", "command", "status", "bounds", "diagnostics"],
        "properties": {
            "schema_version": { "type": "string" },
            "tool": { "type": "object" },
            "source": { "type": "object" },
            "command": { "type": "object" },
            "status": { "enum": ["conforms", "diverges", "invalid_log", "unsupported", "resource_limit", "timeout", "internal_error"] },
            "bounds": { "type": "object", "description": "どこまで調べたか（steps は状態の数）。complete は常に false" },
            "diagnostics": { "type": "array", "items": { "type": "object" } },
            "result": {
                "type": ["object", "null"],
                "description": "checked（調べた数）・not_checked・divergence（最初のずれ。kind は init・invariant・structure・transition。transition には action ごとの candidates）・later・later_count。部分ログ（null・unobserved で未知を含むログ）のときは partial: unknown（未知のセル）・completion（conforms のとき、埋めた値 filled と埋めたログ全体 log と、1 通りに決まるか unique）・completions（next を渡したときだけ。埋め方の列挙: requested・found・exhausted・timed_out・list）・fillable と core（diverges のとき、手前までは埋められること（どこまで埋められるか）と、矛盾に関わる制約）・solver・stats"
            }
        }
    }
);

raw_json!(
    /// テスト生成の結果（conformance.md の 4 章）。
    TestgenObj,
    {
        "type": "object",
        "description": "テスト生成の結果（docs/spec/conformance.md）。cases の各ケースは、trace_check に渡せるログと同じ形（sigs・static・states・actions）に id・kind・expect・reason を足したもの。expect が reject の step は attempt（拒むべき操作）つき。結果は有界（bounds のスコープ）",
        "required": ["schema_version", "tool", "source", "command", "status", "bounds", "diagnostics", "cases", "skipped"],
        "properties": {
            "schema_version": { "type": "string" },
            "tool": { "type": "object" },
            "source": { "type": "object" },
            "command": { "type": "object" },
            "status": { "enum": ["ok", "unsat", "unsupported", "resource_limit", "timeout", "internal_error"] },
            "bounds": {
                "type": "object",
                "description": "どこまで調べたか（scopes・steps・steps_used・bits・count・exhausted・timed_out（時間の上限で途中で止まったときだけ）。complete は常に false）"
            },
            "diagnostics": { "type": "array", "items": { "type": "object" } },
            "summary": { "type": ["object", "null"], "description": "mode（state_machine か structure）・accept・reject・skipped の数" },
            "cases": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["id", "kind", "expect", "reason"],
                    "properties": {
                        "id": { "type": "string" },
                        "kind": { "enum": ["trace", "step", "instance"] },
                        "expect": { "enum": ["accept", "reject"] },
                        "reason": { "type": "string" },
                        "reason_en": { "type": "string" }
                    }
                }
            },
            "skipped": { "type": "array", "items": { "type": "object" }, "description": "reject を作れなかった invariant と理由" }
        }
    }
);

raw_json!(
    /// ランダムなシミュレーションの結果（conformance.md の 11 章）。
    SimulateObj,
    {
        "type": "object",
        "description": "ランダムなシミュレーションの結果（docs/spec/conformance.md 11 章）。乱択なので、反例がなくても成り立つとは言えない（bounds.complete は常に false）。violation.log は trace_check に渡せるログ",
        "required": ["schema_version", "tool", "source", "command", "status", "bounds", "diagnostics"],
        "properties": {
            "schema_version": { "type": "string" },
            "tool": { "type": "object" },
            "source": { "type": "object" },
            "command": { "type": "object" },
            "status": { "enum": ["violation", "no_violation_found", "unsat", "unsupported", "resource_limit", "timeout", "internal_error"] },
            "bounds": { "type": "object", "description": "どこまで調べたか（scopes・bits・runs・steps・seed・generator・invariants。complete は常に false）" },
            "diagnostics": { "type": "array", "items": { "type": "object" } },
            "result": {
                "type": ["object", "null"],
                "description": "stats（トレースの数・操作の延べ回数・状態の数と重複を除いた数・終わり方・操作ごとの回数）・checked（見た invariant・assert と飛ばしたもの）・violation（kind・name・run・run_seed・state・actions・log。なければ null）・observations（式ごとに着いたトレースの数）・note"
            }
        }
    }
);

raw_json!(
    /// いま有効な操作の一覧。
    EnabledObj,
    {
        "type": "object",
        "description": "状態 1 つで、ガードを満たす操作と引数の一覧（docs/spec/conformance.md 11 章）。ガードだけを見た過大近似。body を頼むと、本体まで満たす次の状態があるかも調べる",
        "required": ["enabled", "disabled", "total", "stutter_allowed", "actions"],
        "properties": {
            "enabled": { "type": "array", "items": { "type": "string" } },
            "disabled": { "type": "array", "items": { "type": "string" } },
            "guard_only": { "type": "array", "items": { "type": "string" }, "description": "ガードは真だが次の状態がない action（body を頼んだときだけ）" },
            "total": { "type": "integer" },
            "next_state_total": { "type": ["integer", "null"] },
            "stutter_allowed": { "type": "boolean" },
            "actions": { "type": "array", "items": { "type": "object" } },
            "note": { "type": "string" },
            "note_en": { "type": "string" }
        }
    }
);

raw_json!(
    /// 状態・atom・性質の詳細など、形が場合によって違う JSON。
    FreeObj,
    { "type": "object" }
);

raw_json!(
    /// 任意の JSON の値の並び。
    FreeList,
    { "type": "array", "items": {} }
);

impl DiagnosticObj {
    pub fn from_diag(d: &uso800_syntax::DiagnosticJson) -> DiagnosticObj {
        DiagnosticObj(serde_json::to_value(d).unwrap_or(Value::Null))
    }
}
