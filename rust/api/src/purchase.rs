// Ad removal purchases, sold through Polar on the website (Google Play is in play.rs). Only a signed payment
// event writes them; no signed-in account can.
// This is test mode: the address below is Polar's sandbox, where no real money moves, and there is no setting
// that points it at the live one. Selling for real is a change here (see deploy/PAYMENTS.md).
use super::*;
use axum::http::HeaderMap;
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use ring::hmac;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const PROVIDER: &str = "https://sandbox-api.polar.sh";
/** Kept with every record, so test purchases can be told from real ones. */
const SOURCE: &str = "polar-sandbox";
/** How far the time a delivery was signed at may be from ours, in seconds. */
const TOLERANCE: u64 = 300;

pub(crate) fn setting(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/** What is needed to sell. With anything missing nothing is for sale. */
struct Shop {
    api: String,
    token: String,
    product: String,
    /** In the currency's smallest unit. */
    amount: i64,
    currency: String,
}

fn shop() -> Option<Shop> {
    setting("PAYMENT_WEBHOOK_SECRET")?;
    let price = setting("PAYMENT_PRICE")?;
    let (amount, currency) = price.split_once(' ')?;
    // Only the tests put a stand-in on this machine in the sandbox's place.
    let api = match setting("PAYMENT_API") {
        Some(url) if url.starts_with("http://127.0.0.1:") => url,
        Some(_) => return None,
        None => PROVIDER.into(),
    };
    Some(Shop {
        api,
        token: setting("PAYMENT_TOKEN")?,
        product: setting("PAYMENT_PRODUCT")?,
        amount: amount.parse().ok().filter(|n| *n > 0)?,
        currency: Some(currency.to_lowercase())
            .filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_lowercase()))?,
    })
}

/** Test cards are public, so only the accounts named here may use them to lose their ads. */
pub(crate) fn tester(me: &User) -> bool {
    me.verified
        && me.email.as_ref().is_some_and(|email| {
            setting("PAYMENT_TESTERS")
                .is_some_and(|list| list.split(',').any(|e| e.trim().to_lowercase() == *email))
        })
}

/** The price this account can buy at right now; null when it cannot or need not. */
pub(crate) fn offer(me: &User, ads: &Value) -> Value {
    match shop() {
        Some(s) if tester(me) && ads["free"] == false => {
            json!({"amount": s.amount, "currency": s.currency})
        }
        _ => Value::Null,
    }
}

/** Ties a new payment reference to the account that is about to pay; events carry only the reference. */
pub(crate) fn begin(db: &Connection, me: &User, listed: bool) -> Result<String> {
    ensure!(shop().is_some() && tester(me), bad(503, "payments are off"));
    tie(db, SOURCE, me, listed)
}

/** Keeps a new reference of `source` for this account, unless it is ad-free already. */
pub(crate) fn tie(db: &Connection, source: &str, me: &User, listed: bool) -> Result<String> {
    ensure!(
        ads(db, &me.uid, listed)?["free"] == false,
        bad(409, "already ad-free")
    );
    let reference = URL_SAFE_NO_PAD.encode(rand::random::<[u8; 24]>());
    db.execute(
        "INSERT INTO payment_refs(source,external_ref,uid,created) VALUES(?,?,?,?)",
        params![source, reference, me.uid, auth::now()],
    )?;
    Ok(reference)
}

/** Opens the payment page for a reference that is already kept. Polar learns nothing about the account. */
pub(crate) async fn open(api: &Api, reference: &str, origin: Option<String>) -> Result<Value> {
    let shop = shop().ok_or_else(|| bad(503, "payments are off"))?;
    let back = origin
        .filter(|o| o.starts_with("https://") || o.starts_with("http://127.0.0.1:"))
        .map(|o| format!("{o}/#/settings"));
    // The price is sent along, so what the offer says and what is charged come from one setting.
    let price = json!([{"amount_type": "fixed", "price_amount": shop.amount, "price_currency": shop.currency}]);
    let asked = api
        .client
        .post(format!("{}/v1/checkouts/", shop.api))
        .bearer_auth(&shop.token)
        .header("Polar-Version", "2026-10")
        .timeout(Duration::from_secs(20))
        .json(&json!({
            "products": [shop.product],
            "prices": {&shop.product: price},
            "currency": shop.currency,
            "metadata": {"reference": reference},
            "allow_discount_codes": false,
            "allow_trial": false,
            "success_url": back.as_ref().map(|b| format!("{b}/paid")),
            "return_url": back,
        }))
        .send()
        .await
        .and_then(|r| r.error_for_status());
    let page: Value = match asked {
        Ok(r) => r.json().await.unwrap_or_default(),
        Err(e) => {
            eprintln!("Checkout failed: {e}");
            Value::Null
        }
    };
    let url = string(&page["url"]);
    ensure!(
        (url.starts_with("https://") || url.starts_with(&shop.api))
            && page["amount"] == shop.amount
            && page["currency"] == shop.currency,
        bad(502, "payment page unavailable")
    );
    Ok(json!({"url": url}))
}

/** What the provider reported, in our own words. */
pub(crate) struct Event {
    pub id: String,
    pub kind: &'static str,
    pub reference: String,
    pub at: i64,
}

/**
 * The adapter: the one place that knows how Polar signs (Standard Webhooks) and words its events.
 * None for genuine events that are not about a whole purchase of ours.
 */
fn verified(secret: &str, headers: &HeaderMap, raw: &[u8]) -> Result<Option<Event>> {
    let denied = || bad(401, "invalid signature");
    let header = |name| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    };
    let (id, sent) = (header("webhook-id"), header("webhook-timestamp"));
    let signed = [format!("{id}.{sent}.").as_bytes(), raw].concat();
    // Endpoints made since September 2026 sign with the decoded secret, older ones with its text.
    let keys = [
        Some(secret.as_bytes().to_vec()),
        secret
            .strip_prefix("whsec_")
            .and_then(|s| STANDARD.decode(s).ok())
            .filter(|key| key.len() >= 24),
    ];
    let genuine = header("webhook-signature")
        .split(' ')
        .filter_map(|s| STANDARD.decode(s.strip_prefix("v1,")?).ok())
        .any(|s| {
            keys.iter().flatten().any(|key| {
                hmac::verify(&hmac::Key::new(hmac::HMAC_SHA256, key), &signed, &s).is_ok()
            })
        });
    ensure!(genuine, denied());
    // Every attempt is signed anew, so an old one can only be a copy.
    let sent: u64 = sent.parse().map_err(|_| denied())?;
    ensure!(auth::now().abs_diff(sent) <= TOLERANCE, denied());

    let invalid = || bad(400, "invalid event");
    let b: Value = serde_json::from_slice(raw).map_err(|_| bad(400, "invalid json"))?;
    let order = &b["data"];
    let kind = match (string(&b["type"]), string(&order["status"])) {
        ("order.paid", _) => "purchase",
        // A partial refund leaves the purchase standing.
        ("order.refunded", "refunded") => "refund",
        _ => return Ok(None),
    };
    let Some(reference) = order["metadata"]["reference"].as_str() else {
        return Ok(None);
    };
    ensure!((1..=200).contains(&id.len()), invalid());
    Ok(Some(Event {
        id: id.into(),
        kind,
        reference: reference.into(),
        at: OffsetDateTime::parse(string(&b["timestamp"]), &Rfc3339)
            .map_err(|_| invalid())?
            .unix_timestamp(),
    }))
}

/** POST /api/payments/events, from the provider's server. Without a secret every event is refused. */
pub(crate) async fn receive(api: Arc<Api>, r: Request) -> Result<Value> {
    let secret = setting("PAYMENT_WEBHOOK_SECRET").ok_or_else(|| bad(503, "payments are off"))?;
    let headers = r.headers().clone();
    let raw = axum::body::to_bytes(r.into_body(), 64 * 1024)
        .await
        .map_err(|_| bad(413, "body too large"))?;
    let Some(event) = verified(&secret, &headers, &raw)? else {
        return Ok(json!({"ok": true}));
    };
    tokio::task::spawn_blocking(move || {
        let mut conn = api.db();
        let db = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        record(&db, SOURCE, &event)?;
        db.commit()?;
        Ok(json!({"ok": true}))
    })
    .await?
}

/** Keeps the event and brings the purchase in line with it, in the caller's transaction. Returns whose it is. */
pub(crate) fn record(db: &Connection, source: &str, e: &Event) -> Result<String> {
    let uid: String = db
        .query_row(
            "SELECT uid FROM payment_refs WHERE source=? AND external_ref=?",
            [source, &e.reference],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| bad(404, "unknown reference"))?;
    let seen: Option<(String, String)> = db
        .query_row(
            "SELECT kind,external_ref FROM purchase_events WHERE source=? AND event_id=?",
            [source, &e.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((kind, reference)) = seen {
        ensure!(
            kind == e.kind && reference == e.reference,
            bad(409, "event id already used")
        );
        return Ok(uid);
    }
    db.execute(
        "INSERT INTO purchase_events(source,event_id,kind,external_ref,uid,occurred_at,received_at) VALUES(?,?,?,?,?,?,?)",
        params![source, e.id, e.kind, e.reference, uid, e.at, auth::now()],
    )?;
    if e.kind == "refund" {
        // Without a purchase yet, the kept event refunds it on arrival (below).
        db.execute(
            "UPDATE purchases SET refunded_at=? WHERE source=? AND external_ref=? AND refunded_at IS NULL",
            params![e.at, source, e.reference],
        )?;
    } else {
        db.execute(
            "INSERT INTO purchases(uid,source,external_ref,purchased_at,refunded_at)
             SELECT ?1,?2,?3,?4,MIN(occurred_at) FROM purchase_events
             WHERE source=?2 AND external_ref=?3 AND kind='refund'
             ON CONFLICT DO NOTHING",
            params![uid, source, e.reference, e.at],
        )?;
    }
    Ok(uid)
}

/** Whether the account sees no ads, and why. The admin's list and purchases are separate reasons: either is enough. */
pub(crate) fn ads(db: &Connection, uid: &str, listed: bool) -> Result<Value> {
    // NULL without purchases, 0 when all of them were refunded.
    let paid: Option<bool> = db.query_row(
        "SELECT MAX(refunded_at IS NULL) FROM purchases WHERE uid=?",
        [uid],
        |r| r.get(0),
    )?;
    Ok(match (listed, paid) {
        (true, _) => json!({"free": true, "reason": "admin"}),
        (_, Some(true)) => json!({"free": true, "reason": "purchase"}),
        (_, Some(false)) => json!({"free": false, "reason": "refunded"}),
        _ => json!({"free": false, "reason": null}),
    })
}
