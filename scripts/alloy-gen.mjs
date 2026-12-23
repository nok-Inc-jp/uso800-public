// 差分テスト用のランダムな uso800 仕様の生成器。種を固定すれば同じ仕様ができる。
//
//   genStruct(seed)    構造だけの仕様（sig・継承・多重度・フィールド・量化子・閉包・集合演算・整数の `#`・列 `seq`）
//   genTemporal(seed)  小さな時相の仕様（var・enum・init・action・stuttering・always/eventually/after/until・過去の演算子）
//   fairify(text, seed) 時相の仕様の操作にランダムに公平性を付ける（Round 17。Round 23 で alloy-diff から移した）
//   genCount(seed)     解の数を比べるための、とても小さな構造の仕様（`option symmetry = off`）
//
// 型を意識して作る（関係の型は「根の sig の列」）。Alloy 側で型エラーにならないよう、比べる式の型はそろえる。
// 式はすべて括弧で包む。CLI: `node scripts/alloy-gen.mjs struct|temporal|count SEED` で仕様を標準出力に出す。

function mulberry32(a) {
  return function () {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

class Rng {
  constructor(seed) {
    this.f = mulberry32(seed >>> 0);
  }
  int(n) {
    return Math.floor(this.f() * n);
  }
  range(a, b) {
    return a + this.int(b - a + 1);
  }
  chance(p) {
    return this.f() < p;
  }
  pick(xs) {
    return xs[this.int(xs.length)];
  }
  weighted(pairs) {
    const total = pairs.reduce((a, [, w]) => a + w, 0);
    let x = this.f() * total;
    for (const [v, w] of pairs) {
      x -= w;
      if (x < 0) return v;
    }
    return pairs[pairs.length - 1][0];
  }
}

// ---- 構造の世界 ----
// world = { roots: [{name, subs, abstract, mult, kind}], fields: [{name, owner(root), ownerSig, cols:[root], arity, decl}], enums, rootOf }

function fieldDecl(r, f, rootNames, sets) {
  if (f.shape === 'unary') {
    return `${r.weighted([['one', 3], ['lone', 2], ['some', 1], ['set', sets ? 4 : 0]])} ${f.cols[0]}`;
  }
  if (f.shape === 'self') {
    return `${r.weighted([['set', 5], ['lone', 3], ['one', 1], ['some', 1]])} ${f.cols[0]}`;
  }
  if (f.shape === 'arrow') {
    const lm = r.pick(['', '', 'one', 'lone', 'some']);
    const rm = r.pick(['', '', 'one', 'lone', 'some']);
    const fm = r.pick(['', '', '', 'set', 'lone']);
    return `${fm ? fm + ' ' : ''}${f.cols[0]}${lm ? ' ' + lm : ''} ->${rm ? ' ' + rm : ''} ${f.cols[1]}`;
  }
  throw new Error(`知らないフィールドの形 ${f.shape}`);
}

function build(r, opts) {
  const w = { roots: [], fields: [], seqFields: [], enums: [], rootOf: {}, ints: !!opts.ints, seqs: !!opts.seqs };
  const names = ['A', 'B', 'C'];
  const nroots = r.range(1, opts.maxRoots ?? 3);
  for (let i = 0; i < nroots; i++) {
    const name = names[i];
    const nsub = opts.subs === false ? 0 : r.chance(0.35) ? r.range(1, 2) : 0;
    const abstract = nsub > 0 && opts.mults !== false && r.chance(0.3);
    // abstract な親の下の `lone sig` は書かない: Alloy は `lone`/`one` の子に親の原子を専用に割り当てるため、
    // 兄弟が使える原子が減る（`abstract sig B`・`sig B1 extends B`・`lone sig B2 extends B` を `for 1` で解くと
    // `some B1` が成り立たない）。uso800 は兄弟どうしで原子を取り合える。scripts/alloy-diff-known.json の注を参照
    const subs = Array.from({ length: nsub }, (_, k) => ({ name: `${name}${k + 1}`, mult: opts.mults === false ? null : r.weighted([[null, 6], ['one', 1], ['lone', abstract ? 0 : 1], ['some', 1]]) }));
    const mult = abstract || opts.mults === false ? null : r.weighted([[null, 12], ['one', 1], ['lone', 1], ['some', 1]]);
    // 部分集合 sig（`sig AS1 in A`・`in A1 + A2`）。同じ根の sig の和の部分集合で、ほかの sig と互いに素でなくてよい。
    // 数（スコープ）は書かない（Alloy・uso800 とも部分集合 sig に数は付けられない）。
    const parentsPool = [name, ...subs.map((s) => s.name)];
    const nsubset = opts.subsets === false ? 0 : r.chance(opts.subsetP ?? 0.3) ? r.range(1, 2) : 0;
    const subsets = Array.from({ length: nsubset }, (_, k) => {
      const first = r.pick(parentsPool);
      const second = parentsPool.length > 1 && r.chance(0.3) ? r.pick(parentsPool.filter((x) => x !== first)) : null;
      return {
        name: `${name}S${k + 1}`,
        parents: second ? [first, second] : [first],
        mult: opts.mults === false ? null : r.weighted([[null, 8], ['one', 1], ['lone', 1], ['some', 1]]),
      };
    });
    w.roots.push({ name, subs, subsets, abstract, mult, kind: 'plain' });
    w.rootOf[name] = name;
    for (const s of subs) w.rootOf[s.name] = name;
    for (const s of subsets) w.rootOf[s.name] = name;
  }
  if (r.chance(opts.enumP ?? 0.3)) {
    const n = r.range(2, 3);
    const vals = Array.from({ length: n }, (_, i) => `E${i}`);
    w.enums.push({ name: 'E', vals });
    w.roots.push({ name: 'E', subs: [], subsets: [], abstract: true, mult: null, kind: 'enum', vals });
    w.rootOf.E = 'E';
    for (const v of vals) w.rootOf[v] = 'E';
  }
  if (opts.strings) {
    // 文字列（宣言のない組み込みの根）。リテラルは "a" "b" "c"
    w.roots.push({ name: 'String', subs: [], subsets: [], abstract: false, mult: null, kind: 'string', vals: ['"a"', '"b"', '"c"'] });
    w.rootOf.String = 'String';
  }
  const rootNames = w.roots.map((x) => x.name);
  const plain = w.roots.filter((x) => x.kind === 'plain');
  const nf = r.range(opts.minFields ?? 0, opts.maxFields ?? 4);
  for (let i = 0; i < nf; i++) {
    const owner = r.pick(plain);
    const ownerSigs = [...owner.subs, ...(owner.subsets ?? [])];
    const ownerSig = r.chance(0.2) && ownerSigs.length ? r.pick(ownerSigs).name : owner.name;
    const shape = r.weighted([['unary', 4], ['self', opts.noSelf ? 0 : 3], ['arrow', 3], ['arrow3', opts.arrow3 ?? 0.6]]);
    const f = { name: `f${i}`, owner: owner.name, ownerSig, shape };
    if (shape === 'unary') f.cols = [r.pick(rootNames)];
    else if (shape === 'self') f.cols = [owner.name];
    else if (shape === 'arrow') f.cols = [r.pick(rootNames), r.pick(rootNames)];
    else f.cols = [r.pick(rootNames), r.pick(rootNames), r.pick(rootNames)];
    f.arity = 1 + f.cols.length;
    f.decl = shape === 'arrow3' ? arrow3Decl(r, f) : fieldDecl(r, f, rootNames, opts.sets !== false);
    w.fields.push(f);
  }
  if (opts.seqs) {
    // 列のフィールド（`s0: seq T`）。型は「持ち主 -> Int -> T」なので、ふつうの式の生成（型は根の sig の列）には混ぜず、
    // 列の演算の式（seqFormula）だけが使う
    const ns = r.range(1, 2);
    for (let i = 0; i < ns; i++) {
      const owner = r.pick(plain);
      const ownerSigs = [...owner.subs, ...(owner.subsets ?? [])];
      const ownerSig = r.chance(0.2) && ownerSigs.length ? r.pick(ownerSigs).name : owner.name;
      const elem = r.pick(rootNames.filter((n) => w.roots.find((x) => x.name === n).kind === 'plain'));
      w.seqFields.push({ name: `s${i}`, owner: owner.name, ownerSig, elem, decl: `seq ${elem}` });
    }
  }
  return w;
}

function arrow3Decl(r, f) {
  // 入れ子の矢印の多重度は、外側だけ・内側だけ・両方のどれか。両方のときは、Alloy 6.2.0 と意味が違う形を避ける:
  // 外側の左に多重度があり、外側の右が無しか `some` で、内側に `one`・`some` があると、Alloy は外側の左の多重度を課さない
  // （uso800 は課す。Round 23 で 225 通りの組み合わせを Alloy 本体と突き合わせた。grammar.md の 11 章）。その形では内側を無しか `lone` にする
  const m = () => r.pick(['', '', 'one', 'lone', 'some']);
  const mode = r.pick(['outer', 'inner', 'both']);
  let [a, b, c, d] = mode === 'both' ? [m(), m(), m(), m()] : mode === 'outer' ? [m(), m(), '', ''] : ['', '', m(), m()];
  if (a && (b === '' || b === 'some')) {
    if (c === 'one' || c === 'some') c = 'lone';
    if (d === 'one' || d === 'some') d = 'lone';
  }
  return `${f.cols[0]}${a ? ' ' + a : ''} ->${b ? ' ' + b : ''} ${c || d ? '(' : ''}${f.cols[1]}${c ? ' ' + c : ''} ->${d ? ' ' + d : ''} ${f.cols[2]}${c || d ? ')' : ''}`;
}

function sigDecls(w) {
  const out = [];
  const ownerFields = (sigName) => [...w.fields, ...w.seqFields].filter((f) => f.ownerSig === sigName);
  const body = (sigName) => {
    const fs = ownerFields(sigName);
    return fs.length ? `{\n${fs.map((f) => `  ${f.name}: ${f.decl}`).join(',\n')}\n}` : '{}';
  };
  for (const root of w.roots) {
    if (root.kind === 'enum') {
      out.push(`enum ${root.name} { ${root.vals.join(', ')} }`);
      continue;
    }
    if (root.kind === 'string') continue;
    out.push(`${root.abstract ? 'abstract ' : ''}${root.mult ? root.mult + ' ' : ''}sig ${root.name} ${body(root.name)}`);
    for (const s of root.subs) out.push(`${s.mult ? s.mult + ' ' : ''}sig ${s.name} extends ${root.name} ${body(s.name)}`);
    for (const s of root.subsets ?? []) out.push(`${s.mult ? s.mult + ' ' : ''}sig ${s.name} in ${s.parents.join(' + ')} ${body(s.name)}`);
  }
  return out;
}

// ---- 式の生成 ----
// 型は根の sig の名前の配列。env = [{name, root}]（1 項の変数）
class G {
  constructor(r, w, { ints = false, univ = true, preds = [], quant = 'any' } = {}) {
    // quant: 'any' | 'all'（`all` だけ。否定の下に出ない形のみ）| 'none'（量化子なし）。解の数の比較で、Alloy が Skolem 化して
    // 数が増える存在量化（`some x | ..`、否定の下の `all`）を避けるのに使う
    this.quant = quant;
    this.funs = [];
    this.r = r;
    this.w = w;
    this.ints = ints;
    this.univ = univ;
    this.preds = preds;
    this.nv = 0;
    this.roots = w.roots.map((x) => x.name);
  }
  fresh() {
    return `v${this.nv++}`;
  }
  sigsOf(root) {
    const rt = this.w.roots.find((x) => x.name === root);
    return [root, ...rt.subs.map((s) => s.name), ...(rt.subsets ?? []).map((s) => s.name), ...(rt.kind === 'enum' || rt.kind === 'string' ? rt.vals : [])];
  }
  // 1 項の葉
  leaf1(root, env) {
    const r = this.r;
    const opts = [];
    const sigs = this.sigsOf(root);
    opts.push([() => r.pick(sigs), 6]);
    const vars = env.filter((v) => v.root === root);
    if (vars.length) opts.push([() => r.pick(vars).name, 5]);
    // x.f（f の列が [root] で、x の型が owner）
    const refs = [];
    for (const f of this.w.fields) {
      if (f.cols.length === 1 && f.cols[0] === root) {
        for (const v of env.filter((v) => v.root === f.owner)) refs.push(`${v.name}.${f.name}`);
      }
    }
    if (refs.length) opts.push([() => r.pick(refs), 5]);
    opts.push([() => 'none', 0.7]);
    if (this.univ) opts.push([() => `(univ & ${root})`, 0.5]);
    return r.weighted(opts)();
  }
  leaf2(types, env) {
    const r = this.r;
    const [a, b] = types;
    const opts = [];
    const fs = this.w.fields.filter((f) => f.cols.length === 1 && f.owner === a && f.cols[0] === b);
    for (const f of fs) opts.push([() => f.name, 6]);
    const fr = this.w.fields.filter((f) => f.cols.length === 1 && f.owner === b && f.cols[0] === a);
    for (const f of fr) opts.push([() => `~${f.name}`, 4]);
    // 整数を使う仕様では iden・univ・`*` を使わない（Alloy の univ には Int の原子が入るが、uso800 は `Int` を使うときだけ入れる）
    if (a === b && this.univ) opts.push([() => `(${a} <: iden)`, 1]);
    // x.g（g の列が [a, b]）
    for (const f of this.w.fields) {
      if (f.cols.length === 2 && f.cols[0] === a && f.cols[1] === b) {
        for (const v of env.filter((v) => v.root === f.owner)) opts.push([() => `${v.name}.${f.name}`, 4]);
      }
    }
    return opts.length ? r.weighted(opts)() : null;
  }
  // 型 types の関係の式
  expr(types, depth, env) {
    const r = this.r;
    const k = types.length;
    const leaf = () => {
      const fs = this.funs.filter((f) => f.ret.length === k && f.ret.every((t, i) => t === types[i]));
      if (fs.length && r.chance(0.35)) {
        const f = r.pick(fs);
        return `${f.name}[${f.params.map((t) => this.leaf1(t, env)).join(', ')}]`;
      }
      if (k === 1) return this.leaf1(types[0], env);
      const l = k === 2 ? this.leaf2(types, env) : null;
      if (l) return l;
      // 直積で作る
      const mid = Math.max(1, Math.floor(k / 2));
      return `(${this.expr(types.slice(0, mid), 0, env)} -> ${this.expr(types.slice(mid), 0, env)})`;
    };
    if (depth <= 0) return leaf();
    const d = depth - 1;
    const choice = r.weighted([
      ['leaf', 3],
      ['setop', 4],
      ['join', 3],
      ['product', k >= 2 ? 1.5 : 0],
      ['transpose', k === 2 ? 1.5 : 0],
      ['closure', k === 2 && types[0] === types[1] ? 2.5 : 0],
      ['restrict', 1.5],
      ['override', k === 2 ? 0.8 : 0],
      ['compr', k === 1 ? 1.2 : 0],
      ['ite', 0.7],
    ]);
    switch (choice) {
      case 'leaf':
        return leaf();
      case 'setop': {
        const op = r.pick(['+', '+', '&', '-']);
        return `(${this.expr(types, d, env)} ${op} ${this.expr(types, d, env)})`;
      }
      case 'join': {
        // 左 = prefix + [m]、右 = [m] + suffix（prefix + suffix = types）
        const p = r.int(k + 1);
        const m = r.pick(this.roots);
        const left = [...types.slice(0, p), m];
        const right = [m, ...types.slice(p)];
        return `(${this.expr(left, d, env)} >> ${this.expr(right, d, env)})`;
      }
      case 'product': {
        const p = r.range(1, k - 1);
        return `(${this.expr(types.slice(0, p), d, env)} -> ${this.expr(types.slice(p), d, env)})`;
      }
      case 'transpose':
        return `~${this.expr([types[1], types[0]], d, env)}`;
      case 'closure':
        return `${r.pick(this.univ ? ['^', '^', '*'] : ['^'])}${this.expr(types, d, env)}`;
      case 'restrict': {
        if (r.chance(0.5)) return `(${this.expr([types[0]], d, env)} <: ${this.expr(types, d, env)})`;
        return `(${this.expr(types, d, env)} :> ${this.expr([types[k - 1]], d, env)})`;
      }
      case 'override':
        return `(${this.expr(types, d, env)} ++ ${this.expr(types, d, env)})`;
      case 'compr': {
        const v = this.fresh();
        return `{${v}: ${types[0]} | ${this.formula(d, [...env, { name: v, root: types[0] }])}}`;
      }
      case 'ite':
        return `(${this.formula(d, env)} => ${this.expr(types, d, env)} else ${this.expr(types, d, env)})`;
      default:
        return leaf();
    }
  }
  randTypes(maxArity = 2) {
    const r = this.r;
    const k = r.weighted([[1, 6], [2, 3], [3, maxArity >= 3 ? 0.6 : 0]]);
    // フィールドの型から選ぶ（空の式ばかりにならないよう）
    if (k >= 2 && this.w.fields.length && r.chance(0.7)) {
      const f = r.pick(this.w.fields);
      const t = [f.owner, ...f.cols];
      if (t.length >= k) return t.slice(0, k);
    }
    return Array.from({ length: k }, () => r.pick(this.roots));
  }
  intExpr(depth, env) {
    const r = this.r;
    if (depth <= 0 || r.chance(0.5)) {
      return r.weighted([[() => `#${this.expr(this.randTypes(2), 1, env)}`, 5], [() => String(r.int(4)), 3]])();
    }
    const op = r.weighted([['plus', 3], ['minus', 2], ['mul', 1], ['div', 1], ['rem', 0.7], ['sum', 1]]);
    if (op === 'sum') {
      const root = r.pick(this.roots);
      const v = this.fresh();
      const e2 = [...env, { name: v, root }];
      return `(sum ${v}: ${root} | #${this.expr(this.randTypes(2), 1, e2)})`;
    }
    if (op === 'div' || op === 'rem') return `${op}[${this.intExpr(depth - 1, env)}, ${r.range(1, 3)}]`;
    if (op === 'mul') return `mul[#${this.expr([r.pick(this.roots)], 1, env)}, ${r.range(0, 3)}]`;
    return `${op}[${this.intExpr(depth - 1, env)}, ${this.intExpr(depth - 1, env)}]`;
  }
  formula(depth, env) {
    const r = this.r;
    const atom = () => {
      const c = r.weighted([['mult', 5], ['in', 4], ['eq', 3], ['neq', 1], ['int', this.ints ? 3 : 0], ['pred', this.preds.length ? 2 : 0], ['seq', this.w.seqFields.length ? 9 : 0]]);
      if (c === 'seq') return this.seqFormula(r.range(0, 2), env);
      if (c === 'mult') {
        const t = this.randTypes(3);
        return `(${r.pick(['some', 'some', 'no', 'lone', 'one'])} ${this.expr(t, 1, env)})`;
      }
      if (c === 'int') {
        const op = r.pick(['=', '<', '>', '<=', '>=', '!=']);
        return `(${this.intExpr(1, env)} ${op} ${this.intExpr(1, env)})`;
      }
      if (c === 'pred') return this.callPred(env);
      const t = this.randTypes(3);
      const op = c === 'in' ? 'in' : c === 'eq' ? '=' : '!=';
      return `(${this.expr(t, 2, env)} ${op} ${this.expr(t, 2, env)})`;
    };
    if (depth <= 0) return atom();
    const d = depth - 1;
    const neg = this.quant === 'any' ? 1 : 0;
    const c = r.weighted([['atom', 3], ['not', neg], ['and', 2], ['or', 1.5], ['implies', 1.5 * neg], ['iff', 0.8 * neg], ['quant', this.quant === 'none' ? 0 : 5], ['let', 0.7], ['ite', 0.4 * neg]]);
    switch (c) {
      case 'atom':
        return atom();
      case 'not':
        return `(not ${this.formula(d, env)})`;
      case 'and':
        return `(${this.formula(d, env)} and ${this.formula(d, env)})`;
      case 'or':
        return `(${this.formula(d, env)} or ${this.formula(d, env)})`;
      case 'implies':
        return `(${this.formula(d, env)} implies ${this.formula(d, env)})`;
      case 'iff':
        return `(${this.formula(d, env)} iff ${this.formula(d, env)})`;
      case 'ite':
        return `(${this.formula(d, env)} implies ${this.formula(d, env)} else ${this.formula(d, env)})`;
      case 'let': {
        const root = r.pick(this.roots);
        const v = this.fresh();
        return `(let ${v} = ${this.expr([root], 1, env)} | ${this.formula(d, [...env, { name: v, root }])})`;
      }
      default: {
        const any = this.quant === 'any';
        const q = r.weighted([['all', 4], ['some', any ? 4 : 0], ['no', any ? 1.5 : 0], ['lone', any ? 1 : 0], ['one', any ? 1.5 : 0]]);
        const root = r.pick(this.roots);
        const n = r.weighted([[1, 6], [2, 2.5]]);
        const vs = Array.from({ length: n }, () => this.fresh());
        const disj = n === 2 && r.chance(0.4);
        const dom = r.chance(0.2) ? this.expr([root], 1, env) : root;
        const e2 = [...env, ...vs.map((v) => ({ name: v, root }))];
        return `(${q} ${disj ? 'disj ' : ''}${vs.join(', ')}: ${dom} | ${this.formula(d, e2)})`;
      }
    }
  }
  // ---- 列（`seq`。Round 17）----
  // 列の式: `x.s0`（x は持ち主の変数）と、その上の列の演算。範囲外の添字を使わない（Alloy と uso800 で決め方が違うため）よう、
  // 添字は 0 の位置に要素があるとき（`some S`）の 0 だけにして、その条件を式の外側の連言に置く
  seqExpr(f, x, depth, env, guards) {
    const r = this.r;
    const base = `${x}.${f.name}`;
    if (depth <= 0 || r.chance(0.3)) return base;
    const d = depth - 1;
    const sub = () => this.seqExpr(f, x, d, env, guards);
    const e = () => this.expr([f.elem], 1, env);
    const op = r.weighted([['add', 4], ['rest', 3], ['butlast', 2], ['append', 2], ['setAt', 2], ['insert', 2], ['delete', 2], ['subseq', 1.5]]);
    switch (op) {
      case 'add':
        return `add[${sub()}, ${e()}]`;
      case 'rest':
        return `rest[${sub()}]`;
      case 'butlast':
        return `butlast[${sub()}]`;
      case 'append':
        return `append[${sub()}, ${sub()}]`;
      case 'setAt': {
        const s0 = sub();
        guards.push(`(some ${s0})`);
        return `setAt[${s0}, 0, ${e()}]`;
      }
      case 'insert':
        // 0 は、空の列でも先頭に入れられる位置（`afterLastIdx`）
        return `insert[${sub()}, 0, ${e()}]`;
      case 'delete': {
        const s0 = sub();
        guards.push(`(some ${s0})`);
        return `delete[${s0}, 0]`;
      }
      default: {
        const s0 = sub();
        guards.push(`(#${s0} >= 2)`);
        return `subseq[${s0}, 0, 1]`;
      }
    }
  }
  seqFormula(depth, env) {
    const r = this.r;
    const f = r.pick(this.w.seqFields);
    // 持ち主の変数。なければ量化子で作る
    const own = env.filter((v) => v.root === f.owner);
    let x;
    let wrap = null;
    if (own.length) x = r.pick(own).name;
    else {
      x = this.fresh();
      wrap = r.weighted([['all', 4], ['some', this.quant === 'any' ? 4 : 0], ['no', this.quant === 'any' ? 1 : 0]]);
    }
    const guards = [];
    const S = () => this.seqExpr(f, x, depth, env, guards);
    const E = () => this.expr([f.elem], 1, env);
    const c = r.weighted([['empty', 2], ['dups', 2], ['len', 3], ['first', 2], ['last', 1.5], ['elems', 2], ['inds', 1], ['eq', 5], ['idx', 2], ['some', 1.5]]);
    let body;
    switch (c) {
      case 'empty':
        body = `(isEmpty[${S()}])`;
        break;
      case 'dups':
        body = `(hasDups[${S()}])`;
        break;
      case 'len':
        body = `(#${S()} ${r.pick(['=', '<', '>', '<=', '>=', '!='])} ${r.int(4)})`;
        break;
      case 'first':
        body = `(first[${S()}] ${r.pick(['in', '=', '!='])} ${E()})`;
        break;
      case 'last':
        body = `(last[${S()}] = first[${S()}])`;
        break;
      case 'elems':
        body = `(elems[${S()}] ${r.pick(['in', '='])} ${E()})`;
        break;
      case 'inds':
        body = `(inds[${S()}] = inds[${S()}])`;
        break;
      case 'idx': {
        const s0 = S();
        body = r.chance(0.5) ? `(idxOf[${s0}, ${E()}] = lastIdxOf[${s0}, ${E()}])` : `(some idxOf[${s0}, ${E()}])`;
        break;
      }
      case 'some':
        body = `(${r.pick(['some', 'no', 'lone', 'one'])} ${S()})`;
        break;
      default:
        body = `(${S()} ${r.pick(['=', '=', '!=', 'in'])} ${S()})`;
    }
    if (guards.length) body = `(${guards.join(' and ')} and ${body})`;
    return wrap ? `(${wrap} ${x}: ${f.owner} | ${body})` : body;
  }
  callPred(env) {
    const r = this.r;
    const p = r.pick(this.preds);
    const args = p.params.map((root) => this.expr([root], 1, env));
    return `${p.name}[${args.join(', ')}]`;
  }
}

function scopeText(r, w, { steps = null, bits = null, seq = null, maxN = 3, exactP = 0.2 } = {}) {
  const n = r.range(1, maxN);
  const parts = [];
  const eff = {};
  for (const root of w.roots) {
    if (root.kind === 'enum' || root.kind === 'string' || root.mult === 'one') {
      eff[root.name] = 99;
      continue;
    }
    if (r.chance(0.35)) {
      const exactly = r.chance(exactP) && !root.abstract && !root.mult && !root.subs.length;
      let c = r.range(root.mult === 'some' ? 1 : 0, 3);
      if (root.mult === 'lone') c = Math.min(c, 1);
      if (exactly) c = Math.max(1, c);
      parts.push(`${exactly ? 'exactly ' : ''}${c} ${root.name}`);
      eff[root.name] = c;
    } else eff[root.name] = n;
    // abstract な親の子には数を書かない: Alloy は、書かれた数を親の原子の割り当て（兄弟の取り分・親の数の合計）に使うため、
    // `abstract sig A`・`sig A1 extends A`・`sig A2 extends A` を `for 1, 1 A1` で解くと兄弟の取り分が変わる。uso800 は
    // 高々 N の上限として扱う。scripts/alloy-diff-known.json の注を参照
    for (const s of root.abstract ? [] : root.subs) {
      if (s.mult === 'one') continue;
      if (r.chance(0.25)) {
        let c = r.range(s.mult === 'some' ? 1 : 0, Math.min(3, eff[root.name]));
        if (s.mult === 'some') c = Math.max(1, c);
        if (s.mult === 'lone') c = Math.min(c, 1);
        if (c < 0 || (s.mult === 'some' && c < 1)) continue;
        parts.push(`${c} ${s.name}`);
      }
    }
  }
  if (bits) parts.push(`${bits} bits`);
  if (seq) parts.push(`${seq} seq`);
  if (steps) parts.push(`${steps} steps`);
  return `for ${n}${parts.length ? ', ' + parts.join(', ') : ''}`;
}

// 論理式の本体の調整: 時々 invariant を入れる
export function genStruct(seed) {
  const r = new Rng(seed);
  // 列を使う仕様は、添字の整数が要るので整数も使う（整数を使う仕様では univ・iden・`*` を使わない）
  // （既存の種で同じ仕様ができるよう、列を使うかどうかは別の乱数で決める）
  const seqs = new Rng((seed ^ 0x5e9) >>> 0).chance(0.2);
  const ints = seqs ? (r.chance(0.3), true) : r.chance(0.3);
  const w = build(r, { ints, seqs, strings: r.chance(0.2) && !seqs });
  const g = new G(r, w, { ints, univ: !ints });
  const lines = [];
  lines.push(`// alloy-gen struct seed=${seed}`);
  if (ints && r.chance(0.3)) lines.push('option overflow = wrap');
  lines.push(...sigDecls(w));
  // 述語
  const preds = [];
  const np = r.chance(0.5) ? r.range(1, 2) : 0;
  for (let i = 0; i < np; i++) {
    const params = Array.from({ length: r.range(1, 2) }, () => r.pick(g.roots));
    const names = params.map((_, k) => `p${k}`);
    const env = params.map((root, k) => ({ name: names[k], root }));
    const body = g.formula(2, env);
    lines.push(`pred q${i}[${names.map((n, k) => `${n}: ${params[k]}`).join(', ')}] { ${body} }`);
    preds.push({ name: `q${i}`, params });
    g.preds = [...preds];
  }
  // 関数（集合を返す）
  const nfun = r.chance(0.35) ? r.range(1, 2) : 0;
  for (let i = 0; i < nfun; i++) {
    const params = Array.from({ length: r.range(1, 2) }, () => r.pick(g.roots));
    const ret = r.chance(0.7) ? [r.pick(g.roots)] : [r.pick(g.roots), r.pick(g.roots)];
    const names = params.map((_, k) => `a${k}`);
    const env = params.map((root, k) => ({ name: names[k], root }));
    const body = g.expr(ret, 2, env);
    lines.push(`fun g${i}[${names.map((n, k) => `${n}: ${params[k]}`).join(', ')}]: set ${ret.join(' -> ')} { ${body} }`);
    g.funs.push({ name: `g${i}`, params, ret });
  }
  const nfact = r.weighted([[0, 3], [1, 4], [2, 2]]);
  for (let i = 0; i < nfact; i++) lines.push(`invariant { ${g.formula(2, [])} }`);
  // 表明
  const nassert = r.chance(0.3) ? 1 : 0;
  for (let i = 0; i < nassert; i++) lines.push(`assert As${i} { ${g.formula(2, [])} }`);
  const ncmd = r.range(3, 5);
  // 列は添字の整数が要るが、整数の原子（2^bits 個）が多いと列を含む関係が大きくなりすぎるので、小さい bits にする
  const bits = seqs ? 4 : ints ? 6 : null;
  for (let i = 0; i < ncmd; i++) {
    const body = g.formula(r.range(1, 3), []);
    const sc = scopeText(r, w, { bits, seq: seqs ? r.range(1, 3) : null });
    if (nassert && r.chance(0.2)) lines.push(`check As0 ${sc}`);
    else if (preds.length && r.chance(0.12)) lines.push(`run ${r.pick(preds).name} ${sc}`);
    else lines.push(`${r.chance(0.5) ? 'check' : 'run'} { ${body} } ${sc}`);
  }
  return lines.join('\n') + '\n';
}

// ---- 解の数: とても小さな構造 ----
export function genCount(seed) {
  const r = new Rng(seed);
  const w = build(r, { maxRoots: 2, subs: false, subsets: false, enumP: 0.2, maxFields: 2, minFields: 0, arrow3: 0 });
  // Alloy の `next()` は Skolem 定数の違いも別の解として数える（`some x | ..` の x の選び方など）。uso800 は sig・フィールドの
  // 違いだけを数えるので、Skolem 化されうる形（存在量化・否定の下の全称量化）は避ける
  const g = new G(r, w, { univ: false, quant: 'all' });
  const gc = new G(r, w, { univ: false, quant: 'none' });
  const lines = ['option symmetry = off', `// alloy-gen count seed=${seed}`, ...sigDecls(w)];
  const nfact = r.weighted([[0, 3], [1, 4], [2, 1]]);
  for (let i = 0; i < nfact; i++) lines.push(`invariant { ${g.formula(1, [])} }`);
  const ncmd = r.range(2, 3);
  for (let i = 0; i < ncmd; i++) {
    // 原子の数を 2 までにして、解の数が数千を超えないようにする
    if (r.chance(0.65)) lines.push(`run { ${g.formula(r.range(0, 2), [])} } for ${r.range(1, 2)}`);
    else lines.push(`check { ${gc.formula(r.range(0, 2), [])} } for ${r.range(1, 2)}`);
  }
  return lines.join('\n') + '\n';
}

// ---- 時相 ----
export function genTemporal(seed) {
  const r = new Rng(seed);
  const lines = [`// alloy-gen temporal seed=${seed}`];
  if (r.chance(0.25)) lines.push('option stutter = off');
  const nst = r.range(2, 3);
  const sv = Array.from({ length: nst }, (_, i) => `S${i}`);
  lines.push(`enum St { ${sv.join(', ')} }`);
  lines.push('sig Q {}');
  const useSess = r.chance(0.3);
  // P の var フィールド
  const pf = [
    { n: 'st', decl: 'var st: one St', ty: 'St', kind: 'one' },
  ];
  if (r.chance(0.7)) pf.push({ n: 'lnk', decl: `var lnk: ${r.pick(['lone', 'set'])} Q`, ty: 'Q', kind: 'set' });
  if (r.chance(0.35)) pf.push({ n: 'mate', decl: `var mate: ${r.pick(['lone', 'set'])} P`, ty: 'P', kind: 'set' });
  if (r.chance(0.3)) pf.push({ n: 'tag', decl: 'tag: lone Q', ty: 'Q', kind: 'static' });
  if (r.chance(0.3)) pf.push({ n: 'map', decl: `var map: ${r.pick(['set', 'lone'])} (Q -> Q)`.replace('lone (Q -> Q)', 'Q one -> Q').replace('set (Q -> Q)', 'Q -> Q'), ty: 'Q', kind: 'map' });
  lines.push(`sig P {\n${pf.map((f) => '  ' + f.decl).join(',\n')}\n}`);
  if (r.chance(0.3)) lines.push(`one sig L { var cur: lone P }`);
  const hasL = lines.some((l) => l.startsWith('one sig L'));
  if (useSess) lines.push('var sig Sess { var owner: one P }');
  // init
  const initParts = [];
  if (r.chance(0.8)) initParts.push(`all p: P | p.st = ${r.pick(sv)}`);
  const hasLnk = pf.some((f) => f.n === 'lnk');
  const hasMate = pf.some((f) => f.n === 'mate');
  const hasMap = pf.some((f) => f.n === 'map');
  if (hasLnk && r.chance(0.6)) initParts.push('all p: P | no p.lnk');
  if (hasMate && r.chance(0.5)) initParts.push('all p: P | no p.mate');
  if (pf.some((f) => f.n === 'map') && r.chance(0.5)) initParts.push('all p: P | no p.map');
  if (useSess) initParts.push('no Sess');
  if (hasL && r.chance(0.5)) initParts.push('no L.cur');
  if (initParts.length) lines.push(`init {\n${initParts.map((x) => '  ' + x).join('\n')}\n}`);
  // 不変条件
  if (hasMate && r.chance(0.4)) lines.push('invariant { all p: P | not (p in p.mate) }');
  // action
  const acts = [];
  const actMeta = [];
  // 引数の型の並び（`disj p, q: P` なら P, P）
  const paramTypes = (params) => {
    const out = [];
    for (const m of params.replace(/^disj /, '').matchAll(/(\w+(?:, \w+)*): (\w+)/g)) {
      for (const _ of m[1].split(', ')) out.push(m[2]);
    }
    return out;
  };
  const nact = r.chance(0.08) ? 0 : r.range(1, 3);
  const stateAtom = (v) => `${v}.st = ${r.pick(sv)}`;
  for (let i = 0; i < nact; i++) {
    const kind = r.weighted([
      ['move', 5],
      ['link', hasLnk ? 3 : 0],
      ['mate', hasMate ? 2 : 0],
      ['nondet', 1.5],
      ['full', 0.6],
      ['pair', hasMate ? 1.5 : 0],
      ['map', hasMap ? 2 : 0],
      ['nbr', 1],
      ['sess', useSess ? 3 : 0],
      ['cur', hasL ? 2 : 0],
    ]);
    const nm = `a${i}`;
    let params, body;
    if (kind === 'move') {
      params = 'p: P';
      body = [stateAtom('p'), `p.st' = ${r.pick(sv)}`];
      if (r.chance(0.3)) body.unshift(`some Q`);
    } else if (kind === 'nondet') {
      params = 'p: P';
      body = [stateAtom('p'), `p.st' in ${sv.slice(0, 2).join(' + ')}`];
    } else if (kind === 'link') {
      params = 'p: P, q: Q';
      body = [r.pick([stateAtom('p'), `no p.lnk`, `not (q in p.lnk)`]), r.pick([`p.lnk' = p.lnk + q`, `p.lnk' = q`, `p.lnk' = none`, `p.lnk' in p.lnk + q`])];
      if (r.chance(0.4)) body.push(`p.st' = ${r.pick(sv)}`);
    } else if (kind === 'mate') {
      params = 'p: P, q: P';
      body = [`p != q`, r.pick([`p.mate' = p.mate + q`, `p.mate' = q`, `no p.mate'`]), r.pick([stateAtom('p'), stateAtom('q')])];
    } else if (kind === 'pair') {
      params = 'disj p, q: P';
      body = [stateAtom('p'), r.pick([`p.mate' = p.mate + q`, `q.mate' = q.mate + p`, `p.mate' = q and q.mate' = p`])];
    } else if (kind === 'map') {
      params = 'p: P, q: Q';
      body = [r.pick([`no p.map`, 'some p.map', stateAtom('p')]), r.pick([`p.map' = p.map + (q -> q)`, `p.map' = q -> q`, `no p.map'`])];
    } else if (kind === 'nbr') {
      params = 'p: P';
      body = [stateAtom('p'), `p.st' = ${r.pick(sv)}`, `all x: P - p | x.st' = x.st`];
    } else if (kind === 'full') {
      params = 'p: P';
      body = [stateAtom('p'), `all x: P | x.st' = ${r.pick(sv)}`];
    } else if (kind === 'sess') {
      if (r.chance(0.5)) {
        params = 'p: P';
        body = [`some s: Sess' - Sess | s.owner' = p and Sess' = Sess + s`];
      } else {
        params = 's: Sess';
        body = ['Sess\' = Sess - s'];
      }
    } else {
      params = 'p: P';
      body = [r.pick([`no L.cur`, `L.cur = p`, stateAtom('p')]), r.pick([`L.cur' = p`, `no L.cur'`])];
    }
    acts.push(`action ${nm}[${params}] {\n${body.map((x) => '  ' + x).join('\n')}\n}`);
    actMeta.push({ nm, types: paramTypes(params) });
  }
  lines.push(...acts);
  // 時相の式
  const atoms = [];
  atoms.push(() => `p.st = ${r.pick(sv)}`);
  // 時相の式の中の `'`（次の状態の値）
  atoms.push(() => `p.st' = ${r.pick(sv)}`, () => `p.st' != p.st`);
  if (hasLnk) atoms.push(() => `some p.lnk`, () => `no p.lnk`);
  if (hasMate) atoms.push(() => `some p.mate`);
  if (hasMap) atoms.push(() => `some p.map`, () => `no p.map`);
  if (useSess) atoms.push(() => 'some Sess', () => 'no Sess', () => 'p in Sess.owner', () => "Sess' = Sess", () => "some Sess' - Sess");
  if (hasL) atoms.push(() => 'p in L.cur', () => 'no L.cur');
  // 操作の発生（Round 26）。別の乱数で決める（既存の種の仕様を変えないため）。引数は、P は量化の変数 `p`、
  // それ以外は存在量化する
  if (new Rng((seed ^ 0x0cc26) >>> 0).chance(0.4) && actMeta.length) {
    atoms.push(() => {
      const a = r.pick(actMeta);
      const quant = [];
      const args = a.types.map((t, i) => {
        if (t === 'P' && i === 0) return 'p';
        quant.push(`x${i}: ${t}`);
        return `x${i}`;
      });
      const call = `${a.nm}[${args.join(', ')}]`;
      return quant.length ? `(some ${quant.join(', ')} | ${call})` : call;
    });
  }
  const pAtom = () => r.pick(atoms)();
  // pd: 過去の演算子の入れ子の深さ（uso800 の上限は 3 段。ここでは 2 段まで）
  // （既存の種で同じ仕様ができるよう、過去の演算子を使うかどうかは別の乱数で決める）
  const past = new Rng((seed ^ 0x9a57) >>> 0).chance(0.35);
  const tform = (d, pd = 0) => {
    if (d <= 0) return r.chance(0.8) ? pAtom() : `(${pAtom()} and ${pAtom()})`;
    const pw = past && pd < 2 ? 1 : 0;
    const c = r.weighted([['always', 3], ['eventually', 3], ['after', 2], ['until', 2], ['and', 1.5], ['or', 1.5], ['implies', 2], ['not', 1], ['atom', 1], ['before', 2 * pw], ['once', 2 * pw], ['historically', 1.5 * pw], ['since', 1.5 * pw], ['triggered', 1 * pw]]);
    switch (c) {
      case 'before':
      case 'once':
      case 'historically':
        return `(${c} ${tform(d - 1, pd + 1)})`;
      case 'since':
      case 'triggered':
        return `(${tform(d - 1, pd + 1)} ${c} ${tform(d - 1, pd + 1)})`;
      case 'always':
        return `(always ${tform(d - 1)})`;
      case 'eventually':
        return `(eventually ${tform(d - 1)})`;
      case 'after':
        return `(after ${tform(d - 1)})`;
      case 'until':
        return `(${tform(d - 1)} until ${tform(d - 1)})`;
      case 'and':
        return `(${tform(d - 1)} and ${tform(d - 1)})`;
      case 'or':
        return `(${tform(d - 1)} or ${tform(d - 1)})`;
      case 'implies':
        return `(${tform(d - 1)} implies ${tform(d - 1)})`;
      case 'not':
        return `(not ${tform(d - 1)})`;
      default:
        return pAtom();
    }
  };
  const top = () => {
    // p を量化する（全体が時相式）
    const q = r.weighted([['all', 4], ['some', 4], ['no', 1], ['one', 1]]);
    const noP = useSess && r.chance(0.2);
    if (noP) return r.chance(0.5) ? `(${r.pick(['always', 'eventually'])} ${r.pick(['some Sess', 'no Sess'])})` : `(eventually (some Sess and after no Sess))`;
    return `(${q} p: P | ${tform(r.range(1, 3))})`;
  };
  const ncmd = r.range(3, 5);
  for (let i = 0; i < ncmd; i++) {
    const np = r.range(1, 3);
    const steps = r.range(2, 7);
    const sc = `for ${np} P, ${r.range(1, 2)} Q${useSess ? `, ${r.range(1, 2)} Sess` : ''}, ${steps} steps`;
    lines.push(`${r.chance(0.55) ? 'check' : 'run'} { ${top()} } ${sc}`);
  }
  return lines.join('\n') + '\n';
}

// ---- 部分インスタンス（Round 26） ----
// 構造の仕様に、ランダムな `inst`（下界 `ni`・上界 `in`・ちょうど `=`）を付け、コマンドを `inst` つきにする。
// 部分集合 sig・整数・文字列・列は使わない（`inst` が対応しない）。`one sig` と enum の値は、その名前で原子を指せる。
// 矛盾する境界（型検査が E036x で断るもの）は、alloy_export が「仕様ごと比べられない」にする。
export function genInst(seed) {
  const r = new Rng(seed);
  const w = build(r, { ints: false, seqs: false, strings: false, subsets: false, maxRoots: 2, maxFields: 3, enumP: 0.3, arrow3: 0 });
  const g = new G(r, w, { ints: false, univ: true });
  const lines = [`// alloy-gen inst seed=${seed}`, ...sigDecls(w)];
  const nfact = r.weighted([[0, 3], [1, 3], [2, 1]]);
  for (let i = 0; i < nfact; i++) lines.push(`invariant { ${g.formula(2, [])} }`);
  const plain = w.roots.filter((x) => x.kind === 'plain');
  const atomsOf = {};
  for (const R of plain) atomsOf[R.name] = Array.from({ length: r.range(1, 3) }, (_, k) => `${R.name.toLowerCase()}${k + 1}`);
  const lit = (a) => '`' + a;
  const setText = (names) => (names.length ? names.join(' + ') : 'none');
  const items = [];
  const hasUpper = {};
  for (const R of plain) {
    if (R.mult === 'one') continue;
    if (!r.chance(0.6)) continue;
    const op = r.pick(['=', 'in', 'ni']);
    let atoms = atomsOf[R.name].filter(() => r.chance(0.6));
    if (R.mult === 'lone') atoms = atoms.slice(0, 1);
    // `=`・`in` の集合は、`one sig` の子の原子（その sig の名前）を含めないと矛盾する
    const ones = op === 'ni' ? [] : R.subs.filter((x) => x.mult === 'one').map((x) => x.name);
    items.push(`${R.name} ${op} ${setText([...atoms.map(lit), ...ones])}`);
    if (op !== 'ni') hasUpper[R.name] = true;
    if (op === 'in' && atoms.length && r.chance(0.4)) items.push(`${R.name} ni ${lit(r.pick(atoms))}`);
  }
  // 子の sig の下界（親に上界がないときだけ。あれば親の上界の中の原子にしないと矛盾する）
  for (const R of plain) {
    if (hasUpper[R.name] || R.mult === 'one') continue;
    for (const sub of R.subs) {
      if (sub.mult === 'one' || sub.mult === 'lone' || !r.chance(0.3)) continue;
      items.push(`${sub.name} ni ${lit(r.pick(atomsOf[R.name]))}`);
    }
  }
  const colAtoms = (root) => {
    const rt = w.roots.find((x) => x.name === root);
    if (rt.kind === 'plain') return atomsOf[root].map(lit);
    if (rt.kind === 'enum') return rt.vals;
    return [];
  };
  for (const f of w.fields) {
    if (f.shape === 'arrow3' || !r.chance(0.6)) continue;
    const cols = [f.owner, ...f.cols];
    const pools = cols.map(colAtoms);
    if (pools.some((p) => !p.length)) continue;
    const tuples = [];
    const n = r.range(0, 3);
    for (let i = 0; i < n; i++) tuples.push(pools.map((p) => r.pick(p)).join(' -> '));
    const uniq = [...new Set(tuples)];
    const op = r.pick(['=', 'in', 'ni', 'ni']);
    items.push(`${f.name} ${op} ${setText(uniq)}`);
  }
  lines.push(`inst T {\n${items.map((x) => '  ' + x).join('\n')}\n}`);
  const ncmd = r.range(3, 4);
  for (let i = 0; i < ncmd; i++) {
    const body = g.formula(r.range(1, 3), []);
    lines.push(`${r.chance(0.5) ? 'check' : 'run'} { ${body} } for ${r.range(1, 3)}, inst T`);
  }
  return lines.join('\n') + '\n';
}

// 時相の仕様（genTemporal）に `inst` を足し、コマンドを `inst` つきにする。`var` のフィールドの境界は状態 0 だけ。
export function instifyTemporal(text, seed) {
  const r = new Rng((seed ^ 0x1257) >>> 0);
  const vals = (/enum St \{ ([^}]*) \}/.exec(text)?.[1] ?? 'S0').split(',').map((x) => x.trim());
  const has = (re) => re.test(text);
  const items = [];
  const withQ = r.chance(0.7);
  items.push(r.chance(0.3) ? 'P = `p1' : 'P ni `p1');
  if (withQ) items.push('Q ni `q1');
  if (r.chance(0.7)) items.push(`st ${r.pick(['ni', 'in', '='])} \`p1 -> ${r.pick(vals)}`);
  if (withQ && has(/var lnk/) && r.chance(0.6)) items.push(`lnk ${r.pick(['ni', 'in'])} \`p1 -> \`q1`);
  if (has(/var mate/) && r.chance(0.6)) items.push(`mate ${r.pick(['ni', 'in'])} \`p1 -> \`p1`);
  if (withQ && has(/\btag:/) && r.chance(0.6)) items.push(`tag ${r.pick(['ni', 'in'])} \`p1 -> \`q1`);
  if (withQ && has(/var map/) && r.chance(0.5)) items.push('map in `p1 -> `q1 -> `q1');
  if (has(/one sig L/) && r.chance(0.5)) items.push(`cur ${r.pick(['ni', 'in'])} L -> \`p1`);
  const lines = text.split('\n');
  const first = lines.findIndex((l) => /^(check|run) /.test(l));
  const out = [];
  lines.forEach((l, i) => {
    if (i === first) out.push(`inst T {\n${items.map((x) => '  ' + x).join('\n')}\n}`);
    out.push(/^(check|run) /.test(l) ? `${l}, inst T` : l);
  });
  return out.join('\n');
}

// ---- CLI ----
if (import.meta.url === `file://${process.argv[1]}`) {
  const [kind, seed] = process.argv.slice(2);
  const f = { struct: genStruct, temporal: genTemporal, count: genCount, inst: genInst }[kind];
  if (!f) {
    console.error('usage: node scripts/alloy-gen.mjs struct|temporal|count SEED');
    process.exit(2);
  }
  process.stdout.write(f(Number(seed ?? 1)));
}

// 公平性（Round 17）: 時相の仕様の操作に、`fair`・`strong fair`・`fair any`・`strong fair any` をランダムに付ける。
// 付ける操作は種から決める（同じ種なら同じ仕様）。set などの引数を持つ操作は、引数の組ごとにできないので `any` にする。
export function fairify(text, seed) {
  let x = (seed * 2654435761) % 4294967296;
  const next = () => {
    x = (Math.imul(x, 1664525) + 1013904223) >>> 0;
    return x / 4294967296;
  };
  const mods = ['', 'fair ', 'strong fair ', 'fair any ', 'strong fair any '];
  return text
    .split('\n')
    .map((line) => {
      const m = /^action (\w+)(\[[^\]]*\])?/.exec(line);
      if (!m) return line;
      let mod = mods[Math.floor(next() * mods.length)];
      if (m[2] && /:\s*(set|lone|some)\s/.test(m[2]) && !mod.includes('any')) mod = mod.replace('fair ', 'fair any ');
      return mod + line;
    })
    .join('\n');
}
