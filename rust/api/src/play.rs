// Ad removal bought inside the Android app, through Google Play. The app only hands over the purchase token;
// what it is worth is asked from Google. Test mode: only purchases Google marks as made with a test card count,
// any other is neither granted nor acknowledged, so Google gives the money back by itself. See deploy/PAYMENTS.md.
use super::*;
use purchase::Event;
use reqwest::Method;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const PROVIDER: &str = "https://androidpublisher.googleapis.com";
const PACKAGE: &str = "dev.reminote.life_os";
/** Kept with every record, so test purchases can be told from real ones. */
const SOURCE: &str = "google-play-test";

pub(crate) struct Shop {
    api: String,
    product: String,
    account: google::Account,
    /** How often refunds are asked for, in seconds. */
    every: u64,
}
impl Shop {
    /** None while a setting is missing: then nothing is for sale in the app. */
    pub fn load() -> Option<Self> {
        let path = purchase::setting("PLAY_CREDENTIALS")?;
        // The characters Google Play allows, so it can stand in an address as it is.
        let product = purchase::setting("PLAY_PRODUCT").filter(|p| {
            p.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_'))
        })?;
        // Only the tests put a stand-in on this machine in Google's place.
        let (api, tokens, every) = match purchase::setting("PLAY_API") {
            Some(url) if url.starts_with("http://127.0.0.1:") => {
                let tokens = format!("{url}/token");
                (url, tokens, 1)
            }
            Some(_) => return None,
            None => (PROVIDER.into(), google::TOKENS.into(), 300),
        };
        let account = || -> Result<google::Account> {
            let v = serde_json::from_slice(&fs::read(path)?)?;
            google::Account::new(
                &v,
                "https://www.googleapis.com/auth/androidpublisher",
                tokens,
            )
        };
        Some(Self {
            account: account()
                .inspect_err(|e| eprintln!("Google Play purchases are off: {e}"))
                .ok()?,
            api,
            product,
            every,
        })
    }
    async fn call(
        &self,
        client: &reqwest::Client,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<reqwest::Response> {
        let res = client
            .request(
                method,
                format!(
                    "{}/androidpublisher/v3/applications/{PACKAGE}/purchases/{path}",
                    self.api
                ),
            )
            .bearer_auth(self.account.token(client).await?)
            .query(query)
            .timeout(Duration::from_secs(20))
            // Google wants a length even where there is nothing to say.
            .header("content-length", "0")
            .send()
            .await?;
        if res.status() == 401 {
            self.account.forget().await;
        }
        Ok(res)
    }
}

/** What the Android app needs to know: the product, and whether this account may buy it now. */
pub(crate) fn offer(shop: Option<&Shop>, me: &User, ads: &Value) -> Value {
    match shop {
        Some(s) if purchase::tester(me) => {
            json!({"product": s.product, "offer": ads["free"] == false})
        }
        _ => Value::Null,
    }
}

/** Ties a new reference to the account that is about to pay. Google keeps it with the purchase and learns no more. */
pub(crate) fn begin(
    shop: Option<&Shop>,
    db: &Connection,
    me: &User,
    listed: bool,
) -> Result<Value> {
    let shop = shop
        .filter(|_| purchase::tester(me))
        .ok_or_else(|| bad(503, "payments are off"))?;
    let reference = purchase::tie(db, SOURCE, me, listed)?;
    Ok(json!({"product": shop.product, "reference": reference}))
}

fn valid_token(s: &str) -> bool {
    (20..=1000).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}
/** One purchase and one refund per token, however often and by whichever way they are heard of. */
fn event_id(kind: &str, token: &str) -> String {
    format!("{kind}:{token}")
}

async fn store(api: &Arc<Api>, event: Event) -> Result<String> {
    let api = api.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = api.db();
        let db = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let uid = purchase::record(&db, SOURCE, &event)?;
        db.commit()?;
        Ok(uid)
    })
    .await?
}

/**
 * POST /api/payments/play: a token from the app. The purchase goes to the account whose reference it carries,
 * whoever sends it; `yours` says whether that is the sender.
 */
pub(crate) async fn claim(api: &Arc<Api>, me: &User, token: &str) -> Result<Value> {
    let shop = api
        .play
        .as_ref()
        .ok_or_else(|| bad(503, "payments are off"))?;
    ensure!(valid_token(token), bad(400, "invalid token"));
    let away = |e: anyhow::Error| {
        // The address holds the purchase token, which has no place in the log.
        match e.downcast::<reqwest::Error>() {
            Ok(e) => eprintln!("Google Play failed: {}", e.without_url()),
            Err(e) => eprintln!("Google Play failed: {e}"),
        }
        bad(502, "Google Play unavailable")
    };
    let res = shop
        .call(
            &api.client,
            Method::GET,
            &format!("productsv2/tokens/{token}"),
            &[],
        )
        .await
        .map_err(away)?;
    // Google's words for a token it never gave out, or not for this app.
    ensure!(
        !matches!(res.status().as_u16(), 400 | 404 | 410),
        bad(403, "unknown purchase")
    );
    let p: Value = match res.error_for_status() {
        Ok(r) => r.json().await.map_err(|e| away(e.into()))?,
        Err(e) => return Err(away(e.into())),
    };
    ensure!(
        p["productLineItem"]
            .as_array()
            .is_some_and(|l| l.len() == 1 && l[0]["productId"] == shop.product),
        bad(403, "another product")
    );
    ensure!(
        p["testPurchaseContext"]["fopType"] == "TEST",
        bad(403, "live payments are off")
    );
    let reference = p["obfuscatedExternalAccountId"]
        .as_str()
        .ok_or_else(|| bad(404, "unknown reference"))?
        .to_owned();
    let (kind, state, at) = match string(&p["purchaseStateContext"]["purchaseState"]) {
        "PURCHASED" => (
            "purchase",
            "purchased",
            OffsetDateTime::parse(string(&p["purchaseCompletionTime"]), &Rfc3339)
                .map_err(|e| away(e.into()))?
                .unix_timestamp(),
        ),
        "CANCELLED" => ("refund", "cancelled", auth::now() as i64),
        // Not paid yet, e.g. in cash at a shop: nothing is granted.
        "PENDING" => return Ok(json!({"state": "pending"})),
        _ => return Err(away(anyhow!("unknown purchase state"))),
    };
    let uid = store(
        api,
        Event {
            id: event_id(kind, token),
            kind,
            reference,
            at,
        },
    )
    .await?;
    // Unacknowledged purchases are given back by Google after three days (three minutes for test cards).
    // The app sends the token again until this has worked.
    if kind == "purchase" && p["acknowledgementState"] != "ACKNOWLEDGEMENT_STATE_ACKNOWLEDGED" {
        shop.call(
            &api.client,
            Method::POST,
            &format!("products/{}/tokens/{token}:acknowledge", shop.product),
            &[],
        )
        .await
        .and_then(|r| Ok(r.error_for_status()?))
        .map_err(away)?;
    }
    Ok(json!({"state": state, "yours": uid == me.uid}))
}

/** Asks Google for refunds, cancellations and chargebacks for as long as the server runs. */
pub(crate) fn watch(api: &Arc<Api>) {
    let Some(every) = api.play.as_ref().map(|s| s.every) else {
        return;
    };
    let weak = Arc::downgrade(api);
    tokio::spawn(async move {
        loop {
            let Some(api) = weak.upgrade() else { break };
            if let Err(e) = voided(&api).await {
                eprintln!("Google Play refunds failed: {e}");
            }
            drop(api);
            tokio::time::sleep(Duration::from_secs(every)).await;
        }
    });
}

/**
 * Reads the whole list each time. It goes back 30 days, so what was missed while the server was down, or came
 * before its purchase was known here, is caught by a later round.
 */
async fn voided(api: &Arc<Api>) -> Result<()> {
    let shop = api.play.as_ref().ok_or_else(|| anyhow!("off"))?;
    let mut page = String::new();
    loop {
        let query = [("token", page.as_str())];
        let query = if page.is_empty() { &[][..] } else { &query[..] };
        let list: Value = shop
            .call(&api.client, Method::GET, "voidedpurchases", query)
            .await?
            .error_for_status()?
            .json()
            .await?;
        for v in list["voidedPurchases"].as_array().into_iter().flatten() {
            let token = string(&v["purchaseToken"]);
            let known: Option<String> = api
                .db()
                .query_row(
                    "SELECT external_ref FROM purchase_events p WHERE source=?1 AND event_id=?2
                     AND NOT EXISTS (SELECT 1 FROM purchase_events WHERE source=?1 AND event_id=?3)",
                    [
                        SOURCE,
                        &event_id("purchase", token),
                        &event_id("refund", token),
                    ],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(reference) = known else { continue };
            let at = string(&v["voidedTimeMillis"]).parse::<i64>()? / 1000;
            store(
                api,
                Event {
                    id: event_id("refund", token),
                    kind: "refund",
                    reference,
                    at,
                },
            )
            .await?;
        }
        let next = string(&list["tokenPagination"]["nextPageToken"]);
        if next.is_empty() || next == page {
            return Ok(());
        }
        page = next.into();
    }
}
