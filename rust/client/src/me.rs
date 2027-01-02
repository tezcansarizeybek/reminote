//! What the server says about this account: whether it runs the place, and whether it sees ads.
use crate::{Result, account::Client};
use reqwest::Method;
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Me {
    pub admin: bool,
    /// Whether the account is free of ads; None while the server did not say.
    pub ad_free: Option<bool>,
    /// Why, or why no longer: "admin", "purchase" or "refunded".
    pub reason: Option<String>,
    /// What it costs to be rid of them, in the currency's smallest part. None while nothing is on sale.
    pub price: Option<(f64, String)>,
}
fn read(me: &Value) -> Me {
    let offer = &me["offer"];
    Me {
        admin: me["admin"] == true,
        ad_free: me["ads"]["free"].as_bool(),
        reason: me["ads"]["reason"].as_str().map(str::to_owned),
        price: offer["amount"]
            .as_f64()
            .zip(offer["currency"].as_str().map(str::to_owned)),
    }
}
impl Client {
    pub async fn me(&self) -> Result<Me> {
        let (session, run) = self.session()?;
        let me = self.api.get(&session, "/api/me").await?;
        self.still(run)?;
        Ok(read(&me))
    }
    /// The address of the payment page. The server ties the payment to this account first.
    pub async fn checkout(&self) -> Result<String> {
        let (session, _) = self.session()?;
        let path = "/api/payments/checkout";
        let answer = self.api.call(&session, Method::POST, path, None).await?;
        Ok(answer["url"].as_str().unwrap_or_default().to_owned())
    }
    /// Who may use the language model, for who runs the place; with a list it is that one from now on.
    pub async fn ai_access(&self, emails: Option<Vec<String>>) -> Result<Vec<String>> {
        let (session, run) = self.session()?;
        let path = "/api/admin/ai-access";
        let answer = match emails {
            Some(emails) => {
                let body = json!({ "emails": emails });
                let put = self.api.call(&session, Method::PUT, path, Some(&body));
                put.await?
            }
            None => self.api.get(&session, path).await?,
        };
        self.still(run)?;
        let list = answer["emails"].as_array().into_iter().flatten();
        let mut list: Vec<String> = list.filter_map(|e| Some(e.as_str()?.to_owned())).collect();
        list.sort();
        Ok(list)
    }
    /// Something of the user's at Google, with the leave they gave there. Nothing of this account goes along.
    pub async fn at_google(&self, url: &str, token: &str) -> Result<Value> {
        self.api.at_google(url, token).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_answer() {
        assert_eq!(read(&Value::Null), Me::default());
        let me = read(
            &json!({"admin": true, "ads": {"free": false, "reason": "refunded"}, "offer": {"amount": 9900, "currency": "TRY"}}),
        );
        assert!(me.admin && me.ad_free == Some(false));
        assert_eq!(me.reason.as_deref(), Some("refunded"));
        assert_eq!(me.price, Some((9900., "TRY".into())));
    }
}
