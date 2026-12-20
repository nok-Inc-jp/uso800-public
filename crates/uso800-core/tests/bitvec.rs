use uso800_core::bitvec::{BitVec, count, max_value_i64, min_value_i64, sum, value_of};
use uso800_core::circuit::{Circuit, Gate, InputId};
use uso800_core::cnf::CnfEncoder;
use uso800_core::sat::{BatSatBackend, SatBackend, SatResult};

/// 小さな xorshift 乱数。
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn value(&mut self, w: usize) -> i64 {
        let span = 1u64 << w;
        min_value_i64(w) + (self.next() % span) as i64
    }
}

fn wrap(x: i64, w: usize) -> i64 {
    let m = 1i64 << w;
    let mut r = x.rem_euclid(m);
    if r >= m / 2 {
        r -= m;
    }
    r
}

fn fits(x: i64, w: usize) -> bool {
    (min_value_i64(w)..=max_value_i64(w)).contains(&x)
}

/// 参照実装: 厳密な結果を計算し (丸めた値, オーバーフロー) を返す。
fn reference(op: &str, a: i64, b: i64, w: usize) -> (i64, bool) {
    match op {
        "add" => (wrap(a + b, w), !fits(a + b, w)),
        "sub" => (wrap(a - b, w), !fits(a - b, w)),
        "mul" => (wrap(a * b, w), !fits(a * b, w)),
        "div" => {
            if b == 0 {
                (0, true)
            } else {
                (wrap(a / b, w), !fits(a / b, w))
            }
        }
        "rem" => {
            if b == 0 {
                (0, true)
            } else {
                (a % b, false)
            }
        }
        _ => unreachable!(),
    }
}

fn build(op: &str, c: &mut Circuit, a: &BitVec, b: &BitVec) -> (BitVec, Gate) {
    match op {
        "add" => a.add(c, b),
        "sub" => a.sub(c, b),
        "mul" => a.mul(c, b),
        "div" => a.div(c, b),
        "rem" => a.rem(c, b),
        _ => unreachable!(),
    }
}

const OPS: [&str; 5] = ["add", "sub", "mul", "div", "rem"];

fn check_const_pair(w: usize, a: i64, b: i64) {
    for op in OPS {
        let mut c = Circuit::new();
        let x = BitVec::constant(a, w).unwrap();
        let y = BitVec::constant(b, w).unwrap();
        let (r, ov) = build(op, &mut c, &x, &y);
        let none = |_: InputId| false;
        let got = (value_of(&c, &r, &none), c.eval(ov, &none));
        assert_eq!(got, reference(op, a, b, w), "w={w} {op}({a}, {b})");
    }
    let mut c = Circuit::new();
    let x = BitVec::constant(a, w).unwrap();
    let y = BitVec::constant(b, w).unwrap();
    let none = |_: InputId| false;
    let g = |c: &Circuit, g: Gate| c.eval(g, &none);
    let (e, n, l, le, gt, ge) = (
        x.eq(&mut c, &y),
        x.ne(&mut c, &y),
        x.lt(&mut c, &y),
        x.le(&mut c, &y),
        x.gt(&mut c, &y),
        x.ge(&mut c, &y),
    );
    assert_eq!(g(&c, e), a == b, "w={w} {a}=={b}");
    assert_eq!(g(&c, n), a != b);
    assert_eq!(g(&c, l), a < b, "w={w} {a}<{b}");
    assert_eq!(g(&c, le), a <= b);
    assert_eq!(g(&c, gt), a > b);
    assert_eq!(g(&c, ge), a >= b);
}

#[test]
fn constants_roundtrip() {
    for w in 1..=8 {
        for v in min_value_i64(w)..=max_value_i64(w) {
            let mut c = Circuit::new();
            let x = BitVec::constant(v, w).unwrap();
            assert_eq!(x.width(), w);
            assert_eq!(value_of(&c, &x, &|_| false), v);
            let (n, ov) = x.neg(&mut c);
            assert_eq!(value_of(&c, &n, &|_| false), wrap(-v, w));
            assert_eq!(c.eval(ov, &|_| false), !fits(-v, w));
        }
        assert!(BitVec::constant(max_value_i64(w) + 1, w).is_none());
        assert!(BitVec::constant(min_value_i64(w) - 1, w).is_none());
    }
    assert_eq!(
        value_of(&Circuit::new(), &BitVec::min_value(5), &|_| false),
        -16
    );
    assert_eq!(
        value_of(&Circuit::new(), &BitVec::max_value(5), &|_| false),
        15
    );
}

#[test]
fn exhaustive_constants_small_widths() {
    for w in 1..=4 {
        for a in min_value_i64(w)..=max_value_i64(w) {
            for b in min_value_i64(w)..=max_value_i64(w) {
                check_const_pair(w, a, b);
            }
        }
    }
}

#[test]
fn spot_checks_wider() {
    let mut rng = Rng::new(7);
    for w in [5usize, 8, 12, 16, 32] {
        for _ in 0..300 {
            let a = rng.value(w.min(30));
            let b = rng.value(w.min(30));
            check_const_pair(
                w,
                a.clamp(min_value_i64(w), max_value_i64(w)),
                b.clamp(min_value_i64(w), max_value_i64(w)),
            );
        }
        // 端の値
        let ext = [
            min_value_i64(w),
            min_value_i64(w) + 1,
            -1,
            0,
            1,
            max_value_i64(w),
        ];
        for &a in &ext {
            for &b in &ext {
                check_const_pair(w, a, b);
            }
        }
    }
}

#[test]
fn division_semantics() {
    let w = 4;
    let run = |op: &str, a: i64, b: i64| {
        let mut c = Circuit::new();
        let x = BitVec::constant(a, w).unwrap();
        let y = BitVec::constant(b, w).unwrap();
        let (r, ov) = build(op, &mut c, &x, &y);
        (value_of(&c, &r, &|_| false), c.eval(ov, &|_| false))
    };
    assert_eq!(run("div", -7, 2), (-3, false));
    assert_eq!(run("rem", -7, 2), (-1, false));
    assert_eq!(run("div", 7, -2), (-3, false));
    assert_eq!(run("rem", 7, -2), (1, false));
    assert_eq!(run("div", -7, -2), (3, false));
    assert_eq!(run("rem", -7, -2), (-1, false));
    assert_eq!(run("div", -8, -1), (-8, true)); // MIN / -1
    assert_eq!(run("rem", -8, -1), (0, false));
    assert_eq!(run("div", 5, 0), (0, true));
    assert_eq!(run("rem", 5, 0), (0, true));
    assert_eq!(run("div", -8, 0), (0, true));
    // a == q*b + r
    for a in -8..=7 {
        for b in (-8..=7).filter(|&b| b != 0 && !(a == -8 && b == -1)) {
            let (q, _) = run("div", a, b);
            let (r, _) = run("rem", a, b);
            assert_eq!(a, q * b + r);
        }
    }
}

#[test]
fn symbolic_all_assignments_w3() {
    let w = 3;
    for op in OPS {
        let mut c = Circuit::new();
        let x = BitVec::input(&mut c, w);
        let y = BitVec::input(&mut c, w);
        let (r, ov) = build(op, &mut c, &x, &y);
        let cmps = [
            x.eq(&mut c, &y),
            x.ne(&mut c, &y),
            x.lt(&mut c, &y),
            x.le(&mut c, &y),
            x.gt(&mut c, &y),
            x.ge(&mut c, &y),
        ];
        let cond = c.input();
        let it = BitVec::ite(&mut c, cond, &x, &y);
        for bits in 0..(1u32 << (2 * w + 1)) {
            let inp = |id: InputId| (bits >> id.index()) & 1 == 1;
            let a = wrap((bits & 7) as i64, w);
            let b = wrap(((bits >> 3) & 7) as i64, w);
            let t = (bits >> 6) & 1 == 1;
            assert_eq!(
                (value_of(&c, &r, &inp), c.eval(ov, &inp)),
                reference(op, a, b, w),
                "{op}({a},{b})"
            );
            let want = [a == b, a != b, a < b, a <= b, a > b, a >= b];
            for (g, e) in cmps.iter().zip(want) {
                assert_eq!(c.eval(*g, &inp), e);
            }
            assert_eq!(value_of(&c, &it, &inp), if t { a } else { b });
        }
    }
}

#[test]
fn symbolic_neg_w4() {
    let w = 4;
    let mut c = Circuit::new();
    let x = BitVec::input(&mut c, w);
    let (r, ov) = x.neg(&mut c);
    for bits in 0..16u32 {
        let inp = |id: InputId| (bits >> id.index()) & 1 == 1;
        let a = wrap(bits as i64, w);
        assert_eq!(value_of(&c, &r, &inp), wrap(-a, w));
        assert_eq!(c.eval(ov, &inp), !fits(-a, w));
    }
}

#[test]
fn count_all_subsets() {
    for n in 0..=8usize {
        for w in 2..=4usize {
            let mut c = Circuit::new();
            let ins: Vec<Gate> = (0..n).map(|_| c.input()).collect();
            let (r, ov) = count(&mut c, &ins, w);
            assert_eq!(r.width(), w);
            for bits in 0..(1u32 << n) {
                let inp = |id: InputId| (bits >> id.index()) & 1 == 1;
                let k = bits.count_ones() as i64;
                assert_eq!(c.eval(ov, &inp), k > max_value_i64(w), "n={n} w={w} k={k}");
                assert_eq!(value_of(&c, &r, &inp), wrap(k, w), "n={n} w={w} k={k}");
            }
        }
    }
}

#[test]
fn count_with_negated_and_constant_gates() {
    let mut c = Circuit::new();
    let a = c.input();
    let b = c.input();
    let gs = [a, !a, b, Gate::TRUE, Gate::FALSE, !b, a];
    let (r, ov) = count(&mut c, &gs, 4);
    for bits in 0..4u32 {
        let inp = |id: InputId| (bits >> id.index()) & 1 == 1;
        let want = gs.iter().filter(|&&g| c.eval(g, &inp)).count() as i64;
        assert_eq!(value_of(&c, &r, &inp), want);
        assert!(!c.eval(ov, &inp));
    }
}

#[test]
fn sum_random_terms() {
    let mut rng = Rng::new(99);
    for _ in 0..400 {
        let w = 2 + rng.below(4);
        let k = 1 + rng.below(9);
        let mut c = Circuit::new();
        let terms_in: Vec<(Gate, BitVec)> = (0..k)
            .map(|_| (c.input(), BitVec::input(&mut c, w)))
            .collect();
        let (r, ov) = sum(&mut c, &terms_in);
        for _ in 0..20 {
            let mut asg = vec![false; c.num_inputs()];
            let mut exact = 0i64;
            let mut idx = 0;
            for _ in 0..k {
                let inc = rng.below(2) == 1;
                let v = rng.value(w);
                asg[idx] = inc;
                for i in 0..w {
                    asg[idx + 1 + i] = (v >> i) & 1 == 1;
                }
                idx += 1 + w;
                if inc {
                    exact += v;
                }
            }
            let inp = |id: InputId| asg[id.index()];
            assert_eq!(
                c.eval(ov, &inp),
                !fits(exact, w),
                "w={w} k={k} exact={exact}"
            );
            assert_eq!(value_of(&c, &r, &inp), wrap(exact, w));
        }
    }
}

#[test]
fn sum_constant_terms() {
    // 途中で範囲外でも最終的に収まればオーバーフローではない（w=3: 範囲 -4..=3）。
    let mut c = Circuit::new();
    let t = |v| (Gate::TRUE, BitVec::constant(v, 3).unwrap());
    let (r, ov) = sum(&mut c, &[t(3), t(3), t(-4), t(-2)]);
    assert_eq!(value_of(&c, &r, &|_| false), 0);
    assert!(!c.eval(ov, &|_| false));
    let (_, ov) = sum(&mut c, &[t(3), t(3)]);
    assert!(c.eval(ov, &|_| false));
}

#[test]
fn sat_roundtrip_mul() {
    let w = 4;
    let mut c = Circuit::new();
    let x = BitVec::input(&mut c, w);
    let y = BitVec::input(&mut c, w);
    let six = BitVec::constant(6, w).unwrap();
    let (p, ov) = x.mul(&mut c, &y);
    let e = p.eq(&mut c, &six);
    let g = x.gt(&mut c, &y);
    let root = c.and(&[e, g, !ov]);

    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, root);
    assert_eq!(b.solve(&[]), SatResult::Sat);
    let model = |bv: &BitVec| -> i64 {
        let mut v = 0i64;
        for i in 0..bv.width() {
            let id = c.input_id(bv.bit(i)).unwrap();
            let on = enc.input_lit(id).and_then(|l| b.value(l)).unwrap_or(false);
            if on {
                v |= 1 << i;
            }
        }
        wrap(v, bv.width())
    };
    let (xv, yv) = (model(&x), model(&y));
    assert_eq!(xv * yv, 6);
    assert!(xv > yv);
    assert!(fits(xv * yv, w));
}

#[test]
fn sat_x_plus_one_equals_x_is_unsat() {
    let w = 4;
    let mut c = Circuit::new();
    let x = BitVec::input(&mut c, w);
    let one = BitVec::constant(1, w).unwrap();
    let (s, ov) = x.add(&mut c, &one);
    let e = s.eq(&mut c, &x);
    let root = c.and2(e, !ov);
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, root);
    assert_eq!(b.solve(&[]), SatResult::Unsat);
    // オーバーフローを許しても x+1 = x は成り立たない（巻き戻しでも 1 ≠ 0）。
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, e);
    assert_eq!(b.solve(&[]), SatResult::Unsat);
}

#[test]
fn sat_overflow_is_reachable_and_div_find() {
    // x + y がオーバーフローする x, y が存在する。
    let w = 4;
    let mut c = Circuit::new();
    let x = BitVec::input(&mut c, w);
    let y = BitVec::input(&mut c, w);
    let (_, ov) = x.add(&mut c, &y);
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, ov);
    assert_eq!(b.solve(&[]), SatResult::Sat);

    // x / 3 = -2 ∧ x rem 3 = -1 ∧ 除算でオーバーフローなし → x = -7
    let mut c = Circuit::new();
    let x = BitVec::input(&mut c, w);
    let three = BitVec::constant(3, w).unwrap();
    let m2 = BitVec::constant(-2, w).unwrap();
    let m1 = BitVec::constant(-1, w).unwrap();
    let (q, ov1) = x.div(&mut c, &three);
    let (r, ov2) = x.rem(&mut c, &three);
    let (e1, e2) = (q.eq(&mut c, &m2), r.eq(&mut c, &m1));
    let root = c.and(&[e1, e2, !ov1, !ov2]);
    let mut b = BatSatBackend::new();
    let mut enc = CnfEncoder::new();
    enc.assert_true(&c, &mut b, root);
    assert_eq!(b.solve(&[]), SatResult::Sat);
    let mut v = 0i64;
    for i in 0..w {
        let id = c.input_id(x.bit(i)).unwrap();
        if enc.input_lit(id).and_then(|l| b.value(l)).unwrap_or(false) {
            v |= 1 << i;
        }
    }
    assert_eq!(wrap(v, w), -7);
}

#[test]
#[should_panic(expected = "ビット幅が一致しない")]
fn width_mismatch_panics() {
    let mut c = Circuit::new();
    let a = BitVec::constant(1, 3).unwrap();
    let b = BitVec::constant(1, 4).unwrap();
    let _ = a.add(&mut c, &b);
}

#[test]
#[should_panic(expected = "ビット幅は")]
fn zero_width_is_rejected() {
    let _ = BitVec::from_bits(Vec::new());
}

#[test]
#[should_panic(expected = "ビット幅は")]
fn too_wide_is_rejected() {
    let mut c = Circuit::new();
    let _ = BitVec::input(&mut c, 33);
}

#[test]
fn bits_are_lsb_first_and_match_the_width() {
    let mut c = Circuit::new();
    let v = BitVec::input(&mut c, 5);
    assert_eq!(v.bits().len(), 5);
    assert_eq!(v.width(), 5);
    let k = BitVec::constant(2, 4).unwrap();
    assert_eq!(
        k.bits(),
        &[Gate::FALSE, Gate::TRUE, Gate::FALSE, Gate::FALSE]
    );
    // 最大の幅は通る
    assert_eq!(BitVec::input(&mut c, 32).width(), 32);
}

/// 定数どうしの比較は、回路を作らずに定数のゲートになる（Round 48）。全値の組で、整数の比較と一致する。
#[test]
fn constant_comparisons_fold_to_constants() {
    let w = 4;
    for a in min_value_i64(w)..=max_value_i64(w) {
        for b in min_value_i64(w)..=max_value_i64(w) {
            let mut c = Circuit::new();
            let (x, y) = (
                BitVec::constant(a, w).unwrap(),
                BitVec::constant(b, w).unwrap(),
            );
            let before = c.num_nodes();
            let cases = [
                (x.eq(&mut c, &y), a == b),
                (x.ne(&mut c, &y), a != b),
                (x.lt(&mut c, &y), a < b),
                (x.le(&mut c, &y), a <= b),
                (x.gt(&mut c, &y), a > b),
                (x.ge(&mut c, &y), a >= b),
            ];
            for (g, want) in cases {
                assert_eq!(g, if want { Gate::TRUE } else { Gate::FALSE }, "{a} {b}");
            }
            assert_eq!(c.num_nodes(), before, "定数の比較は回路を増やさない");
            assert_eq!(x.as_const(), Some(a));
        }
    }
}
