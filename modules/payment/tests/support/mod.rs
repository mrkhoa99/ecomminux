//! A shop with payments, and a bank that fails on purpose.

#![allow(dead_code, reason = "not every test file needs everything")]
#![allow(clippy::unwrap_used, reason = "a failed unwrap is a failed test")]

use access::AccessControl;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use access::api::{AddApp, AddRole, CreateKey, GiveRole};
use audit::Audit;
use axum::body::Body;
use axum::http::Request;
use catalog::Catalog;
use catalog::api::{AddChannel, AddMarket};
use ecomminux_http::Api;
use ecomminux_kernel::access::{Access, Caller};
use ecomminux_kernel::api::{Input, Message, TimeZone};
use ecomminux_kernel::command::{Command, CommandError, Database, Temporary, Tx};
use ecomminux_kernel::hook::Hook;
use ecomminux_kernel::money::Amount;
use ecomminux_kernel::{Module, Registry, Status, set_up};
use ecomminux_worker::Worker;
use payment::Payments;
use payment::api::{
    About, Answer, Answering, Ask, MoveAnswer, MoveAsk, MoveKind, NewPayment, Notice, Payment,
    Provider, Reason, Token, add_provider, settle, start,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::postgres::PgPool;
use tokio::sync::Semaphore;
use tower::ServiceExt;

pub(crate) static TEST: Caller = Caller::system("test");

/// What goes wrong with one request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    Nothing,
    /// It never reaches the bank.
    LostRequest,
    /// The bank does its work, but nobody hears of it.
    LostAnswer,
    /// It never reaches the bank, and the shop waits.
    HoldBefore,
    /// The bank does its work, and the shop waits until `release` gets a permit.
    HoldAfter,
}

/// A bank that takes the money once for each key. The token says what it answers.
pub(crate) struct Bank {
    known: Mutex<HashMap<String, (Ask, Answer)>>,
    /// One for each of the next requests.
    pub(crate) faults: Mutex<VecDeque<Fault>>,
    /// `pay` or `find`, for each request.
    pub(crate) requests: Mutex<Vec<&'static str>>,
    pub(crate) release: Semaphore,
    /// Money that was taken or given back, by key.
    moved: Mutex<HashMap<String, (MoveAsk, MoveAnswer)>>,
    /// What it answers to the next new moves. Without one, it does them.
    pub(crate) next: Mutex<VecDeque<MoveAnswer>>,
    pub(crate) holds_first: AtomicBool,
    pub(crate) can_refund: AtomicBool,
}

impl Bank {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            known: Mutex::default(),
            faults: Mutex::default(),
            requests: Mutex::default(),
            release: Semaphore::new(0),
            moved: Mutex::default(),
            next: Mutex::default(),
            holds_first: AtomicBool::new(false),
            can_refund: AtomicBool::new(true),
        })
    }

    pub(crate) fn fail(&self, faults: &[Fault]) {
        self.faults.lock().unwrap().extend(faults);
    }

    /// The requests since the last time.
    pub(crate) fn requests(&self) -> String {
        std::mem::take(&mut *self.requests.lock().unwrap()).join(" ")
    }

    /// Another answer for every payment that it knows.
    pub(crate) fn change(&self, change: impl Fn(&Ask, &mut Answer)) {
        for (ask, answer) in self.known.lock().unwrap().values_mut() {
            change(ask, answer);
        }
    }

    /// The purposes for which it has taken money, one for each time.
    pub(crate) fn paid(&self) -> Vec<String> {
        let known = self.known.lock().unwrap();
        let approved = known
            .values()
            .filter(|(_, answer)| matches!(answer, Answer::Approved { .. }));
        let mut paid: Vec<_> = approved
            .map(|(ask, _)| ask.purpose.clone().unwrap_or_default())
            .collect();
        paid.sort();
        paid
    }

    /// Another answer for every move of money that it knows.
    pub(crate) fn change_moves(&self, change: impl Fn(&MoveAsk, &mut MoveAnswer)) {
        for (ask, answer) in self.moved.lock().unwrap().values_mut() {
            change(ask, answer);
        }
    }

    /// It loses everything about moves of money.
    pub(crate) fn forget_moves(&self) {
        self.moved.lock().unwrap().clear();
    }

    /// What really has moved: the key of the payment, the kind and the amount.
    pub(crate) fn moved(&self) -> Vec<(String, MoveKind, i64)> {
        let moved = self.moved.lock().unwrap();
        let done = moved
            .values()
            .filter(|(_, answer)| matches!(answer, MoveAnswer::Done { .. }));
        let mut all: Vec<_> = done
            .map(|(ask, _)| (ask.payment_key.clone(), ask.kind, ask.amount.minor()))
            .collect();
        all.sort_by_key(|(key, kind, minor)| (key.clone(), *kind == MoveKind::Refund, *minor));
        all
    }

    /// The answer, or `None` for a new key.
    fn look(&self, ask: &Ask) -> Option<Answer> {
        let known = self.known.lock().unwrap();
        known.get(&ask.key).map(|(_, answer)| answer.clone())
    }

    async fn request<T>(
        &self,
        what: &'static str,
        work: impl FnOnce() -> T,
    ) -> Result<T, CommandError> {
        self.requests.lock().unwrap().push(what);
        let fault = self.faults.lock().unwrap().pop_front();
        let lost = Err(CommandError::Temporary(Temporary::Outside));
        match fault.unwrap_or(Fault::Nothing) {
            Fault::Nothing => Ok(work()),
            Fault::LostRequest => lost,
            Fault::LostAnswer => {
                work();
                lost
            }
            Fault::HoldBefore => {
                self.release.acquire().await.unwrap().forget();
                lost
            }
            Fault::HoldAfter => {
                let answer = work();
                self.release.acquire().await.unwrap().forget();
                Ok(answer)
            }
        }
    }
}

/// Only the bank can make it.
pub(crate) fn signature(body: &[u8]) -> String {
    let sum = body.iter().fold(7_u64, |sum, byte| {
        sum.wrapping_mul(31).wrapping_add(u64::from(*byte))
    });
    format!("secret-{sum}")
}

pub(crate) fn first_answer(ask: &Ask) -> Answer {
    let reference = format!("b-{}", ask.key);
    let approved = |reference: &str, amount| Answer::Approved {
        reference: reference.to_owned(),
        amount,
    };
    let waiting = |url: &str| Answer::Waiting {
        reference: reference.clone(),
        url: Some(url.to_owned()),
    };
    let more = |minor| Amount::from_minor(ask.amount.minor() + minor, ask.amount.currency());
    match ask.token.reveal() {
        "no" => Answer::Declined {
            reference: None,
            reason: Reason::NotEnoughMoney,
        },
        "wait" => waiting("https://bank.example/7"),
        "less" => approved(&reference, more(-1)),
        "more" => approved(&reference, more(1)),
        "yen" => approved(
            &reference,
            Amount::from_minor(ask.amount.minor(), "JPY".parse().unwrap()),
        ),
        "no name" => approved("", ask.amount),
        "long name" => approved(&"x".repeat(201), ask.amount),
        "control" => approved("a\nb", ask.amount),
        "same name" => approved("the same", ask.amount),
        "http" => waiting("http://bank.example/7"),
        "script" => waiting("javascript:alert(1)"),
        "long url" => waiting(&format!("https://bank.example/{}", "x".repeat(2000))),
        _ => approved(&reference, ask.amount),
    }
}

impl Provider for Bank {
    fn code(&self) -> &'static str {
        "bank"
    }

    fn description(&self) -> &'static str {
        "A bank that fails on purpose"
    }

    fn pay<'a>(&'a self, _: &'a Database, ask: &'a Ask) -> Answering<'a, Answer> {
        Box::pin(self.request("pay", move || {
            let mut known = self.known.lock().unwrap();
            let new = || (ask.clone(), first_answer(ask));
            known.entry(ask.key.clone()).or_insert_with(new).1.clone()
        }))
    }

    fn find<'a>(&'a self, _: &'a Database, ask: &'a Ask) -> Answering<'a, Option<Answer>> {
        Box::pin(self.request("find", move || self.look(ask)))
    }

    fn holds_first(&self) -> bool {
        self.holds_first.load(Ordering::Relaxed)
    }

    fn can_refund(&self) -> bool {
        self.can_refund.load(Ordering::Relaxed)
    }

    fn move_money<'a>(&'a self, _: &'a Database, ask: &'a MoveAsk) -> Answering<'a, MoveAnswer> {
        assert_eq!(ask.payment_reference, format!("b-{}", ask.payment_key));
        assert!(ask.amount.minor() <= ask.payment_amount.minor());
        Box::pin(self.request("move", move || {
            let mut moved = self.moved.lock().unwrap();
            let new = || {
                let next = self.next.lock().unwrap().pop_front();
                let reference = format!("m-{}", ask.key);
                let done = MoveAnswer::Done {
                    reference,
                    amount: ask.amount,
                };
                (ask.clone(), next.unwrap_or(done))
            };
            moved.entry(ask.key.clone()).or_insert_with(new).1.clone()
        }))
    }

    fn find_move<'a>(
        &'a self,
        _: &'a Database,
        ask: &'a MoveAsk,
    ) -> Answering<'a, Option<MoveAnswer>> {
        Box::pin(self.request("find_move", move || {
            let moved = self.moved.lock().unwrap();
            moved.get(&ask.key).map(|(_, answer)| answer.clone())
        }))
    }

    /// The signature is for the exact bytes. The body is such as `{"key": "..."}`, and can say anything else.
    fn notice(&self, message: &Message) -> Notice {
        if message.header("Bank-Signature") != Some(&signature(message.body())) {
            return Notice::NotGenuine;
        }
        let body: Value = serde_json::from_slice(message.body()).unwrap();
        let text = |name: &str| body[name].as_str().map(str::to_owned);
        let key = text("key").map(About::Key);
        let reference = text("reference").map(About::Reference);
        Notice::About(key.into_iter().chain(reference).collect())
    }
}

pub(crate) struct WithBank(pub(crate) Arc<Bank>);

impl Module for WithBank {
    fn name(&self) -> &'static str {
        "my_bank"
    }
    fn hooks(&self) -> Vec<Hook> {
        vec![add_provider(Arc::clone(&self.0) as Arc<dyn Provider>)]
    }
}

/// Does what an order will do.
pub(crate) struct Buy {
    pub(crate) new: NewPayment,
    /// The command fails after it has started the payment.
    pub(crate) fail: bool,
}

impl Command for Buy {
    const NAME: &'static str = "test.buy";
    const ACCESS: Access = Access::Public;
    type Output = i64;

    async fn run(&self, tx: &mut Tx) -> Result<i64, CommandError> {
        let id = start(tx, &self.new).await?.id;
        if self.fail {
            return Err(CommandError::Conflict("on purpose"));
        }
        Ok(id)
    }
}

pub(crate) struct Shop {
    pub(crate) db: PgPool,
    pub(crate) database: Database,
    pub(crate) router: axum::Router,
    pub(crate) worker: Worker,
    pub(crate) bank: Arc<Bank>,
    /// May do everything with payments.
    pub(crate) key: String,
}

pub(crate) fn euro(minor: i64) -> Amount {
    Amount::from_minor(minor, "EUR".parse().unwrap())
}

pub(crate) fn money(amount: &str, currency: &str) -> Value {
    json!({"amount": amount, "currency": currency})
}

pub(crate) fn new(purpose: &str, token: &str) -> NewPayment {
    NewPayment {
        purpose: purpose.to_owned(),
        market: 1,
        provider: "bank".to_owned(),
        token: Some(Token::new(token)),
        amount: euro(1200),
        is_shipped: true,
        time_zone: TimeZone::default(),
    }
}

/// Europe is the market 1 with the euro and the open channel 1. It offers the bank. Japan is 2 with the yen and the channel 2, and offers nothing.
pub(crate) async fn shop(db: &PgPool) -> Shop {
    let shop = shop_with(db, |bank| vec![Box::new(WithBank(bank))]).await;
    let methods = json!({"methods": [{"provider": "bank", "name": "Card"}]});
    let (status, answer) = shop.put("/markets/1", &methods).await;
    assert_eq!(status, 200, "{answer}");
    shop
}

/// Without any methods.
pub(crate) async fn shop_with(
    db: &PgPool,
    more: impl FnOnce(Arc<Bank>) -> Vec<Box<dyn Module>>,
) -> Shop {
    let bank = Bank::new();
    let mut modules: Vec<Box<dyn Module>> = vec![
        Box::new(AccessControl),
        Box::new(Audit),
        Box::new(Payments),
        Box::new(Catalog),
    ];
    modules.extend(more(Arc::clone(&bank)));
    let registry = Registry::new(modules).unwrap();
    let options = db.connect_options();
    let status = Status::new(&registry);
    set_up(&registry, &options, &status).await.unwrap();
    sqlx::raw_sql(include_str!("../../../../tests/empty_shop.sql"))
        .execute(db)
        .await
        .unwrap();
    let database = Database::new((*options).clone(), &registry);
    let router = Api::new(&registry).unwrap().router(database.clone());
    let worker = Worker::new(database.clone(), &registry);
    let mut shop = Shop {
        db: db.clone(),
        database,
        router,
        worker,
        bank,
        key: String::new(),
    };
    shop.key = shop
        .app(&[
            "payment.view",
            "payment.edit",
            "payment.receive",
            "payment.capture",
            "payment.refund",
        ])
        .await;
    let known = shop.number("SELECT count(*) FROM catalog.market").await;
    for (place, (code, currency, country)) in [("eu", "EUR", "FR"), ("jp", "JPY", "JP")]
        .into_iter()
        .enumerate()
    {
        if known > 0 {
            break;
        }
        let market =
            json!({"code": code, "name": code, "currency": currency, "countries": [country]});
        shop.run::<AddMarket>(market).await.unwrap();
        let channel = json!({"code": code, "name": code, "market": (place + 1).to_string()});
        shop.run::<AddChannel>(channel).await.unwrap();
    }
    shop.sql("UPDATE catalog.market SET open = true; UPDATE catalog.channel SET open = true")
        .await;
    shop
}

impl Shop {
    /// Runs a command with the same JSON as over HTTP.
    pub(crate) async fn run<C: Command + DeserializeOwned>(
        &self,
        json: Value,
    ) -> Result<C::Output, CommandError> {
        let Value::Object(body) = json else {
            panic!("{json}")
        };
        let input = Input {
            body,
            ..Input::default()
        };
        let command: C = input.read().map_err(CommandError::Invalid)?;
        self.database.execute(&TEST, &command).await
    }

    pub(crate) async fn buy(&self, new: NewPayment) -> Result<i64, CommandError> {
        let buy = Buy { new, fail: false };
        self.database.execute(&TEST, &buy).await
    }

    pub(crate) async fn settle(&self, id: i64) -> Payment {
        settle(&self.database, id).await.unwrap()
    }

    /// The state after asking the provider.
    pub(crate) async fn state(&self, id: i64) -> String {
        word(&self.settle(id).await)
    }

    /// A worker does what is waiting, as if the pauses were over.
    pub(crate) async fn work(&self) -> usize {
        self.sql("UPDATE kernel.job SET next_at = now()").await;
        self.worker.run_waiting_jobs().await
    }

    pub(crate) async fn sql(&self, sql: &str) {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::raw_sql(sql).execute(&self.db).await.unwrap();
    }

    pub(crate) async fn number(&self, sql: &str) -> i64 {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    pub(crate) async fn text(&self, sql: &str) -> Option<String> {
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::query_scalar(sql).fetch_one(&self.db).await.unwrap()
    }

    /// What the change log has about payments, such as `payment 1 created`.
    pub(crate) async fn changes(&self) -> Vec<String> {
        let sql = "SELECT substr(kind, 9) || ' ' || record_id || ' ' || action FROM kernel.change
             WHERE kind LIKE 'payment.%' ORDER BY id";
        sqlx::query_scalar(sql).fetch_all(&self.db).await.unwrap()
    }

    /// The key of a new app with these permissions.
    pub(crate) async fn app(&self, permissions: &[&str]) -> String {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("App {}", NEXT.fetch_add(1, Ordering::Relaxed));
        let add = AddApp { name: name.clone() };
        let caller = self.database.execute(&TEST, &add).await.unwrap();
        let permissions = permissions.iter().map(|one| (*one).to_owned()).collect();
        let role = AddRole { name, permissions };
        let role = self.database.execute(&TEST, &role).await.unwrap();
        let give = GiveRole { caller, role };
        self.database.execute(&TEST, &give).await.unwrap();
        let create = CreateKey { caller, days: None };
        let key = self.database.execute(&TEST, &create).await.unwrap();
        key.reveal().to_owned()
    }

    /// Without a key if it is empty.
    pub(crate) async fn send(
        &self,
        key: &str,
        method: &str,
        address: &str,
        body: Option<&Value>,
    ) -> (u16, Value) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // The rest is for staff.
        let is_public = address.starts_with("/channels/");
        let group = if is_public { "" } else { "/admin" };
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/v1{group}/payment{address}"));
        if !key.is_empty() {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        if method != "GET" {
            let next = NEXT.fetch_add(1, Ordering::Relaxed);
            request = request
                .header("Content-Type", "application/json")
                .header("Idempotency-Key", format!("test-{next}"));
        }
        let body = body.map(Value::to_string).unwrap_or_default();
        let request = request.body(Body::from(body)).unwrap();
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 28).await;
        (
            status,
            serde_json::from_slice(&body.unwrap()).unwrap_or_default(),
        )
    }

    pub(crate) async fn get(&self, address: &str) -> (u16, Value) {
        self.send(&self.key, "GET", address, None).await
    }

    /// The payment 1, 2, ... of 12.00 that is approved.
    pub(crate) async fn paid(&self, purpose: &str) -> i64 {
        let id = self.buy(new(purpose, "ok")).await.unwrap();
        assert_eq!(self.state(id).await, "approved");
        self.bank.requests();
        id
    }

    pub(crate) async fn refund(&self, id: i64, amount: &str) -> (u16, Value) {
        let body = json!({"amount": money(amount, "EUR")});
        self.move_with(id, "refunds", &body).await
    }

    /// `what` is `refunds` or `capture`.
    pub(crate) async fn move_with(&self, id: i64, what: &str, body: &Value) -> (u16, Value) {
        let address = format!("/payments/{id}/{what}");
        self.send(&self.key, "POST", &address, Some(body)).await
    }

    /// Such as `0.00 held, 12.00 taken, 0.00 refunding, 5.00 refunded, 7.00 refundable`.
    pub(crate) async fn sums(&self, id: i64) -> String {
        let (status, answer) = self.get(&format!("/payments/{id}/money")).await;
        assert_eq!(status, 200, "{answer}");
        let words = ["held", "taken", "refunding", "refunded", "refundable"];
        let words =
            words.map(|word| format!("{} {word}", answer[word]["amount"].as_str().unwrap()));
        words.join(", ")
    }

    /// The states of the moves, the oldest first.
    pub(crate) async fn moves(&self, id: i64) -> Vec<String> {
        let (_, answer) = self.get(&format!("/payments/{id}/money")).await;
        let moves = answer["moves"].as_array().unwrap().iter().rev();
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        let moves = moves.map(|one| {
            let amount = text(&one["amount"]["amount"]);
            format!("{} {amount} {}", text(&one["kind"]), text(&one["state"]))
        });
        moves.collect()
    }

    pub(crate) async fn put(&self, address: &str, body: &Value) -> (u16, Value) {
        self.send(&self.key, "PUT", address, Some(body)).await
    }

    pub(crate) async fn try_it(&self, trial: &Value) -> (u16, Value) {
        self.send(&self.key, "POST", "/trials", Some(trial)).await
    }

    /// A notice of the bank with this body.
    pub(crate) async fn notice(&self, body: &Value) -> (u16, Value) {
        let body = body.to_string();
        let signature = signature(body.as_bytes());
        self.message("bank", &body, &signature).await
    }

    pub(crate) async fn message(
        &self,
        provider: &str,
        body: &str,
        signature: &str,
    ) -> (u16, Value) {
        let request = Request::builder()
            .method("POST")
            .uri(format!("/v1/payment/notices/{provider}"))
            .header("Bank-Signature", signature)
            .body(Body::from(body.to_owned()));
        let answer = self.router.clone().oneshot(request.unwrap()).await.unwrap();
        let status = answer.status().as_u16();
        let body = axum::body::to_bytes(answer.into_body(), 1 << 28).await;
        (
            status,
            serde_json::from_slice(&body.unwrap()).unwrap_or_default(),
        )
    }

    /// The key of a payment, as the bank knows it.
    pub(crate) async fn key_of(&self, id: i64) -> String {
        let sql = format!("SELECT key::text FROM payment.payment WHERE id = {id}");
        self.text(&sql).await.unwrap()
    }

    /// A worker does only what it may do now. Pauses count.
    pub(crate) async fn work_now(&self) -> usize {
        self.worker.run_waiting_jobs().await
    }

    /// The methods that a buyer sees.
    pub(crate) async fn offered(&self, channel: &str) -> Value {
        let address = format!("/channels/{channel}");
        let (status, answer) = self.send("", "GET", &address, None).await;
        assert_eq!(status, 200, "{answer}");
        answer["methods"].clone()
    }
}

/// The state, and the reason if it was declined.
pub(crate) fn word(payment: &Payment) -> String {
    let payment = serde_json::to_value(payment).unwrap();
    let state = payment["state"].as_str().unwrap();
    match payment["reason"].as_str() {
        Some(reason) => format!("{state} {reason}"),
        None => state.to_owned(),
    }
}

/// The field and code of each mistake.
pub(crate) fn mistakes(answer: &Value) -> Vec<String> {
    let Some(problems) = answer["problems"].as_array() else {
        panic!("{answer}")
    };
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let problems = problems.iter();
    let problems = problems.map(|one| format!("{} {}", text(&one["field"]), text(&one["code"])));
    problems.collect()
}
