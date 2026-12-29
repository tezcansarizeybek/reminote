//! Sağlayıcı seçimi: sıradaki modeli dener, kota veya erişim sorununda diğerine geçer, en son yereli kullanır.
use crate::{
    memory::Result,
    model::{Choice, Company, Connector},
    providers::{Failure, Fault, Reply, Response, Target, Usage, cancelled},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use tokio::sync::{Semaphore, watch};

/// Yanıtın göreve uygunluğunu denetler ve zararsız kusurları düzeltir.
pub type Check = Arc<dyn Fn(&mut Reply) -> Result<()> + Send + Sync>;

pub fn estimate(prompt: &str, output: u32) -> u64 {
    (prompt.len() as u64).div_ceil(3) + u64::from(output) + 96
}

#[derive(Clone, Debug)]
pub struct Attempt {
    pub choice: Choice,
    pub elapsed: Duration,
    pub usage: Usage,
    pub error: Option<Failure>,
}
pub enum Progress {
    Started(Choice),
    Switched(Choice, Failure),
}
pub struct Outcome {
    pub result: std::result::Result<Response, Failure>,
    pub attempts: Vec<Attempt>,
}

#[derive(Clone)]
pub struct Rest {
    until: Instant,
    pub reason: String,
}
impl Rest {
    pub fn left(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }
}

pub struct Router {
    gates: HashMap<Connector, Arc<Semaphore>>,
    /// Bütün yerel modeller aynı bilgisayarın belleğini paylaşır.
    local: Arc<Semaphore>,
    resting: Mutex<HashMap<Choice, Rest>>,
}
impl Router {
    pub fn new(company: &Company) -> Self {
        Self {
            gates: Connector::ALL
                .into_iter()
                .map(|connector| {
                    (
                        connector,
                        Arc::new(Semaphore::new(company.limit(connector))),
                    )
                })
                .collect(),
            local: Arc::new(Semaphore::new(company.limit(Connector::Ollama))),
            resting: Mutex::default(),
        }
    }
    pub fn resting(&self) -> Vec<(Choice, Rest)> {
        let mut resting = self.resting.lock().unwrap_or_else(PoisonError::into_inner);
        resting.retain(|_, rest| !rest.left().is_zero());
        let mut list: Vec<_> = resting
            .iter()
            .map(|(choice, rest)| (choice.clone(), rest.clone()))
            .collect();
        list.sort_by_key(|(choice, _)| choice.label());
        list
    }
    pub fn clear(&self) {
        self.resting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
    pub fn is_resting(&self, choice: &Choice) -> bool {
        self.resting()
            .iter()
            .any(|(other, _)| other == choice || covers(other, choice))
    }
    pub fn rest(&self, choice: &Choice, failure: &Failure) {
        let (seconds, whole_account) = match failure.fault {
            // Nvidia dakikalık istek sınırı uygular, kısa sürede yeniden açılır.
            Fault::Quota if choice.model.starts_with("nvidia/") => (60, false),
            Fault::Quota => (600, false),
            Fault::Auth => (300, true),
            Fault::Missing => (120, false),
            Fault::Denied => (120, false),
            Fault::Unavailable => (30, false),
            // Yanıt vermeyen model diğer ajanları da aynı süre bekletmesin.
            Fault::Timeout => (300, false),
            _ => return,
        };
        let mut key = choice.clone();
        if whole_account && choice.connector != Connector::OpenCode {
            key.model = "*".into();
        }
        // Ücretsiz modeller tek hesap kotasını paylaşır. Biri dolduysa diğerleri de doludur.
        if failure.fault == Fault::Quota && choice.model.starts_with("opencode/") {
            key.model = "opencode/*".into();
        }
        self.resting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                key,
                Rest {
                    until: Instant::now() + Duration::from_secs(seconds),
                    reason: failure.message.clone(),
                },
            );
    }

    /// `backend` gerçek istemci veya demo yanıtıdır.
    pub async fn run<F, Fut>(
        &self,
        targets: Vec<Target>,
        prompt: &str,
        check: &Check,
        mut cancel: watch::Receiver<bool>,
        progress: impl Fn(Progress),
        backend: F,
    ) -> Outcome
    where
        F: Fn(Target, String) -> Fut,
        Fut: Future<Output = Result<Response>>,
    {
        let mut attempts: Vec<Attempt> = Vec::new();
        let mut last = Failure::new(
            Fault::Missing,
            "Hazır bir sağlayıcı yok. Ayarlardan bağlantıları kontrol et",
        );
        for pass in 0..2 {
            let mut transient = false;
            let retry: Vec<Choice> = attempts
                .iter()
                .filter(|a| {
                    a.error
                        .as_ref()
                        .is_some_and(|e| e.fault == Fault::Unavailable)
                })
                .map(|a| a.choice.clone())
                .collect();
            for (index, target) in targets.iter().enumerate() {
                let choice = &target.choice;
                let need = estimate(prompt, 0);
                if target.room > 0 && need > target.room {
                    if attempts.is_empty() {
                        last = Failure::new(
                            Fault::TooLarge,
                            format!(
                                "İstek yaklaşık {} bin token, hazır modellerin hiçbirine sığmıyor",
                                need.div_ceil(1000)
                            ),
                        );
                    }
                    continue;
                }
                // İkinci turda yalnızca geçici sorun yaşayanlar yeniden denenir.
                if pass == 1 && !retry.contains(choice) {
                    continue;
                }
                // Son seçenek dinlenmede olsa bile hiç denemeden vazgeçilmez.
                let only_hope = attempts.is_empty() && index + 1 == targets.len();
                if self.is_resting(choice) && !only_hope && pass == 0 {
                    continue;
                }
                let gate = if choice.is_local() {
                    Some(self.local.clone())
                } else {
                    self.gates.get(&choice.connector).cloned()
                };
                let permit = tokio::select! {
                    permit = async {
                        match gate { Some(gate) => gate.acquire_owned().await.ok(), None => None }
                    } => permit,
                    () = cancelled(&mut cancel) => return Outcome {
                        result: Err(Failure::new(Fault::Cancelled, "İptal edildi")), attempts,
                    },
                };
                // Sırada beklerken başka bir ajan bu modelin kotasının dolduğunu görmüş olabilir.
                if self.is_resting(choice) && !only_hope && pass == 0 {
                    continue;
                }
                if !attempts.is_empty() {
                    progress(Progress::Switched(choice.clone(), last.clone()));
                }
                progress(Progress::Started(choice.clone()));
                let mut text = prompt.to_owned();
                // Yerel deneme ücretsizdir ve küçük modeller daha çok düzeltme ister.
                let repairs = if choice.is_local() { 3 } else { 1 };
                for repair in 0..=repairs {
                    let started = Instant::now();
                    let answer = backend(target.clone(), text.clone()).await;
                    let mut usage = Usage::default();
                    let mut rejected = String::new();
                    let answer = answer
                        .map_err(Failure::from_error)
                        .and_then(|mut response| {
                            usage = response.usage.clone();
                            match check(&mut response.reply) {
                                Ok(()) => Ok(response),
                                Err(error) => {
                                    rejected = serde_json::to_string(&response.reply)
                                        .unwrap_or_default()
                                        .chars()
                                        .take(6_000)
                                        .collect();
                                    Err(Failure::new(Fault::BadReply, error.to_string()))
                                }
                            }
                        });
                    attempts.push(Attempt {
                        choice: choice.clone(),
                        elapsed: started.elapsed(),
                        usage,
                        error: answer.as_ref().err().cloned(),
                    });
                    match answer {
                        Ok(response) => {
                            return Outcome {
                                result: Ok(response),
                                attempts,
                            };
                        }
                        Err(failure) => last = failure,
                    }
                    // Uzun uğraşıp yine de bozuk yanıt veren modelde ısrar edilmez, sıradaki denenir.
                    let slow = started.elapsed() > TRYING && index + 1 < targets.len();
                    if last.fault != Fault::BadReply || repair == repairs || slow {
                        break;
                    }
                    text = format!(
                        "{prompt}\n\nYour previous reply was rejected. Reason: {}\nPrevious reply: {rejected}\nFix the problem and return only one JSON object.",
                        last.message
                    );
                }
                drop(permit);
                if last.fault == Fault::Cancelled {
                    return Outcome {
                        result: Err(last),
                        attempts,
                    };
                }
                self.rest(choice, &last);
                transient |= last.fault == Fault::Unavailable;
            }
            if pass == 1 || !transient {
                break;
            }
            tokio::select! {
                () = tokio::time::sleep(Duration::from_secs(2)) => {},
                () = cancelled(&mut cancel) => {
                    last = Failure::new(Fault::Cancelled, "İptal edildi");
                    break;
                }
            }
        }
        Outcome {
            result: Err(last),
            attempts,
        }
    }
}

/// Bozuk yanıtın aynı modele düzelttirileceği en uzun ilk deneme.
const TRYING: Duration = Duration::from_secs(40);

/// `*` bütün istemciyi, `sağlayıcı/*` o hesabın bütün modellerini kapsar.
fn covers(resting: &Choice, choice: &Choice) -> bool {
    resting.connector == choice.connector
        && resting
            .model
            .strip_suffix('*')
            .is_some_and(|prefix| choice.model.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::Kind;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn target(connector: Connector, model: &str) -> Target {
        Target {
            choice: Choice::new(connector, model),
            ..Target::default()
        }
    }
    fn pass() -> Result<Response> {
        Ok(Response {
            reply: serde_json::from_str(r#"{"kind":"pass"}"#)?,
            usage: Usage::default(),
        })
    }
    fn any() -> Check {
        Arc::new(|reply| reply.validate(&[Kind::Pass]))
    }

    #[tokio::test]
    async fn full_quota_moves_to_next_provider_and_ends_at_local() {
        let router = Router::new(&Company::default());
        let targets = vec![
            target(Connector::Claude, "opus"),
            target(Connector::OpenCode, "google/x"),
            target(Connector::OpenCode, "ollama/yerel"),
        ];
        let (_stop, cancel) = watch::channel(false);
        let check = any();
        let run = || {
            router.run(
                targets.clone(),
                "iş",
                &check,
                cancel.clone(),
                |_| {},
                |target, _| async move {
                    match target.choice.connector {
                        _ if target.choice.is_local() => pass(),
                        Connector::Claude => {
                            Err(Failure::new(Fault::Quota, "session limit").into())
                        }
                        Connector::OpenCode => Err(Failure::new(Fault::Auth, "giriş yok").into()),
                        _ => pass(),
                    }
                },
            )
        };
        let first = run().await;
        assert!(first.result.is_ok());
        assert_eq!(first.attempts.len(), 3);
        assert!(first.attempts[2].choice.is_local());
        // Dolu kota tekrar tekrar denenmez.
        let second = run().await;
        assert_eq!(second.attempts.len(), 1);
        assert_eq!(router.resting().len(), 2);
    }

    #[tokio::test]
    async fn models_that_cannot_hold_the_request_are_never_called() {
        let router = Router::new(&Company::default());
        let mut small = target(Connector::Claude, "haiku");
        small.room = 200;
        let (_stop, cancel) = watch::channel(false);
        let (check, work) = (any(), "x".repeat(3_000));
        let run = |targets| {
            router.run(
                targets,
                &work,
                &check,
                cancel.clone(),
                |_| {},
                |target, _| async move {
                    assert_eq!(target.choice.connector, Connector::Codex);
                    pass()
                },
            )
        };
        let done = run(vec![small.clone(), target(Connector::Codex, "")]).await;
        assert!(done.result.is_ok() && done.attempts.len() == 1);
        let failed = run(vec![small]).await;
        assert!(failed.attempts.is_empty());
        assert_eq!(
            failed.result.map(|_| ()).unwrap_err().fault,
            Fault::TooLarge
        );
    }

    #[test]
    fn free_quota_rests_every_free_model_but_not_nvidia() {
        let router = Router::new(&Company::default());
        let choice = |model: &str| Choice::new(Connector::OpenCode, model);
        router.rest(
            &choice("opencode/a-free"),
            &Failure::new(Fault::Quota, "Free usage limit reached"),
        );
        assert!(router.is_resting(&choice("opencode/b-free")));
        assert!(!router.is_resting(&choice("nvidia/x")));
    }

    #[tokio::test]
    async fn malformed_reply_gets_one_repair_before_switching() {
        let router = Router::new(&Company::default());
        let calls = AtomicUsize::new(0);
        let (_stop, cancel) = watch::channel(false);
        let outcome = router
            .run(
                vec![target(Connector::Claude, "haiku")],
                "iş",
                &any(),
                cancel,
                |_| {},
                |_, prompt| {
                    let n = calls.fetch_add(1, Ordering::SeqCst);
                    async move {
                        if n == 0 {
                            return Err(Failure::new(Fault::BadReply, "alan eksik").into());
                        }
                        assert!(prompt.contains("alan eksik"));
                        pass()
                    }
                },
            )
            .await;
        assert!(outcome.result.is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(router.resting().is_empty());
    }

    #[tokio::test]
    async fn sixty_calls_respect_the_connector_limit() {
        let mut company = Company::default();
        company.limits.insert(Connector::OpenCode, 20);
        let router = Arc::new(Router::new(&company));
        let (live, peak) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (_stop, cancel) = watch::channel(false);
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..60 {
            let (router, live, peak, cancel) =
                (router.clone(), live.clone(), peak.clone(), cancel.clone());
            set.spawn(async move {
                router
                    .run(
                        vec![target(Connector::OpenCode, "a/b")],
                        "iş",
                        &any(),
                        cancel,
                        |_| {},
                        |_, _| {
                            let (live, peak) = (live.clone(), peak.clone());
                            async move {
                                let now = live.fetch_add(1, Ordering::SeqCst) + 1;
                                peak.fetch_max(now, Ordering::SeqCst);
                                tokio::time::sleep(Duration::from_millis(15)).await;
                                live.fetch_sub(1, Ordering::SeqCst);
                                pass()
                            }
                        },
                    )
                    .await
                    .result
                    .is_ok()
            });
        }
        while let Some(done) = set.join_next().await {
            assert!(done.unwrap());
        }
        assert_eq!(peak.load(Ordering::SeqCst), 20);
    }
}
