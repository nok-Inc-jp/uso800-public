//! 注文の状態遷移の実装本体。`examples/order.uso` の `action pay / ship / cancel / refund` に対応する。

/// 注文の状態（`enum Status` に対応）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Unpaid,
    Paid,
    Shipped,
    Cancelled,
}

impl Status {
    /// 仕様の enum の値の名前（ログに書く名前）。
    pub fn name(self) -> &'static str {
        match self {
            Status::Unpaid => "Unpaid",
            Status::Paid => "Paid",
            Status::Shipped => "Shipped",
            Status::Cancelled => "Cancelled",
        }
    }

    pub fn parse(s: &str) -> Option<Status> {
        Some(match s {
            "Unpaid" => Status::Unpaid,
            "Paid" => Status::Paid,
            "Shipped" => Status::Shipped,
            "Cancelled" => Status::Cancelled,
            _ => return None,
        })
    }
}

/// 操作（`action` に対応）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Pay,
    Ship,
    Cancel,
    Refund,
}

impl Op {
    pub const ALL: [Op; 4] = [Op::Pay, Op::Ship, Op::Cancel, Op::Refund];

    /// 仕様の action の名前。
    pub fn name(self) -> &'static str {
        match self {
            Op::Pay => "pay",
            Op::Ship => "ship",
            Op::Cancel => "cancel",
            Op::Refund => "refund",
        }
    }

    pub fn parse(s: &str) -> Option<Op> {
        Op::ALL.into_iter().find(|o| o.name() == s)
    }
}

/// わざと入れた間違い。`Shop::with_bug` で 1 つだけ有効にする（なしが正しい実装）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bug {
    /// 未払いの注文を出荷できてしまう（支払いを飛ばす）。仕様の `ship` のガード `o.status = Paid` を破る
    ShipUnpaid,
    /// キャンセル済みの注文を支払える。`pay` のガード `o.status = Unpaid` を破る
    PayCancelled,
    /// 出荷済みの注文をキャンセルできてしまう（`ShippedIsFinal` を破る）。`cancel` のガードを破る
    CancelShipped,
    /// 支払い済みの注文のキャンセルを拒む（厳しすぎる）。仕様は許す
    StrictCancel,
    /// 返金で status を「未払い」に書き換える。仕様は `refund` で status に触れない（フレーム条件）
    RefundRewritesStatus,
    /// キャンセルすると、次の注文もいっしょにキャンセルしてしまう。仕様は別の注文を変えない（フレーム条件）
    CancelTouchesNext,
    /// 返金を何度でもできる。`refund` のガード `no o.refunded` を破る
    DoubleRefund,
}

impl Bug {
    pub const ALL: [Bug; 7] = [
        Bug::ShipUnpaid,
        Bug::PayCancelled,
        Bug::CancelShipped,
        Bug::StrictCancel,
        Bug::RefundRewritesStatus,
        Bug::CancelTouchesNext,
        Bug::DoubleRefund,
    ];

    /// コマンドライン・表で使う名前。
    pub fn name(self) -> &'static str {
        match self {
            Bug::ShipUnpaid => "ship-unpaid",
            Bug::PayCancelled => "pay-cancelled",
            Bug::CancelShipped => "cancel-shipped",
            Bug::StrictCancel => "strict-cancel",
            Bug::RefundRewritesStatus => "refund-rewrites-status",
            Bug::CancelTouchesNext => "cancel-touches-next",
            Bug::DoubleRefund => "double-refund",
        }
    }

    pub fn parse(s: &str) -> Option<Bug> {
        Bug::ALL.into_iter().find(|b| b.name() == s)
    }
}

/// 操作が拒まれた理由。
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum OpError {
    NoSuchOrder(usize),
    WrongStatus(Status),
    AlreadyRefunded,
}

/// 注文 1 件。`sig Order` に対応（`items` は変わらない、`status` と `refunded` は変わる）。
#[derive(Clone, Debug)]
pub struct Order {
    pub items: Vec<usize>,
    pub status: Status,
    pub refunded: bool,
}

/// 注文の集まり。仕様の「状態」は、全注文の `status` と `refunded`。
#[derive(Clone, Debug)]
pub struct Shop {
    orders: Vec<Order>,
    bug: Option<Bug>,
    /// 直近の操作で、間違い（`bug`）の分かれ道を実際に通ったか。テストが「ずれの場所」を確かめるために使う
    deviated: bool,
}

impl Shop {
    /// 正しい実装。`items[i]` は注文 `i` の品物（仕様の `items: some Item`）。
    pub fn new(items: Vec<Vec<usize>>) -> Shop {
        Shop {
            orders: items
                .into_iter()
                .map(|items| Order {
                    items,
                    status: Status::Unpaid,
                    refunded: false,
                })
                .collect(),
            bug: None,
            deviated: false,
        }
    }

    /// 状態を指定して作る（`uso800 export kani` の `from_abstract` が使う。品物・状態・返金済みを注文ごとに渡す）。
    pub fn from_parts(items: Vec<Vec<usize>>, status: Vec<Status>, refunded: Vec<bool>) -> Shop {
        Shop {
            orders: items
                .into_iter()
                .zip(status)
                .zip(refunded)
                .map(|((items, status), refunded)| Order {
                    items,
                    status,
                    refunded,
                })
                .collect(),
            bug: None,
            deviated: false,
        }
    }

    /// 間違いを 1 つ入れた版（`None` なら正しい実装）。
    pub fn with_bug(mut self, bug: Option<Bug>) -> Shop {
        self.bug = bug;
        self
    }

    pub fn orders(&self) -> &[Order] {
        &self.orders
    }

    /// 直近の操作で、間違いの分かれ道を通ったか（読むとリセットする）。
    pub fn take_deviated(&mut self) -> bool {
        std::mem::take(&mut self.deviated)
    }

    pub fn apply(&mut self, op: Op, id: usize) -> Result<(), OpError> {
        match op {
            Op::Pay => self.pay(id),
            Op::Ship => self.ship(id),
            Op::Cancel => self.cancel(id),
            Op::Refund => self.refund(id),
        }
    }

    fn get(&self, id: usize) -> Result<&Order, OpError> {
        self.orders.get(id).ok_or(OpError::NoSuchOrder(id))
    }

    /// `action pay`: 未払い → 支払い済み。
    pub fn pay(&mut self, id: usize) -> Result<(), OpError> {
        match self.get(id)?.status {
            Status::Unpaid => {}
            Status::Cancelled if self.bug == Some(Bug::PayCancelled) => self.deviated = true,
            s => return Err(OpError::WrongStatus(s)),
        }
        self.orders[id].status = Status::Paid;
        Ok(())
    }

    /// `action ship`: 支払い済み → 出荷済み。
    pub fn ship(&mut self, id: usize) -> Result<(), OpError> {
        match self.get(id)?.status {
            Status::Paid => {}
            Status::Unpaid if self.bug == Some(Bug::ShipUnpaid) => self.deviated = true,
            s => return Err(OpError::WrongStatus(s)),
        }
        self.orders[id].status = Status::Shipped;
        Ok(())
    }

    /// `action cancel`: 未払い・支払い済み → キャンセル。
    pub fn cancel(&mut self, id: usize) -> Result<(), OpError> {
        match self.get(id)?.status {
            Status::Unpaid => {}
            Status::Paid if self.bug == Some(Bug::StrictCancel) => {
                // 仕様は許すのに拒む（厳しすぎる）
                self.deviated = true;
                return Err(OpError::WrongStatus(Status::Paid));
            }
            Status::Paid => {}
            Status::Shipped if self.bug == Some(Bug::CancelShipped) => self.deviated = true,
            s => return Err(OpError::WrongStatus(s)),
        }
        self.orders[id].status = Status::Cancelled;
        if self.bug == Some(Bug::CancelTouchesNext)
            && let Some(next) = self.orders.get_mut(id + 1)
            && matches!(next.status, Status::Unpaid | Status::Paid)
        {
            next.status = Status::Cancelled;
            self.deviated = true;
        }
        Ok(())
    }

    /// `action refund`: キャンセル済みで、まだ返金していない注文を返金済みにする。status には触れない。
    pub fn refund(&mut self, id: usize) -> Result<(), OpError> {
        let o = self.get(id)?;
        if o.status != Status::Cancelled {
            return Err(OpError::WrongStatus(o.status));
        }
        if o.refunded {
            if self.bug == Some(Bug::DoubleRefund) {
                self.deviated = true;
            } else {
                return Err(OpError::AlreadyRefunded);
            }
        }
        self.orders[id].refunded = true;
        if self.bug == Some(Bug::RefundRewritesStatus) {
            self.orders[id].status = Status::Unpaid;
            self.deviated = true;
        }
        Ok(())
    }
}
