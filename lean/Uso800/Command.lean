import Lean

/-!
# Uso800.Command — `#uso800`

Lean のファイルの中から `uso800` を外部プロセスで呼ぶコマンド（docs/spec/lean4.md 14 章）。

```lean
import Uso800

#uso800 check "examples/perm.uso"            -- ファイルの check をすべて実行
#uso800 check "examples/perm.uso" "StaffCannotReadSecret"   -- コマンド名（か番号）を 1 つ選ぶ
#uso800 run   "examples/perm.uso"
#uso800 test  "examples/perm.uso"
#uso800 parse "examples/perm.uso"
```

`uso800 <sub> <file> --json` の結果（正本の JSON）を `Lean.Json` で読み、Lean のメッセージにする。

| 結果 | メッセージ |
|---|---|
| `ok`（反例なし） | info（どこまで調べたか: スコープ・ビット幅・ステップ数。有界であること） |
| `violation`（反例あり）・`unsat`・`deadlock` | warning（仕様の嘘の候補。反例の関係と、ヒント） |
| `sat`（例あり） | info |
| 仕様の誤り・未対応・内部エラー | error |
| 上限（`timeout`・`resource_limit`） | warning |
| バイナリが見つからない | error（`set_option uso800.optional true` なら warning） |

バイナリの探し方（`bv_decide` が `lean` の隣の `cadical` を探すのと同じ考え方）:

1. `set_option uso800.bin "/path/to/uso800"`
2. 環境変数 `USO800_BIN`
3. `lean` の実行ファイルの隣の `uso800`
4. `PATH` の中の `uso800`

相対パスの `.uso` は、まず Lean を走らせている場所（`lake build` なら `lean/`）から、なければ
この `.lean` ファイルのある場所から探す。

副作用: `#eval` と同じで、ファイルがコンパイルされるたびに `uso800` が走る。`lake build` の対象
（`defaultTargets`）に `#uso800` を書いたファイルを入れなければ、`uso800` のない環境の `lake build`
は壊れない（このパッケージの `Examples`・`Tests` は入れていない）。
-/

open Lean Elab Command

namespace Uso800
namespace Cmd

register_option uso800.bin : String := {
  defValue := ""
  descr := "uso800 のバイナリのパス（空なら USO800_BIN、lean の隣、PATH の順で探す）"
}

register_option uso800.optional : Bool := {
  defValue := false
  descr := "true なら、uso800 が見つからないときエラーでなく警告にする（CI など、なくても通したいとき）"
}

/-! ### 結果の JSON をメッセージにする（純粋な関数） -/

/-- 重さと文面。 -/
abbrev Msg := MessageSeverity × String

private def str? (j : Json) (k : String) : Option String :=
  match j.getObjVal? k with
  | .ok v => match v.getStr? with
    | .ok s => some s
    | .error _ => none
  | .error _ => none

private def arr (j : Json) (k : String) : Array Json :=
  match j.getObjVal? k with
  | .ok v => match v.getArr? with
    | .ok a => a
    | .error _ => #[]
  | .error _ => #[]

private def obj? (j : Json) (k : String) : Option Json :=
  match j.getObjVal? k with
  | .ok .null => none
  | .ok v => some v
  | .error _ => none

/-- スコープの文字列（「A 3, B 2、ビット幅 4、6 steps」）。どこまで調べたかを必ず出す。 -/
def boundsText (j : Json) : String :=
  match obj? j "bounds" with
  | none => "スコープは不明"
  | some b =>
    let scopes : Array String :=
      match obj? b "scopes" with
      | some (.obj kvs) => kvs.toList.toArray.map fun (k, v) => s!"{k} {v.compress}"
      | _ => #[]
    let exact : Array String := (arr b "exact").filterMap fun x => x.getStr?.toOption
    let scopeStr := ", ".intercalate (scopes.toList.map fun s =>
      if exact.any (fun e => s.startsWith (e ++ " ")) then s ++ "（exactly）" else s)
    let bits := match obj? b "bits" with
      | some v => s!"、ビット幅 {v.compress}"
      | none => ""
    let steps := match obj? b "steps" with
      | some v => s!"、{v.compress} steps"
      | none => ""
    s!"スコープ: {scopeStr}{bits}{steps}"

/-- コマンドの見出し（`check Name`、`run #1`）。 -/
def commandLabel (j : Json) : String :=
  match obj? j "command" with
  | none => ""
  | some c =>
    let kind := (str? c "kind").getD ""
    match str? c "name" with
    | some n => s!"{kind} {n}"
    | none =>
      match c.getObjVal? "index" with
      | .ok i => s!"{kind} #{i.compress}"
      | .error _ => kind

private def tupleText (t : Json) : String :=
  match t.getArr? with
  | .ok xs => " -> ".intercalate (xs.toList.map fun x => match x.getStr? with
      | .ok s => s
      | .error _ => x.compress)
  | .error _ => match t.getStr? with
      | .ok s => s
      | .error _ => t.compress

/-- 反例・例の関係を 1 行ずつ。 -/
def relationLines (res : Json) : List String :=
  match obj? res "instance" with
  | none =>
    match obj? res "trace" with
    | none => []
    | some t =>
      let n := (arr t "states").size
      let loop := match t.getObjVal? "loop_to" with
        | .ok .null => "輪なし"
        | .ok v => s!"状態 {v.compress} へ戻る"
        | .error _ => ""
      [s!"  トレース: {n} 状態（{loop}）"]
  | some inst =>
    (arr inst "relations").toList.filterMap fun r =>
      match str? r "name" with
      | none => none
      | some name =>
        let ts := (arr r "tuples").toList.map tupleText
        if ts.isEmpty then none else some s!"  {name}: {", ".intercalate ts}"

/-- 診断（`diagnostics`）を 1 件ずつ文字列にする。 -/
def diagnosticText (d : Json) : String :=
  let code := (str? d "code").getD ""
  let msg := (str? d "message").getD ""
  let loc := match obj? d "span" with
    | some s =>
      let f := (str? s "file").getD ""
      let l := (s.getObjVal? "line").toOption.map Json.compress |>.getD "?"
      let c := (s.getObjVal? "col").toOption.map Json.compress |>.getD "?"
      s!"（{f}:{l}:{c}）"
    | none => ""
  s!"{code}: {msg}{loc}"

private def severityOf (d : Json) : MessageSeverity :=
  match str? d "severity" with
  | some "warning" => .warning
  | some "info" => .information
  | _ => .error

/-- 結果 1 つ（`status` を持つ object）をメッセージにする。 -/
def renderResult (j : Json) : Array Msg :=
  let label := commandLabel j
  let bounds := boundsText j
  let diags := arr j "diagnostics"
  let status := (str? j "status").getD ""
  let res := (obj? j "result").getD .null
  let rel := String.intercalate "\n" (relationLines res)
  let relBlock := if rel.isEmpty then "" else "\n" ++ rel
  let hint := match obj? res "violation" with
    | some v => match str? v "hint" with
      | some h => s!"\n  {h}"
      | none => ""
    | none => ""
  let main : Msg :=
    match status with
    | "ok" => (.information,
        s!"uso800 {label}: 反例なし（{bounds}）。有界の検査なので、このスコープの外の反例は否定できません")
    | "violation" => (.warning,
        s!"uso800 {label}: 反例あり（{bounds}）{hint}{relBlock}")
    | "sat" => (.information, s!"uso800 {label}: 例あり（{bounds}）{relBlock}")
    | "unsat" => (.warning,
        s!"uso800 {label}: このスコープ（{bounds}）に例はありません。スコープを広げると見つかるかもしれません")
    | "deadlock" => (.warning,
        s!"uso800 {label}: 行き詰まる状態あり（{bounds}）{relBlock}")
    | "syntax_error" => (.error, s!"uso800 {label}: 構文エラー")
    | "type_error" => (.error, s!"uso800 {label}: 型エラー")
    | "unsupported" => (.error, s!"uso800 {label}: まだ対応していない機能を使っています")
    | "timeout" => (.warning, s!"uso800 {label}: 時間の上限に達しました（{bounds}）")
    | "resource_limit" => (.warning, s!"uso800 {label}: 資源の上限に達しました（{bounds}）")
    | "internal_error" => (.error, s!"uso800 {label}: uso800 自身の誤りです（internal_error）")
    | other => (.warning, s!"uso800 {label}: 知らない status `{other}`")
  let diagMsgs : Array Msg :=
    diags.map fun d => (severityOf d, s!"uso800: {diagnosticText d}")
  #[main] ++ diagMsgs

/-- `uso800 test --json` の結果。 -/
def renderTests (j : Json) : Array Msg :=
  (arr j "tests").map fun t =>
    let name := (str? t "name").getD "?"
    let expect := (str? t "expect").getD ""
    let outcome := (str? t "outcome").getD ""
    let bounds := boundsText t
    match outcome with
    | "pass" => (.information, s!"uso800 test {name}（{expect}）: 合格（{bounds}）")
    | "fail" => (.error, s!"uso800 test {name}（{expect}）: 失敗（{bounds}）")
    | "skipped" => (.information, s!"uso800 test {name}（{expect}）: 飛ばしました")
    | other => (.warning, s!"uso800 test {name}（{expect}）: {other}")

/-- `uso800` の `--json` の出力全体をメッセージにする。 -/
def render (sub : String) (j : Json) : Array Msg :=
  match j with
  | .arr xs => xs.foldl (fun acc x => acc ++ renderResult x) #[]
  | _ =>
    if (obj? j "tests").isSome then renderTests j
    else if (obj? j "status").isSome then renderResult j
    else
      let diags := arr j "diagnostics"
      let ok := match j.getObjVal? "ok" with
        | .ok (.bool b) => b
        | _ => false
      if ok then
        #[(.information, s!"uso800 {sub}: OK")] ++
          diags.map fun d => (severityOf d, s!"uso800: {diagnosticText d}")
      else if diags.isEmpty then
        #[(.error, s!"uso800 {sub}: 読めない出力です: {j.compress}")]
      else
        diags.map fun d => (severityOf d, s!"uso800: {diagnosticText d}")

/-! ### バイナリを探して走らせる -/

private def exeName : String := "uso800"

private def inDir (dir : System.FilePath) : IO (Option String) := do
  for n in [exeName, exeName ++ ".exe"] do
    let p := dir / n
    if (← p.pathExists) then return some p.toString
  return none

/-- バイナリを探す。見つからなければ、探した場所の説明をエラーで返す。 -/
def findBinary (opts : Options) : IO (Except String String) := do
  let mut tried : Array String := #[]
  -- 1. オプション（指定したのにないときは、ほかへ進まずエラー）
  let o := uso800.bin.get opts
  if !o.isEmpty then
    if (← System.FilePath.pathExists o) then return .ok o
    return .error s!"set_option uso800.bin が指す `{o}` がありません"
  -- 2. 環境変数
  if let some e ← IO.getEnv "USO800_BIN" then
    if !e.isEmpty then
      if (← System.FilePath.pathExists e) then return .ok e
      return .error s!"環境変数 USO800_BIN が指す `{e}` がありません"
  tried := tried.push "set_option uso800.bin（未設定）・環境変数 USO800_BIN（未設定）"
  -- 3. lean の隣
  try
    let app ← IO.appPath
    if let some dir := app.parent then
      tried := tried.push s!"lean の隣（{dir}）"
      if let some p ← inDir dir then return .ok p
  catch _ => pure ()
  -- 4. PATH
  if let some path ← IO.getEnv "PATH" then
    tried := tried.push "PATH"
    for dir in System.SearchPath.parse path do
      if let some p ← inDir dir then return .ok p
  return .error s!"uso800 のバイナリが見つかりません（探した場所: {"、".intercalate tried.toList}）。\
    `cargo install --path crates/uso800-cli` で入れるか、`set_option uso800.bin \"/path/to/uso800\"` \
    （か環境変数 USO800_BIN）で場所を指定してください"

/-- 相対パスの `.uso` を、Lean を走らせている場所、なければ `.lean` ファイルのある場所から探す。 -/
def resolveSpec (fileName : String) (p : String) : IO String := do
  let fp : System.FilePath := p
  if fp.isAbsolute || (← fp.pathExists) then return p
  if let some dir := (System.FilePath.mk fileName).parent then
    let q := dir / p
    if (← q.pathExists) then return q.toString
  return p

def validSubs : List String := ["check", "run", "test", "parse"]

end Cmd

/-- `#uso800 check "file.uso"`（`check`・`run`・`test`・`parse`）。名前（か番号）を 2 つ目の文字列で選べる。 -/
syntax (name := uso800Cmd) "#uso800 " ident str (ppSpace str)? : command

@[command_elab uso800Cmd] def elabUso800 : CommandElab := fun stx => do
  let sub := stx[1].getId.toString
  let file := stx[2].isStrLit?.getD ""
  let cmdSel := stx[3].getOptional?.bind (·.isStrLit?)
  let optional := Cmd.uso800.optional.get (← getOptions)
  unless Cmd.validSubs.contains sub do
    throwErrorAt stx[1] "`#uso800` の使い方: #uso800 (check|run|test|parse) \"file.uso\" [\"コマンド名\"]（`{sub}` は知りません）"
  if cmdSel.isSome && (sub == "test" || sub == "parse") then
    throwErrorAt stx "`{sub}` はコマンドを選べません（コマンド名は check・run だけ）"
  let bin ← match ← liftIO (Cmd.findBinary (← getOptions)) with
    | .ok b => pure b
    | .error msg =>
      if optional then
        logWarningAt stx s!"uso800 {sub}: 飛ばしました。{msg}"
        return
      else
        throwErrorAt stx msg
  let spec ← liftIO (Cmd.resolveSpec (← read).fileName file)
  unless (← liftIO (System.FilePath.pathExists spec)) do
    throwErrorAt stx[2] "仕様ファイル `{file}` がありません"
  let args := #[sub, spec, "--json"] ++ (match cmdSel with
    | some c => #["--cmd", c]
    | none => #[])
  let out ← try
      liftIO (IO.Process.output { cmd := bin, args })
    catch e =>
      throwErrorAt stx "uso800（{bin}）を起動できません: {e.toMessageData}"
  match Json.parse out.stdout with
  | .ok j =>
    for (sev, text) in Cmd.render sub j do
      logAt stx text sev
  | .error _ =>
    -- JSON ではない出力（使い方の誤りなど）
    let err := out.stderr.trimAscii.toString
    throwErrorAt stx "uso800 {sub} が JSON を返しませんでした（終了コード {out.exitCode}）: {err}"

end Uso800
