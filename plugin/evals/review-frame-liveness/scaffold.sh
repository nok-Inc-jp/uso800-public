#!/bin/sh
cat > lib.requirements.md <<'EOF'
# 図書館の貸出の要件

## 要件

| ID | 要件 | 種類 | 仕様 | 例 | 観測 |
|---|---|---|---|---|---|
| REQ-LIB-01 | 貸出は、誰にも貸していない本にだけできる。貸し出すと、その本の借り手が決まる | 操作 | lend | test lendOnlyFree | 本の借り手 |
| REQ-LIB-02 | 返却は、借りている本にだけできる。返却すると、借り手がいなくなる | 操作 | giveBack | test giveBackOnlyLent | 本の借り手 |
| REQ-LIB-03 | 貸し出した本は、いつか必ず返却される | 活性 | EventuallyReturned | run Returned | 本の借り手 |
EOF
cat > lib.uso <<'EOF'
// 図書館の貸出
sig Member {}

sig Book {
  var holder: lone Member,
}

action lend[b: Book, m: Member] {
  no b.holder
  b.holder' = m
}

action giveBack[b: Book] {
  some b.holder
  no b.holder'
}

assert EventuallyReturned {
  always all b: Book | some b.holder implies eventually no b.holder
}

check EventuallyReturned for 2 Book, 2 Member, 6 steps
run Returned { some b: Book | eventually (some b.holder and after no b.holder) } for 2, 5 steps

test expect {
  lendOnlyFree: { some b: Book, m: Member | no b.holder and lend[b, m] } is sat
  giveBackOnlyLent: { some b: Book | no b.holder and giveBack[b] } is unsat
}
EOF
