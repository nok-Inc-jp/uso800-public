#!/bin/sh
cat > lend.uso <<'EOF'
// 図書館の貸し出し（読み方の候補つき）
// 要件「貸した本は、いつか返ってくる」（examples/requirements/lend.requirements.md の REQ-LEND-05）を、
// 3 通りに読んだ候補を並べる。どれが要件の意味かは、分かれ目の例を見て人が決める。
//

sig Member {}

sig Book {
  var holder: lone Member,
}

init {
  no Book.holder
}

action borrow[b: Book, m: Member] {
  no b.holder
  b.holder' = m
}

fair action giveBack[b: Book] {
  some b.holder
  no b.holder'
}

// 読み方 1: 貸した本は、それぞれ（有限の時間のうちに）いつか返ってくる
pred Eventually {
  always all b: Book | some b.holder implies eventually no b.holder
}

// 読み方 2: 貸した本は、次の状態ですぐ返ってくる（「いつか」を「すぐ」と読んだ）
pred NextStep {
  always all b: Book | some b.holder implies after no b.holder
}

// 読み方 3: いつか、すべての本が同時に返っている状態になる
pred EventuallyAll {
  always eventually no Book.holder
}
EOF
