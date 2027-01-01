//! The language model some accounts may use. The server checks the sign-in and adds its own key (web/src/ai.ts).
use crate::{Error, Result, account::Client};
use reqwest::Method;
use serde_json::{Value, json};

const MODEL: &str = "nvidia/nemotron-3.5-lightning-30b-a3b";

impl Client {
    pub async fn may_use_ai(&self) -> Result<bool> {
        let (session, run) = self.session()?;
        let me = self.api.get(&session, "/api/me").await?;
        self.still(run)?;
        Ok(me["ai"] == true)
    }
    /// What `prompt` asks for, about `input`. With a schema the answer is JSON that follows it.
    pub async fn ask_ai(&self, prompt: &str, input: &str, schema: Option<Value>) -> Result<String> {
        let (session, run) = self.session()?;
        let mut body = json!({
            "model": MODEL,
            "messages": [{"role": "system", "content": prompt}, {"role": "user", "content": input}],
            "temperature": 0.2, "max_tokens": if schema.is_some() { 4096 } else { 1024 }, "stream": false,
            "chat_template_kwargs": {"enable_thinking": schema.is_some()},
        });
        if let Some(schema) = schema {
            body["reasoning_budget"] = 512.into();
            body["response_format"] =
                json!({"type": "json_schema", "json_schema": {"name": "result", "schema": schema}});
        }
        let answer = self
            .api
            .call(
                &session,
                Method::POST,
                "/api/nvidia/chat/completions",
                Some(&body),
            )
            .await?;
        self.still(run)?;
        let first = &answer["choices"][0];
        let text = first["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .trim();
        // Cut short, or nothing at all
        if text.is_empty() || first["finish_reason"] == "length" {
            return Err(Error::Server(502, "incomplete".into()));
        }
        Ok(text.into())
    }
}
