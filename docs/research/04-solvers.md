# 04. Rust から使える SAT/SMT ソルバー比較（設計 Round 2）

調査日: 2026-11-23。crates.io API と docs.rs・GitHub README・論文で確認。
GitHub の API 経由（最終コミット日）は環境制約で取得できなかった。そのためメンテ状況は crates.io の最新リリース日で判断している。

## 1. 比較表

| ソルバー | crate / 最新版（日付） | 純Rust | 性能の評判 | インクリメンタル / assumption | unsat core | WASM | ライセンス | メンテ状況 |
|---|---|---|---|---|---|---|---|---|
| **BatSat** | batsat 0.6.0（2025-01-20） | はい（MiniSat の Rust 再実装） | MiniSat 級。README は「簡単な問題での」MiniSat 比較ベンチのみ。最新 CDCL には劣る | あり（assumption 可。IPASIR は検証中と README に記載） | あり（assumption の部分集合） | 純Rustなので `wasm32-unknown-unknown` でビルド可能なはず。RustSAT 論文も「web assembly へコンパイル可能」と記載。実ビルドは未検証 | MIT | リリース間隔は長い（最終 2025-01）が RustSAT が追従中 |
| **Varisat** | varisat 0.2.2（2020-09-09） | はい | 中程度。MiniSat/Glucose 系より遅い傾向（出典は作者の記述レベルで要検証） | あり（`assume` / `solve` を繰り返せる） | あり（`failed_core`、最小性の保証なし） | 純Rustなので可能なはず（未検証） | MIT/Apache-2.0 | 最終リリース 2020年。事実上停滞。ただし DRAT/LRAT 証明出力・自己検証あり |
| **splr** | splr 0.19.0（2026-08-22） | はい | 高い。Glucose/Cadical の技法を採用し、README は SAT Competition 2021 で 83問、2025の40問抽出で 24問を解いたと記載 | **なし**（0.18.0 で incremental を廃止し、方針としても戻さない） | なし | `platform_wasm` feature と `no_IO` ビルドあり | MPL-2.0 | 活発（2026年も更新） |
| **CaDiCaL**（cadical crate） | cadical 0.1.16（2025-04-24）、cadical-sys 0.8.0（2026-10-11）、rustsat-cadical 0.7.5（2026-01-30） | いいえ（C++。ビルドに C++ コンパイラが必要） | 最高水準。SAT Competition の常連（Biere グループ） | あり（`solve_with(assumptions)`、`failed(lit)`、callback、limit） | あり（`failed` の集合） | 難。cadical-sys の build.rs に wasm 向け分岐なし。wasm32-unknown-unknown は C++ 標準ライブラリが無く困難。wasi/emscripten なら可能性あり（未検証） | MIT | 活発 |
| **Kissat**（kissat / rustsat-kissat） | kissat 0.1.0（2021-10-10、放置）、rustsat-kissat 0.7.5（2026-01-30） | いいえ（C） | 最高水準。SAT Competition 2020 メイントラック優勝 | **なし**（非インクリメンタル。ライブラリとしては利用可） | なし | 難（C。wasm 例は未確認） | MIT | 本体は活発。Rust 側は rustsat 経由のみ実用的 |
| **MiniSat 系**（minisat crate / rustsat-minisat） | minisat 0.4.4（2019-11-17）、rustsat-minisat 0.7.5（2026-01-30） | いいえ（C++ バインディング） | 古典的基準。現在の水準では遅め | あり | あり | 難 | MIT | minisat crate は停滞。rustsat 経由なら追従 |
| **Glucose**（rustsat-glucose） | Glucose 4.2.1 を RustSAT 経由 | いいえ（C++） | 良好（過去の大会で実績） | あり | あり | 難 | MIT（Glucose 本体のライセンスは別途確認が必要） | RustSAT 経由 |
| **Z3**（z3 crate） | z3 0.24.0（2026-11-20、最終更新は6日前）、MSRV 1.88 | いいえ（C++。`z3-src` による vendored ビルドあり） | SMT として最高水準（SAT 専用ソルバーより純 SAT は遅い） | あり（`push/pop`、assumption、`check_assumptions`） | あり（`get_unsat_core`） | **Rust crate は事実上不可**。公式の wasm 版は Emscripten で npm の `z3-solver`（JS）として提供。Rust の z3-sys は共有ライブラリを呼ぶ構成で、wasm 化を試みた事例は失敗（Typst 統合記事） | MIT | 非常に活発 |
| **RustSAT**（抽象化層） | rustsat 0.7.5（2026-01-30）、MSRV 1.76〜1.87（資料により差あり） | 層自体は純Rust（unsafe 不要）。ソルバーは選択式 | 層自体は性能に影響しない | `Solve` / `SolveIncremental`（`solve_assumps`、`core`）で統一 | あり（`core`） | BatSat バックエンド経由なら可能 | MIT | 活発 |

補足:
- RustSAT が対応するソルバーは CaDiCaL（1.5.0〜2.1.3）、Kissat（3.0.0〜4.0.2）、MiniSat 2.2.0、Glucose 4.2.1、BatSat 0.6.0、IPASIR 互換の任意のライブラリ。
- 数値は crates.io API と README から取得した。表中の「未検証」は実際にビルドして確かめていないという意味。

## 2. 推奨

### 方針: 「自前の薄い trait」＋ 2系統のバックエンド

1. **デフォルト（単体バイナリ・WASM 共通）: BatSat**
   - 純Rustで MIT。assumption と unsat core が使える。
   - unsat core は Alloy の「どの制約が矛盾したか」の提示に直結する。
   - 性能は最新の CDCL 勢に劣る。ただし Alloy 流の小スコープ検証は問題が小さいので実用になる可能性が高い。ここは実測で確認する（Round 3 以降のベンチ）。
2. **ネイティブ高速オプション: CaDiCaL（rustsat-cadical 経由）**
   - feature フラグで有効化する。WASM ビルドには含めない。
   - 大きいスコープや反例列挙（blocking clause を足しながら解を繰り返し求める用途）で効く。
3. **将来の SMT 拡張（整数・ビットベクタ）: Z3**
   - `cfg(not(target_arch = "wasm32"))` に限定する。
   - ブラウザ側は SAT のみ、または Z3 を使う場合は別プロセス・サーバー経由とする。
4. **フォールバック: Varisat**
   - 純Rustで assumption と core があり、DRAT 証明も出せる。ただし 2020 年から停滞しているので第一候補にはしない。
   - 証明検証が欲しくなった場合の参考として残す。
5. **不採用**
   - splr は incremental も core も無いため、反例列挙と矛盾箇所の提示に向かない。ただし「純Rustで高速に1回だけ解く」用途の差し替え候補としては有望。MPL-2.0 は単体バイナリへの静的リンクでもファイル単位のコピーレフトなので、配布時に注意する。
   - kissat crate（0.1.0、2021 年）と minisat crate（2019 年）は放置されている。

### 抽象化層に RustSAT を使うか

- 使うなら `rustsat::solvers::{Solve, SolveIncremental}` に乗ると、BatSat・CaDiCaL・Kissat・Glucose・MiniSat を切り替えられる。
- ただし RustSAT 自体が依存を増やし、MSRV も上がる。API が頻繁に変わる（0.x）リスクもある。
- そのため、**自前 trait を最小限に定義し、RustSAT 用アダプタを 1 つのバックエンドとして実装する**構成を推す。これならコア言語処理系が RustSAT に縛られない。

## 3. trait 設計案（差し替え可能な最小 API）

Alloy の検証（run/check）に必要なのは、CNF の構築、assumption 付き求解、モデル取得、unsat core、解の列挙（blocking clause）である。

```rust
/// 変数は 1 始まりの正整数、リテラルは符号付き（DIMACS 互換）。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Lit(pub i32);

pub enum SatResult { Sat, Unsat, Unknown /* 中断・上限到達 */ }

pub struct Capabilities {
    pub incremental: bool,   // 解く→節追加→再度解くが可能か
    pub assumptions: bool,
    pub unsat_core: bool,
    pub interrupt: bool,     // タイムアウト/キャンセル
}

pub trait SatSolver {
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> Capabilities;

    fn new_var(&mut self) -> Lit;                 // 正リテラルを返す
    fn add_clause(&mut self, clause: &[Lit]);

    /// assumptions が空なら通常の求解。
    fn solve(&mut self, assumptions: &[Lit]) -> SatResult;

    /// Sat 直後のみ有効。
    fn value(&self, lit: Lit) -> Option<bool>;

    /// Unsat 直後のみ有効。assumptions の部分集合（最小性は保証しない）。
    fn unsat_core(&self) -> Option<Vec<Lit>>;

    /// 任意。キャンセル用の中断フック（WASM では Worker 側で terminate する運用も可）。
    fn set_interrupt(&mut self, _flag: std::sync::Arc<std::sync::atomic::AtomicBool>) {}
}

/// 非インクリメンタルなソルバー（splr, kissat）向け: 節を溜めて毎回作り直す。
pub struct Rebuild<F: Fn() -> Box<dyn OneShot>> { clauses: Vec<Vec<Lit>>, make: F }
```

運用上のポイント:
- **unsat core の使い方**: 各制約（fact・assert・マルチプリシティ）に **セレクタ変数**（assumption 用リテラル）を割り当て、`solve(&selectors)` で呼ぶ。Unsat なら `unsat_core()` が矛盾する制約の集合を返す。ユーザーには元の制約名とソース位置に写して提示する。
- **解の列挙**: `value()` でモデルを読み、その否定を blocking clause として `add_clause` し、再度 `solve` する。`incremental == false` のバックエンドでは `Rebuild` アダプタで補う（遅いので最大数を制限する）。
- **バックエンド選択**: Cargo features（`backend-batsat` を既定、`backend-cadical`、`backend-z3`）で切り替える。WASM ビルドでは `backend-batsat` のみ。実行時の選択は `Box<dyn SatSolver>`、静的な選択はジェネリクスで可能にする。
- **SMT 拡張**: SAT の trait とは別に `SmtBackend`（整数・ビットベクタ項を受ける trait）を将来追加する。SAT 抽象を汚さない。
- **共通テスト**: trait ごとに適合テスト（既知の SAT/UNSAT・assumption・core・列挙）を用意し、全バックエンドに同じテストを回す。差し替えの安全性はここで担保する。

## 4. 未解決・次のラウンドで確認したい点

1. BatSat を `wasm32-unknown-unknown` で実際にビルドし、wasm サイズと実行時間を測る（ブラウザ）。
2. Alloy 的な代表問題（スコープ 5〜8 の関係モデル）で BatSat・Varisat・CaDiCaL・splr を比較ベンチする。
3. CaDiCaL の wasm32-wasip1 ビルドが現実的か（現状は build.rs に分岐がなく未確認）。
4. splr の `platform_wasm` の実態。incremental が無いため、一発求解モードの専用バックエンド候補として評価する。
5. 最終コミット日（GitHub）は今回取得できなかったので、リリース日で代用している。メンテ状況の最終判断前に確認する。

## 5. 出典

- crates.io API: https://crates.io/api/v1/crates/splr 、 /varisat 、 /batsat 、 /cadical 、 /kissat 、 /minisat 、 /rustsat 、 /rustsat-cadical 、 /rustsat-batsat 、 /z3 、 /cadical-sys
- RustSAT リポジトリ: https://github.com/chrjabs/rustsat
- RustSAT 論文（solver 表・trait 設計・WASM への言及）: https://arxiv.org/html/2505.15221v1
- RustSAT solvers モジュール: https://docs.rs/rustsat/latest/rustsat/solvers/index.html
- splr: https://github.com/shnarazk/splr
- varisat: https://github.com/jix/varisat 、 https://docs.rs/varisat/latest/varisat/solver/struct.Solver.html
- batsat: https://github.com/c-cube/batsat 、 https://docs.rs/crate/batsat/latest/source/README.md 、 https://docs.rs/batsat/latest/batsat/
- cadical crate: https://github.com/mmaroti/cadical-rs 、 https://docs.rs/cadical/latest/cadical/struct.Solver.html
- cadical-sys build.rs: https://docs.rs/crate/cadical-sys/0.7.0/source/build.rs
- Kissat: https://fmv.jku.at/kissat/
- SAT Competition 2025 solver 資料: https://cca.informatik.uni-freiburg.de/papers/BiereFallerFleuryFroleyksPollitt-SAT-Competition-2025-solvers.pdf
- z3.rs: https://github.com/prove-rs/z3.rs
- Z3 の wasm（JS ビルド）: https://npmjs.com/package/z3-solver
- Z3 wasm 化の失敗事例: https://0warning0error.github.io/posts/trying-to-intergrate-z3-into-typst/english.html
