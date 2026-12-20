//! ブール回路の上のビットベクタ算術（2 の補数、固定幅）。
//!
//! 整数は「幅 `w`（1..=32）の 2 の補数」で表す。ビット 0 が最下位（LSB first）、
//! ビット `w-1` が符号ビット。値の範囲は `min_value(w) ..= max_value(w)`。
//!
//! 算術演算はどれも `(結果, オーバーフローのゲート)` を返す。オーバーフローのゲートは
//! 「数学的に正確な結果が `w` ビットに収まらないとき、かつそのときだけ」真。そのとき
//! 結果のビットベクタは `w` ビットに丸めた値（wrap-around）になる。
//! 既定の「オーバーフローしたらその解は数えない」と `option overflow = wrap` の
//! どちらにするかは、呼び出し側（翻訳器）がこのゲートの使い方で決める。
//!
//! 符号化の選択:
//! - 加減算: リップルキャリー加算器。全加算器は `sum = a⊕b⊕c`、`carry = ite(a⊕b, c, a)`。
//!   符号付きオーバーフローは「最上位ビットへのキャリー入力 ⊕ キャリー出力」。
//! - 乗算: 2w ビットに符号拡張した被乗数のシフト加算。乗数の符号ビットの部分積だけ減算する。
//!   正確な積は 2w ビットに必ず収まるので、上位 w+1 ビットが全部同じでなければオーバーフロー。
//! - 除算: 絶対値（`MIN` の絶対値は符号なしなら 2^(w-1) として w ビットに収まる）に対する
//!   復元除算（w 段）。商の符号は被除数と除数の符号の排他的論理和、
//!   剰余の符号は被除数と同じ（0 方向への切り捨て）。
//! - 個数（popcount）: 桁ごとに全加算器・半加算器で 3→2 に圧縮していく加算木（ワラス木風）。
//! - 比較: 最上位ビットを反転した符号なしの比較（LSB から `ite` で畳む）。
use crate::circuit::{Circuit, Gate, InputId};

/// 幅の上限。
pub const MAX_WIDTH: usize = 32;

/// 幅 `w` の符号付き整数（2 の補数、LSB first）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BitVec {
    bits: Vec<Gate>,
}

fn check_width(w: usize) {
    assert!(
        (1..=MAX_WIDTH).contains(&w),
        "ビット幅は 1..={MAX_WIDTH} でなければならない（{w}）"
    );
}

/// 幅 `w` の符号付き整数の最小値。
pub fn min_value_i64(w: usize) -> i64 {
    check_width(w);
    -(1i64 << (w - 1))
}

/// 幅 `w` の符号付き整数の最大値。
pub fn max_value_i64(w: usize) -> i64 {
    check_width(w);
    (1i64 << (w - 1)) - 1
}

// ---- ビット列（幅の制限なし）に対する内部ヘルパー ----

fn full_add(c: &mut Circuit, a: Gate, b: Gate, cin: Gate) -> (Gate, Gate) {
    let t = c.xor(a, b);
    let s = c.xor(t, cin);
    let carry = c.ite(t, cin, a);
    (s, carry)
}

/// 加算 `a + b + cin`。`(和, 最上位へのキャリー入力, キャリー出力)`。
fn add_raw(c: &mut Circuit, a: &[Gate], b: &[Gate], cin: Gate) -> (Vec<Gate>, Gate, Gate) {
    debug_assert_eq!(a.len(), b.len());
    let mut carry = cin;
    let mut cin_msb = cin;
    let mut out = Vec::with_capacity(a.len());
    for i in 0..a.len() {
        cin_msb = carry;
        let (s, co) = full_add(c, a[i], b[i], carry);
        out.push(s);
        carry = co;
    }
    (out, cin_msb, carry)
}

fn not_bits(bits: &[Gate]) -> Vec<Gate> {
    bits.iter().map(|&g| !g).collect()
}

fn sign_extend(bits: &[Gate], w: usize) -> Vec<Gate> {
    let mut v = bits.to_vec();
    let s = *bits.last().expect("空のビット列");
    v.resize(w, s);
    v
}

/// 全ビットが同じ値か。
fn all_equal(c: &mut Circuit, bits: &[Gate]) -> Gate {
    let ones = c.and(bits);
    let zeros = c.and(&not_bits(bits));
    c.or2(ones, zeros)
}

fn ite_bits(c: &mut Circuit, cond: Gate, a: &[Gate], b: &[Gate]) -> Vec<Gate> {
    a.iter().zip(b).map(|(&x, &y)| c.ite(cond, x, y)).collect()
}

/// 符号なしの `a < b`。
fn ult(c: &mut Circuit, a: &[Gate], b: &[Gate]) -> Gate {
    let mut lt = Gate::FALSE;
    for i in 0..a.len() {
        let d = c.xor(a[i], b[i]);
        lt = c.ite(d, b[i], lt);
    }
    lt
}

/// 2 の補数の符号反転（ラップあり）。
fn neg_raw(c: &mut Circuit, a: &[Gate]) -> Vec<Gate> {
    let zeros = vec![Gate::FALSE; a.len()];
    add_raw(c, &zeros, &not_bits(a), Gate::TRUE).0
}

/// 符号なし復元除算。`(商, 剰余)`。除数 0 のとき商は全ビット 1（呼び出し側で潰す）。
fn udivrem(c: &mut Circuit, n: &[Gate], d: &[Gate]) -> (Vec<Gate>, Vec<Gate>) {
    let w = n.len();
    let mut d1 = d.to_vec();
    d1.push(Gate::FALSE); // w+1 ビットに零拡張
    let nd1 = not_bits(&d1);
    let mut r: Vec<Gate> = vec![Gate::FALSE; w + 1];
    let mut q = vec![Gate::FALSE; w];
    for i in (0..w).rev() {
        // r = (r << 1) | n_i
        let mut shifted = Vec::with_capacity(w + 1);
        shifted.push(n[i]);
        shifted.extend_from_slice(&r[..w]);
        let ge = !ult(c, &shifted, &d1);
        let (diff, _, _) = add_raw(c, &shifted, &nd1, Gate::TRUE);
        r = ite_bits(c, ge, &diff, &shifted);
        q[i] = ge;
    }
    r.truncate(w);
    (q, r)
}

impl BitVec {
    /// ゲート列（LSB first）から作る。幅は 1..=32。
    pub fn from_bits(bits: Vec<Gate>) -> BitVec {
        check_width(bits.len());
        BitVec { bits }
    }

    /// 定数。`value` が範囲外なら `None`。
    pub fn constant(value: i64, w: usize) -> Option<BitVec> {
        if value < min_value_i64(w) || value > max_value_i64(w) {
            return None;
        }
        let bits = (0..w)
            .map(|i| {
                if (value >> i) & 1 == 1 {
                    Gate::TRUE
                } else {
                    Gate::FALSE
                }
            })
            .collect();
        Some(BitVec { bits })
    }

    /// 全ビットが定数ゲート（TRUE・FALSE）なら、その値（2 の補数）。
    /// 量化子の展開で、束縛した整数の変数どうしの計算が定数になる葉を、回路を作らずに計算するために使う。
    pub fn as_const(&self) -> Option<i64> {
        let w = self.bits.len();
        let mut v: i64 = 0;
        for (i, &g) in self.bits.iter().enumerate() {
            if g == Gate::TRUE {
                v |= 1 << i;
            } else if g != Gate::FALSE {
                return None;
            }
        }
        if self.bits[w - 1] == Gate::TRUE {
            v -= 1 << w;
        }
        Some(v)
    }

    /// 定数 `x`（厳密な値）を幅 `w` に巻き戻した値と、範囲外か（オーバーフロー）を、定数のゲートで返す。
    fn folded(x: i128, w: usize) -> (BitVec, Gate) {
        let m = 1i128 << w;
        let mut r = x.rem_euclid(m);
        if r >= m / 2 {
            r -= m;
        }
        let bv = BitVec::constant(r as i64, w).expect("表せる数の中");
        let ov = if r == x { Gate::FALSE } else { Gate::TRUE };
        (bv, ov)
    }

    /// 幅 `w` の最小値（-2^(w-1)）の定数。
    pub fn min_value(w: usize) -> BitVec {
        BitVec::constant(min_value_i64(w), w).expect("表せる数の中")
    }

    /// 幅 `w` の最大値（2^(w-1)-1）の定数。
    pub fn max_value(w: usize) -> BitVec {
        BitVec::constant(max_value_i64(w), w).expect("表せる数の中")
    }

    /// 新しい入力ゲートを `w` 本作ってビットベクタにする。
    pub fn input(c: &mut Circuit, w: usize) -> BitVec {
        check_width(w);
        BitVec {
            bits: (0..w).map(|_| c.input()).collect(),
        }
    }

    /// ビット幅。
    pub fn width(&self) -> usize {
        self.bits.len()
    }

    /// `i` ビット目（0 が LSB、`width()-1` が符号ビット）。
    pub fn bit(&self, i: usize) -> Gate {
        self.bits[i]
    }

    /// すべてのビット（LSB first）。
    pub fn bits(&self) -> &[Gate] {
        &self.bits
    }

    fn same_width(&self, other: &BitVec) {
        assert_eq!(
            self.width(),
            other.width(),
            "ビット幅が一致しない（{} と {}）",
            self.width(),
            other.width()
        );
    }

    /// 加算。
    pub fn add(&self, c: &mut Circuit, other: &BitVec) -> (BitVec, Gate) {
        self.same_width(other);
        if let (Some(a), Some(b)) = (self.as_const(), other.as_const()) {
            return BitVec::folded(i128::from(a) + i128::from(b), self.width());
        }
        let (s, cin_msb, cout) = add_raw(c, &self.bits, &other.bits, Gate::FALSE);
        let ov = c.xor(cin_msb, cout);
        (BitVec { bits: s }, ov)
    }

    /// 減算 `self - other`。
    pub fn sub(&self, c: &mut Circuit, other: &BitVec) -> (BitVec, Gate) {
        self.same_width(other);
        if let (Some(a), Some(b)) = (self.as_const(), other.as_const()) {
            return BitVec::folded(i128::from(a) - i128::from(b), self.width());
        }
        let (s, cin_msb, cout) = add_raw(c, &self.bits, &not_bits(&other.bits), Gate::TRUE);
        let ov = c.xor(cin_msb, cout);
        (BitVec { bits: s }, ov)
    }

    /// 符号反転。`MIN` のときだけオーバーフロー。
    pub fn neg(&self, c: &mut Circuit) -> (BitVec, Gate) {
        let bits = neg_raw(c, &self.bits);
        let w = self.width();
        // self == MIN: 符号ビットだけ 1
        let mut conds: Vec<Gate> = self.bits[..w - 1].iter().map(|&g| !g).collect();
        conds.push(self.bits[w - 1]);
        let ov = c.and(&conds);
        (BitVec { bits }, ov)
    }

    /// 乗算。オーバーフローは正確な積が範囲外のとき。
    pub fn mul(&self, c: &mut Circuit, other: &BitVec) -> (BitVec, Gate) {
        self.same_width(other);
        if let (Some(a), Some(b)) = (self.as_const(), other.as_const()) {
            return BitVec::folded(i128::from(a) * i128::from(b), self.width());
        }
        let w = self.width();
        let a2 = sign_extend(&self.bits, 2 * w);
        let mut acc = vec![Gate::FALSE; 2 * w];
        for i in 0..w {
            let mut pp = vec![Gate::FALSE; 2 * w];
            for j in i..2 * w {
                pp[j] = c.and2(other.bits[i], a2[j - i]);
            }
            acc = if i + 1 == w {
                // 乗数の符号ビットは重み -2^(w-1)。部分積を引く。
                add_raw(c, &acc, &not_bits(&pp), Gate::TRUE).0
            } else {
                add_raw(c, &acc, &pp, Gate::FALSE).0
            };
        }
        let fits = all_equal(c, &acc[w - 1..]);
        acc.truncate(w);
        (BitVec { bits: acc }, !fits)
    }

    /// 絶対値（符号なしとして w ビット）と符号ビット。
    fn magnitude(&self, c: &mut Circuit) -> (Vec<Gate>, Gate) {
        let s = self.bits[self.width() - 1];
        let n = neg_raw(c, &self.bits);
        (ite_bits(c, s, &n, &self.bits), s)
    }

    /// 除算と剰余の共通部分。`(商, 剰余, 除数が 0, MIN/-1)`。
    fn divrem(&self, c: &mut Circuit, other: &BitVec) -> (BitVec, BitVec, Gate, Gate) {
        self.same_width(other);
        let w = self.width();
        let (ma, sa) = self.magnitude(c);
        let (mb, sb) = other.magnitude(c);
        let (q, r) = udivrem(c, &ma, &mb);
        let qs = c.xor(sa, sb);
        let qn = neg_raw(c, &q);
        let rn = neg_raw(c, &r);
        let q = ite_bits(c, qs, &qn, &q);
        let r = ite_bits(c, sa, &rn, &r);
        let bzero = c.and(&not_bits(&other.bits));
        let zero = vec![Gate::FALSE; w];
        let q = ite_bits(c, bzero, &zero, &q);
        let r = ite_bits(c, bzero, &zero, &r);
        let a_min = BitVec::min_value(w).eq(c, self);
        let b_m1 = c.and(&other.bits);
        let min_over = c.and2(a_min, b_m1);
        (BitVec { bits: q }, BitVec { bits: r }, bzero, min_over)
    }

    /// 除算（0 方向への切り捨て）。0 除算と `MIN / -1` でオーバーフロー。
    /// 0 除算の結果は 0、`MIN / -1` の結果は丸めた `MIN`。
    pub fn div(&self, c: &mut Circuit, other: &BitVec) -> (BitVec, Gate) {
        if let (Some(a), Some(b)) = (self.as_const(), other.as_const()) {
            self.same_width(other);
            let w = self.width();
            if b == 0 {
                return (BitVec::constant(0, w).expect("表せる数の中"), Gate::TRUE);
            }
            // MIN / -1 は、丸めた MIN（`folded` が巻き戻してオーバーフローを立てる）
            return BitVec::folded(i128::from(a) / i128::from(b), w);
        }
        let (q, _, bzero, min_over) = self.divrem(c, other);
        let ov = c.or2(bzero, min_over);
        (q, ov)
    }

    /// 剰余（符号は被除数と同じ。`a == div(a,b)*b + rem(a,b)`）。
    /// 0 除算でだけオーバーフロー（結果は 0）。`MIN rem -1` は数学的に 0 なのでオーバーフローしない。
    pub fn rem(&self, c: &mut Circuit, other: &BitVec) -> (BitVec, Gate) {
        if let (Some(a), Some(b)) = (self.as_const(), other.as_const()) {
            self.same_width(other);
            let w = self.width();
            if b == 0 {
                return (BitVec::constant(0, w).expect("表せる数の中"), Gate::TRUE);
            }
            return (
                BitVec::constant(a % b, w).expect("表せる数の中"),
                Gate::FALSE,
            );
        }
        let (_, r, bzero, _) = self.divrem(c, other);
        (r, bzero)
    }

    /// `self == other`。
    pub fn eq(&self, c: &mut Circuit, other: &BitVec) -> Gate {
        self.same_width(other);
        if let (Some(a), Some(b)) = (self.as_const(), other.as_const()) {
            return if a == b { Gate::TRUE } else { Gate::FALSE };
        }
        let eqs: Vec<Gate> = self
            .bits
            .iter()
            .zip(&other.bits)
            .map(|(&a, &b)| c.iff(a, b))
            .collect();
        c.and(&eqs)
    }

    /// `self != other`。
    pub fn ne(&self, c: &mut Circuit, other: &BitVec) -> Gate {
        !self.eq(c, other)
    }

    /// 符号付きの `self < other`。
    pub fn lt(&self, c: &mut Circuit, other: &BitVec) -> Gate {
        self.same_width(other);
        if let (Some(a), Some(b)) = (self.as_const(), other.as_const()) {
            return if a < b { Gate::TRUE } else { Gate::FALSE };
        }
        let w = self.width();
        // 符号ビットを反転すれば符号付きの大小が符号なしの大小になる。
        let mut a = self.bits.clone();
        let mut b = other.bits.clone();
        a[w - 1] = !a[w - 1];
        b[w - 1] = !b[w - 1];
        ult(c, &a, &b)
    }

    /// `self <= other`。
    pub fn le(&self, c: &mut Circuit, other: &BitVec) -> Gate {
        !other.lt(c, self)
    }

    /// `self > other`。
    pub fn gt(&self, c: &mut Circuit, other: &BitVec) -> Gate {
        other.lt(c, self)
    }

    /// `self >= other`。
    pub fn ge(&self, c: &mut Circuit, other: &BitVec) -> Gate {
        !self.lt(c, other)
    }

    /// `if cond then a else b`。
    pub fn ite(c: &mut Circuit, cond: Gate, a: &BitVec, b: &BitVec) -> BitVec {
        a.same_width(b);
        BitVec {
            bits: ite_bits(c, cond, &a.bits, &b.bits),
        }
    }
}

/// 真のゲートの個数（`#e` 用）を幅 `w` で返す。個数が `max_value(w)` を超えるとオーバーフロー
/// （このとき結果は個数を 2^w で割った余りの 2 の補数）。
pub fn count(c: &mut Circuit, gates: &[Gate], w: usize) -> (BitVec, Gate) {
    check_width(w);
    // 桁ごとの山。重み 2^k のゲートを cols[k] に積み、3 個→(和, 繰り上がり) で圧縮する。
    let first: Vec<Gate> = gates
        .iter()
        .copied()
        .filter(|&g| g != Gate::FALSE)
        .collect();
    let mut cols: Vec<Vec<Gate>> = vec![first];
    let mut result: Vec<Gate> = Vec::new();
    let mut k = 0;
    while k < cols.len() {
        if cols[k].len() > 1 && k + 1 == cols.len() {
            cols.push(Vec::new());
        }
        let mut col = std::mem::take(&mut cols[k]);
        while col.len() > 1 {
            if col.len() >= 3 {
                let (a, b, d) = (col.pop().unwrap(), col.pop().unwrap(), col.pop().unwrap());
                let (s, co) = full_add(c, a, b, d);
                col.insert(0, s);
                cols[k + 1].push(co);
            } else {
                let (a, b) = (col.pop().unwrap(), col.pop().unwrap());
                let s = c.xor(a, b);
                let co = c.and2(a, b);
                col.insert(0, s);
                cols[k + 1].push(co);
            }
        }
        result.push(col.pop().unwrap_or(Gate::FALSE));
        k += 1;
    }
    // 符号ビット（w-1 以上）に 1 が立てばオーバーフロー。
    let high: Vec<Gate> = result.iter().copied().skip(w - 1).collect();
    let ov = c.or(&high);
    result.resize(w, Gate::FALSE);
    (BitVec { bits: result }, ov)
}

/// 含める項（`include` が真のもの）の合計（`sum` 用）。
///
/// オーバーフローの規則は正確: 「正確な合計が `w` ビットに収まらない」ときだけ真
/// （途中の部分和は広い幅で計算するので、途中で範囲外になっても最終的に収まれば偽）。
/// すべての項の幅は同じでなければならない。項が空なら幅が決まらないので panic する
/// （呼び出し側で `BitVec::constant(0, w)` を使うこと）。
pub fn sum(c: &mut Circuit, terms: &[(Gate, BitVec)]) -> (BitVec, Gate) {
    assert!(
        !terms.is_empty(),
        "sum: 項が空のときは幅が決まらない。BitVec::constant(0, w) を使うこと"
    );
    let w = terms[0].1.width();
    let k = terms.len();
    let extra = (usize::BITS - (k - 1).leading_zeros()) as usize; // ceil(log2 k)
    let wide = w + extra;
    let mut level: Vec<Vec<Gate>> = terms
        .iter()
        .map(|(inc, t)| {
            assert_eq!(t.width(), w, "sum: ビット幅が一致しない");
            sign_extend(&t.bits, wide)
                .into_iter()
                .map(|g| c.and2(*inc, g))
                .collect()
        })
        .collect();
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        for pair in level.chunks(2) {
            if let [a, b] = pair {
                next.push(add_raw(c, a, b, Gate::FALSE).0);
            } else {
                next.push(pair[0].clone());
            }
        }
        level = next;
    }
    let mut total = level.pop().unwrap();
    let fits = all_equal(c, &total[w - 1..]);
    total.truncate(w);
    (BitVec { bits: total }, !fits)
}

/// モデル（入力の割り当て）の上でビットベクタの値を読む。
pub fn value_of(c: &Circuit, v: &BitVec, inputs: &dyn Fn(InputId) -> bool) -> i64 {
    let vals = c.eval_all(inputs);
    let w = v.width();
    let mut x: i64 = 0;
    for (i, g) in v.bits.iter().enumerate() {
        if vals[g.index()] ^ g.is_negated() {
            x |= 1 << i;
        }
    }
    if (x >> (w - 1)) & 1 == 1 {
        x -= 1 << w;
    }
    x
}
