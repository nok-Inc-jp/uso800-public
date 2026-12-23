//! rmcp のサーバー: ツールの名前・説明・入力と出力のスキーマを `Engine` につなぐ。
//!
//! どのツールも `Json<出力>` で返す（`outputSchema` と `structuredContent`、同じ JSON のテキストも付く）。
//! 仕様のエラーは通常の出力。`Err(String)`（`isError: true`）はサーバー内部の障害（panic）だけ。

use std::sync::Arc;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{Json, ServerHandler, tool, tool_handler, tool_router};

use crate::engine::{
    CheckArgs, CheckOut, DiffArgs, DiffOut, EnabledArgs, EnabledOut, Engine, EvalArgs, EvalOut,
    ExplainArgs, ExplainOut, ExploreArgs, ExploreOut, LeanExportArgs, LeanExportOut,
    ListCommandsOut, ParseOut, ReqCheckArgs, ReqCheckOut, SimulateArgs, SimulateOut, SourceArgs,
    TestArgs, TestOut, TestgenArgs, TestgenOut, TraceCheckArgs, TraceCheckOut,
};
use crate::formalize::{
    FormalizeCompareArgs, FormalizeCompareOut, FormalizeDraftArgs, FormalizeDraftOut,
    FormalizeImportArgs, FormalizeImportOut,
};

const INSTRUCTIONS: &str = "uso800 は、ソフトウェア仕様（.uso）の「嘘」（矛盾や反例）をスコープを決めた有界の検査で見つける検証器です。\n\
流れ: list_commands（文法の早見表）→ .uso を書く → parse（エラーなら fix を当てて直す）→ check（小さいスコープから）→ \
反例があれば explain と eval で調べる。\n\
実装とのずれを探すとき: testgen で実装のテストケースを作る、または実装のログを trace_check に渡す。\n\
要件を式にするとき: formalize_import（DB のスキーマ・OpenAPI から sig）・formalize_draft（要件の表から宣言の骨組み）→ \
読み方が分かれる要件は、式の候補を 2 つ以上書いて formalize_compare で分かれ目の例を出し、人に「この例は要件を満たすか」を聞いて絞る。\n\
Lean 4 で証明したいとき: lean_export で仕様を Lean のコードに書き出す（定理は sorry つき、反例は decide で検算）。\n\
注意: 結果は「このスコープでは」という意味です（bounds を必ず伝えてください）。assert・invariant・init を変えるときは、\
diff_spec の結果を人に見せて承認を得てください。性質を勝手に弱めてはいけません。";

/// MCP サーバー（`Engine` を持つ）。
#[derive(Clone)]
pub struct UsoServer {
    engine: Arc<Engine>,
    tool_router: ToolRouter<Self>,
}

impl Default for UsoServer {
    fn default() -> Self {
        UsoServer::new()
    }
}

impl UsoServer {
    pub fn new() -> UsoServer {
        UsoServer {
            engine: Arc::new(Engine::new()),
            tool_router: UsoServer::tool_router(),
        }
    }

    /// 重い処理（翻訳・求解）を別のスレッドで動かし、panic はサーバー内部の障害として返す。
    /// `spawn_blocking` のスレッドはスタックが小さい（2 MiB）ので、中で大きなスタックのスレッドに移す（bugs.md の B22）。
    async fn run<T, F>(&self, f: F) -> Result<Json<T>, String>
    where
        T: Send + 'static,
        F: FnOnce(&Engine) -> T + Send + 'static,
    {
        let engine = self.engine.clone();
        tokio::task::spawn_blocking(move || uso800_core::stack::with_big_stack(move || f(&engine)))
            .await
            .map(Json)
            .map_err(|e| format!("uso800 の内部エラー: {e}"))
    }
}

#[tool_router]
impl UsoServer {
    #[tool(
        name = "list_commands",
        description = "uso800 の文法の早見表と、渡した仕様（source か path）の check/run コマンドとテストの一覧を返す。最初に読む。"
    )]
    async fn list_commands(
        &self,
        Parameters(a): Parameters<SourceArgs>,
    ) -> Result<Json<ListCommandsOut>, String> {
        self.run(move |e| e.list_commands(&a)).await
    }

    #[tool(
        name = "parse",
        description = "仕様（source か path）の構文と型だけを検査する。{ ok, diagnostics } を返す。エラーの診断には、そのまま当てられる fix が付くことがある。"
    )]
    async fn parse(&self, Parameters(a): Parameters<SourceArgs>) -> Result<Json<ParseOut>, String> {
        self.run(move |e| e.parse(&a)).await
    }

    #[tool(
        name = "check",
        description = "仕様のコマンドを実行する（check は反例探し、run は例探し）。command（名前か番号）を省くとすべて。bounds でスコープ（default・steps・bits・scopes）を上書きでき、limits で結果の大きさを決められる。結果 JSON に result_id が付き、explain と eval で続きを調べられる。結果は有界（bounds のスコープの中）の話で、証明ではない。timeout_seconds（正の数）を渡すと、コマンドごとに SAT の時間の上限をつける（省くと上限なし）。上限に達したコマンドは status が timeout で、決着はついていない。minimize（または maximize）に atoms・sig の名前・整数の式（, でつなぐ。先の項目ほど優先）を渡すと、最小（最大）の反例・例を探し、結果に minimized（value・proven・iterations）が付く（最小はいつも bounds のスコープの中。proven が false なら、時間切れなどで最小と確かめていない）。"
    )]
    async fn check(&self, Parameters(a): Parameters<CheckArgs>) -> Result<Json<CheckOut>, String> {
        self.run(move |e| e.check(&a)).await
    }

    #[tool(
        name = "explain",
        description = "check の結果（result_id）の詳細を返す。focus なし: 切り詰める前の結果（上限は大きめ）。focus.state: その状態の全関係。focus.atom: その atom が出てくる関係。focus.property: 性質（assert・invariant・init、コマンドの名前）の部分式ごとの値。"
    )]
    async fn explain(
        &self,
        Parameters(a): Parameters<ExplainArgs>,
    ) -> Result<Json<ExplainOut>, String> {
        self.run(move |e| e.explain(&a)).await
    }

    #[tool(
        name = "eval",
        description = "check の結果（result_id）のインスタンス（反例・例）の上で式を評価する。反例の証拠の名前（s, d など）、atom の表示名（S0 など）、仕様の名前が使える。時相の結果では state で状態を選ぶ。値は bool・int・set（atom の id と label の組）。構文・型の誤りは diagnostics で返る。"
    )]
    async fn eval(&self, Parameters(a): Parameters<EvalArgs>) -> Result<Json<EvalOut>, String> {
        self.run(move |e| e.eval(&a)).await
    }

    #[tool(
        name = "explore",
        description = "check の結果（result_id。反例・例のあるもの）から、変え方を選んで別のインスタンスを探す（Alloy 6 の探索の操作）。op: fork（状態 k までは同じで、その先が違う。k が必要）・new_init（構造は同じで、初期状態が違う）・new_config（構造が違う）・new_trace（構造も初期状態も同じで、経路が違う）。fork・new_init・new_trace は時相の仕様だけ（そうでなければ E0010 で断る）。count 個まで探し、見つけたインスタンスごとの結果 JSON（新しい result_id つき。次の explore の元にできる）を返す。exhausted が true なら、このスコープにもう別のインスタンスはない。長さ（状態の数）は元のインスタンスと同じ。timeout_seconds（正の数）を渡すと、探索全体に SAT の時間の上限をつける（省くと上限なし）。上限に達すると、そこまでに見つけたインスタンスを返し、timed_out が true・exhausted が false・診断 E0902 になる（「これ以上ない」とは確かめられていない）。"
    )]
    async fn explore(
        &self,
        Parameters(a): Parameters<ExploreArgs>,
    ) -> Result<Json<ExploreOut>, String> {
        self.run(move |e| e.explore(&a)).await
    }

    #[tool(
        name = "test",
        description = "仕様（source か path）の test expect と example を実行し、テストごとの結果（pass・fail・skipped）を返す。example も実行する（代入したインスタンスが制約と本体を満たせば pass、満たさなければ fail で、反した制約を core で示す）。timeout_seconds（正の数）を渡すと、テストごとに SAT の時間の上限をつける（省くと上限なし。上限に達したテストは skipped）。against（参照の仕様のテキスト）か against_path を渡すと、人が承認した参照の仕様に対してもテストを実行し、テストごとに仕様と参照の結果が一致するか（agree・disagree・inconclusive・unresolved）を against に返す。食い違いには、インスタンスを持つ側の証拠（インスタンスかトレース）が付く。テストが使う名前が参照にないときは E0370、宣言と合わない使い方は E0371（そのテストだけ unresolved）。mutants（1〜200。seed で選び方が決まる）を渡すと、参照の仕様の変異を作り、参照で合格するテストが変異で不合格になれば殺したとして、殺せなかった変異（意味が変わらない変異かもしれない）を返す。AI が書いた仕様が、人が承認した意図からずれていないかを、証拠つきで確かめる（diff_spec の補完）。"
    )]
    async fn test(&self, Parameters(a): Parameters<TestArgs>) -> Result<Json<TestOut>, String> {
        self.run(move |e| e.test(&a)).await
    }

    #[tool(
        name = "diff_spec",
        description = "2 つの仕様（before と after。テキストか before_path・after_path）の assert・invariant・init を名前ごとに比べ、追加・削除・変更を返す。変更されたものは、既定のスコープで SAT により「同じ・強くなった・弱くなった・どちらでもない」に分類する（分類できないときは理由つき）。needs_approval が true のときは、人が承認するまでその変更を使わない。"
    )]
    async fn diff_spec(
        &self,
        Parameters(a): Parameters<DiffArgs>,
    ) -> Result<Json<DiffOut>, String> {
        self.run(move |e| e.diff_spec(&a)).await
    }

    #[tool(
        name = "req_check",
        description = "要件ファイル（requirements か requirements_path。X.requirements.md の `## 要件` の下の表）を読み、仕様（source か path。requirements_path が X.requirements.md の形なら省くと隣の X.uso）の宣言と突き合わせる（docs/spec/requirements.md）。SAT は使わない（表明が成り立つかは check の仕事）。requirements に、読み取った要件（id・text・kind・spec・examples・observe・draft）、issues に問題（E1001〜E1012。E1001〜E1005 は error、E1012 は info のヒント、それ以外は warning の注意。line は要件ファイルの行）、diagnostics に仕様の構文・型の誤りを返す。ok は、仕様が読めて対応のエラーがないときだけ true。種類は 構造・操作・安全性・活性・仮定。仕様の名前が仕様にない（E1004）、種類と宣言の種類が合わない（E1005）、活性なのに fair action がない（E1006）、どの要件からも指されない assert（E1007）、例の抜け（E1008）、あいまいな語（E1009）、観測の抜け（E1010）、仕様のない [案]（E1011）、式にすると読み方が分かれる語（E1012。または・又は・若しくは・まで・以内・すぐ・直ちに・遅滞なく・いずれか・必ず・同時に・複数・だけ・のみ・いつか。読み方の候補つき。迷うなら formalize_compare で比べる）。"
    )]
    async fn req_check(
        &self,
        Parameters(a): Parameters<ReqCheckArgs>,
    ) -> Result<Json<ReqCheckOut>, String> {
        self.run(move |e| e.req_check(&a)).await
    }

    #[tool(
        name = "formalize_compare",
        description = "要件 1 つを式にした候補（candidates: 仕様の中の引数のない pred か assert の名前。formulas: 式そのもの。名前は F1・F2…）を 2〜8 個受け取り、仕様（source か path）の事実の上で、候補の組ごとに「A なら B」を有界に検査する（docs/spec/formalize.md）。pairs に組の関係（same_in_scope・a_stronger・b_stronger・incomparable・unknown）、groups にスコープの中で同じ意味の候補のまとまり、witnesses に分かれ目の例（A は満たし B は満たさない例。真偽の並びが同じものは 1 つ）を返す。例ごとに、すべての候補の真偽（accepted_by・rejected_by）と、人への問い（question。この例は要件を満たすか）と、例そのもの（result。結果 JSON）が付く。人に例を見せて答えを聞き、答えと真偽が合わない候補を外す。candidates の vacuity は、どの例でも真（always_true_in_scope。E1205）・どの例でも偽（never_true_in_scope。E1206）の候補を知らせる。scope は for に続く文字（3 but 5 steps など。省くと既定のスコープ）。timeout_seconds（正の数）で、比べる全体に SAT の時間の上限をつける（省くと上限なし。達すると残りの検査は unknown になり、timed_out が true・注意 E1207）。候補の誤りは issues に E1201（名前がない）・E1202（引数のある pred など）・E1203（数が 2 未満か 8 超）・E1204（式が読めない）・E1212（式の数が表せる数（ビット幅で決まる）に入らない。scope に要るビット幅を足す）。結果は有界（スコープの中で同じ意味でも、大きいスコープでは分かれることがある）。"
    )]
    async fn formalize_compare(
        &self,
        Parameters(a): Parameters<FormalizeCompareArgs>,
    ) -> Result<Json<FormalizeCompareOut>, String> {
        self.run(move |e| e.formalize_compare(&a)).await
    }

    #[tool(
        name = "formalize_draft",
        description = "要件ファイル（requirements か requirements_path。X.requirements.md の `## 要件` の表）の「仕様」と「例」の列の名前から、仕様の宣言の下書き（骨組み）を作る（docs/spec/formalize.md の 3 章）。種類が 構造・仮定 なら invariant（init は init）、操作 なら action、安全性・活性 なら assert と check、fair 名前 なら fair action、例の run 名前 は run、test 名前 は test expect の項目。assert の本体は some none（わざと偽。書くまで反例が出る）、test は { } is unsat（書くまで不合格）。仕様（source か path。省くと隣の X.uso があればそれ）を渡すと、仕様にもうある名前は作らず existing に返す。text に下書き（仕様の後ろに足す分）、items に作った宣言、issues に注意（E1208 下書きを作れない要件、E1209 名前にできない文字）を返す。本体は書かない（要件の文を読んで書くのは人か AI の仕事）。"
    )]
    async fn formalize_draft(
        &self,
        Parameters(a): Parameters<FormalizeDraftArgs>,
    ) -> Result<Json<FormalizeDraftOut>, String> {
        self.run(move |e| e.formalize_draft(&a)).await
    }

    #[tool(
        name = "formalize_import",
        description = "既存の資料（input か input_path）から、sig とフィールドの下書きを作る（docs/spec/formalize.md の 4 章）。format は sql（CREATE TABLE と PostgreSQL の CREATE TYPE … AS ENUM。表は sig、外部キーは one（NOT NULL・主キー）か lone のフィールド、ENUM・CHECK (列 IN (…))・列挙型は enum、多対多の中間の表は set のフィールド。pg_dump の ALTER TABLE の主キー・外部キー・列と、パーティション（親にまとめる）も読む）か json（JSON Schema・OpenAPI の JSON。components.schemas・definitions・$defs のオブジェクトは sig、$ref は required なら one・ほかは lone（nullable なら lone）、anyOf・oneOf の $ref は和のフィールド（ID の文字列などほかの形もあれば lone）、$ref の配列は set（minItems 1 以上は some）、文字列の enum は enum）。省くと input_path の拡張子から決める。数・文字列・日時の列はコメントで残す。text に下書き（構文・型の検査を通る）、sigs に作った sig と enum、issues に E1210（読めない。error）・E1211（写せなかったもの。注意）を返す。YAML の OpenAPI は JSON にしてから渡す。"
    )]
    async fn formalize_import(
        &self,
        Parameters(a): Parameters<FormalizeImportArgs>,
    ) -> Result<Json<FormalizeImportOut>, String> {
        self.run(move |e| e.formalize_import(&a)).await
    }

    #[tool(
        name = "trace_check",
        description = "実装のログ（トレース。JSON）が、仕様（source か path）で許される動きかを調べる。log（ログそのもの）か log_path を渡す。ログの形は sigs・static・states・actions（docs/spec/conformance.md）。status は conforms（ずれなし）・diverges（ずれあり。最初のずれの場所と理由、action ごとの候補つき）・invalid_log（ログが読めない）。有限のログなので活性（eventually など）は調べない。一部の値だけを記録したログ（部分ログ）も渡せる: 値に null を書くと「未知」（var のフィールドの値、var sig の所属、static のフィールドの値）、全状態で記録しないものは最上位の \"unobserved\": [\"refunded\"] にまとめて書ける。省略は今までどおり「空」。未知があるときは SAT で、未知の値をうまく埋めると仕様どおりになるかを調べ、conforms なら埋め方（result.partial.completion。埋めたログ全体と、1 通りに決まるか）、diverges なら埋めても合わない最初の場所と矛盾に関わる制約（result.partial.core）を返す。next（1〜100）を渡すと、埋め方を最大その個数まで列挙する（result.partial.completions に found・exhausted・timed_out・list。埋め方が違う = 未知のセルが 1 つは違う。それぞれ評価器で検算済み。exhausted が true ならこれで全部）。timeout_seconds（正の数）を渡すと SAT に時間の上限をつける（省くと上限なし）。上限に達して決着がつかないと status は timeout（ずれなしとも、ずれありとも言えない。E0902）。next で列挙の途中なら、見つけた分を返し、completions.timed_out が true・exhausted が false。未知を含むログは状態 200 個まで（超えると status は resource_limit）。並行・分散の実装のログ（最上位に \"nodes\": {ノード名: [出来事, …]}。出来事は name・args・state（出来事のあとに観測した値。部分でよい）・after（他のノードの出来事 \"ノード#番号\" への前後関係）、最初の状態は init）は、各ノードの順序と after を守る全順序のうち仕様で許されるものを探す。conforms なら result.merge.order（並べ方）と merged_log、diverges なら result.merge.best_prefix（いちばん長く並べられた前半）と blocked（置けない理由）を返す。探索の上限は max_events（既定 100）・max_search（前半の検査の回数。既定 20000。超えると resource_limit）。max_assignments（1 以上。既定 1048576）は、1 つの遷移で試す引数の組の数の上限で、超えると総当たりの前に resource_limit（E0903。actions に引数を全部書いた遷移は 1 組だけなので関わらない）。ITF（Quint・Apalache のトレース形式）も渡せる: log の代わりに itf（か itf_path）、必要なら itf_map（か itf_map_path。ITF の変数・値を仕様に対応させる写像）を渡す。名前が同じ変数は写像なしで対応し、mbt::actionTaken・mbt::nondetPicks があれば action と引数にする（docs/spec/conformance.md 12 章）。"
    )]
    async fn trace_check(
        &self,
        Parameters(a): Parameters<TraceCheckArgs>,
    ) -> Result<Json<TraceCheckOut>, String> {
        self.run(move |e| e.trace_check(&a)).await
    }

    #[tool(
        name = "testgen",
        description = "仕様（source か path）から、実装のテストケースを作る。ケースは trace_check に渡せるログと同じ形。action のある仕様: accept = 仕様で到達できるトレース（count 個・steps 状態）、reject = ガードが偽の操作（実装は拒まなければならない）。構造だけの仕様: accept = 制約を満たすインスタンス、reject = invariant を 1 つだけ破るインスタンス。結果は有界（scope・steps・count のスコープ。bounds に出る）。format に itf を渡すと、ケースごとの ITF（Quint・Apalache のトレース形式）を itf に足す。timeout_seconds（正の数）を渡すと、生成全体に SAT の時間の上限をつける（省くと上限なし）。ケースを 1 つも出せずに上限に達すると status は timeout。accept の数え上げの途中なら出せた分を返し、bounds.timed_out が true・bounds.exhausted が false。"
    )]
    async fn testgen(
        &self,
        Parameters(a): Parameters<TestgenArgs>,
    ) -> Result<Json<TestgenOut>, String> {
        self.run(move |e| e.testgen(&a)).await
    }

    #[tool(
        name = "simulate",
        description = "仕様（source か path）をランダムにシミュレーションする。初期状態を SAT で選び、有効な操作を乱択して進め、遷移のたびに invariant と assert（always P の形）を見る。破れたら、そこまでのトレース（violation.log。trace_check に渡せる形）を返す。seed・runs・steps・scope で再現できる。乱択なので、反例がなくても成り立つとは言えない（bounds.complete は常に false）。調べたトレースの数・操作の回数・到達した状態の数（重複を除く）は result.stats に出る。observe に真偽値の式を渡すと、成り立つ状態に着いたトレースの数を数える。invariants は claim（既定。次の状態に課さず、破れたら反例）か assume。timeout_seconds（正の数）を渡すと、全体に SAT の時間の上限をつける（省くと上限なし）。上限に達すると status は timeout（決着がついていない。E0902）。"
    )]
    async fn simulate(
        &self,
        Parameters(a): Parameters<SimulateArgs>,
    ) -> Result<Json<SimulateOut>, String> {
        self.run(move |e| e.simulate(&a)).await
    }

    #[tool(
        name = "enabled_actions",
        description = "状態 1 つで、どの操作がどの引数で起こせるか（ガードを満たす action と引数の組）を返す。状態は、実装のログ（log か log_path と step）か、コマンドの反例・例（command と state）から取る。ガードだけを見た近似で、ガードを満たしても本体を満たす次の状態があるとは限らない。body: true で、本体まで満たす次の状態があるかも調べる（guard_only に、ガードは真なのに実行できない action が出る）。ログに未知（null・unobserved）があるときは、未知の埋め方すべてについて調べ、enabled（どう埋めても有効）・maybe（未知によっては有効）・disabled に分けて返す（例の引数つき。body は使わない）。timeout_seconds（正の数）を渡すと SAT に時間の上限をつける（省くと上限なし）。上限に達すると ok が false で、errors に kind が timeout（E0902）が付く。"
    )]
    async fn enabled_actions(
        &self,
        Parameters(a): Parameters<EnabledArgs>,
    ) -> Result<Json<EnabledOut>, String> {
        self.run(move |e| e.enabled_actions(&a)).await
    }

    #[tool(
        name = "lean_export",
        description = "仕様（source か path）を Lean 4 のコードに書き出す（docs/spec/lean4.md）。表明・test の本体は `sorry` つきの定理、check/run が見つけた反例・例は具体値の `example … := by decide`（Lean のカーネルが検算する）、`always P` の表明は帰納法の骨組み（X_init・X_step が sorry）になる。`lean` に Lean のソース、`stats` に定理の数・反例と例の数・反例があって定理にしなかった数、`warnings` に空振りの検査（E0610）や書き出せなかった反例（E0611）を返す。まだ書き出せない形は diagnostics に E06xx で返る（ok が false）。module でモジュール名、no_results: true でコマンドを実行せず（速い）事前検査の結果を含めない、max_chars で返す文字数の上限（既定 100000）を決める。定理は証明ではない: uso800 の事前検査は有界で、Lean で証明するまでは「このスコープでは」の話。"
    )]
    async fn lean_export(
        &self,
        Parameters(a): Parameters<LeanExportArgs>,
    ) -> Result<Json<LeanExportOut>, String> {
        self.run(move |e| e.lean_export(&a)).await
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for UsoServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("uso800", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}
