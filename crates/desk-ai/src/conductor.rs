//! A run from its start to its one end.

use crate::event::RunEvent;
use crate::link::Link;
use crate::provider::{Provider, Readiness, Task};
use crate::secret::Scrubber;
use crate::stop::StopCause;
use crate::tools::{Tools, Verdict};
use crate::transcript::{Line, Past, Speaker};
use desk_core::model::{AiState, Usage};
use sha2::{Digest as _, Sha256};
use std::io;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

/// What the app wants from a run.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub model: String,
    /// How much the model considers before it acts, in the words of the service; none leaves it to the service.
    pub effort: Option<String>,
    /// The instructions. They stay the same for the whole run, also after an interruption.
    pub system: String,
    /// Version of the instruction files, for the record.
    pub strategy: String,
    pub limit_usd: Option<f64>,
    pub limit_tokens: Option<u64>,
    /// Whether the AI may ask the user. A reviewer may not.
    pub may_ask: bool,
}

/// How a run reaches the app. The callbacks are called from several threads and should return quickly. States arrive one
/// after another; a callback must not pause the run or give it back itself.
#[derive(Clone)]
pub struct Host {
    pub tools: Arc<dyn Tools>,
    /// What the user changed since this was last called, in words for the model; none if nothing.
    pub news: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    /// The app itself is asking the user something at this moment. Until they have answered, the AI asks nothing.
    pub asking: Arc<dyn Fn() -> bool + Send + Sync>,
    /// The model begins a new answer and has everything before it that was handed out by `news`. Until then a second call
    /// of the same answer may still rest on the older picture.
    pub turn: Arc<dyn Fn() + Send + Sync>,
    pub events: Arc<dyn Fn(RunEvent) + Send + Sync>,
    /// Takes one line of the transcript; the app stores it in the project. No line contains a key.
    pub transcript: Arc<dyn Fn(String) + Send + Sync>,
}

/// Runs everything of this crate that waits for something. One per app.
pub struct Engine {
    handle: tokio::runtime::Handle,
    runtime: Option<tokio::runtime::Runtime>,
}

impl Drop for Engine {
    fn drop(&mut self) {
        // The last owner may be a callback on one of our own threads, where waiting is not possible.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

impl Engine {
    pub fn new() -> io::Result<Self> {
        let runtime =
            tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("ai").enable_all().build()?;
        Ok(Self { handle: runtime.handle().clone(), runtime: Some(runtime) })
    }

    pub(crate) fn handle(&self) -> &tokio::runtime::Handle {
        &self.handle
    }

    /// Whether a provider could start: installed, signed in, reachable. Nothing of the project is sent. Blocks.
    pub fn check(&self, provider: &dyn Provider) -> Result<Readiness, StopCause> {
        self.handle.block_on(provider.check())
    }

    /// Waits for work of this crate on the calling thread, such as the test of a connection. Blocks.
    pub fn wait_for<T>(&self, work: impl Future<Output = T>) -> T {
        self.handle.block_on(work)
    }

    /// Starts a run with the first message, in the words of the user.
    pub fn start(&self, provider: Arc<dyn Provider>, plan: Plan, host: Host, message: impl Into<String>) -> Run {
        self.begin(provider, plan, host, message, Speaker::User)
    }

    /// Starts a run with the first message, and says whose words it holds: nobody is quoted with a sentence of the app.
    pub fn begin(
        &self,
        provider: Arc<dyn Provider>,
        plan: Plan,
        host: Host,
        message: impl Into<String>,
        by: Speaker,
    ) -> Run {
        self.launch(provider, plan, host, Past::default(), message.into(), by)
    }

    /// Continues a run from its transcript, for example after the app was restarted, with a message of the user or
    /// without.
    pub fn resume(
        &self,
        provider: Arc<dyn Provider>,
        plan: Plan,
        host: Host,
        past: Past,
        message: Option<String>,
    ) -> Run {
        let by = if message.is_some() { Speaker::User } else { Speaker::App };
        let message = message.unwrap_or_else(|| {
            "The run was interrupted and goes on now. Look at the project before you continue: things may have changed."
                .to_owned()
        });
        self.launch(provider, plan, host, past, message, by)
    }

    fn launch(
        &self,
        provider: Arc<dyn Provider>,
        plan: Plan,
        host: Host,
        past: Past,
        message: String,
        by: Speaker,
    ) -> Run {
        let done = Arc::new(Done::default());
        let scrubber = Scrubber::new(provider.secrets());
        let link = match Link::new(host.clone(), &plan, past.usage.clone(), scrubber) {
            Ok(link) => link,
            Err(cause) => {
                // Without a usable list of tools there is no link; the app still hears of exactly one end.
                (host.events)(RunEvent::State { state: cause.state() });
                done.set(cause);
                return Run { link: None, done };
            }
        };
        let run = Run { link: Some(link.clone()), done: done.clone() };
        self.handle.spawn(async move {
            let cause = conduct(provider.as_ref(), plan, past, message, by, &link).await;
            link.halt();
            link.quiet().await;
            done.set(link.end(cause));
        });
        run
    }
}

async fn conduct(
    provider: &dyn Provider,
    plan: Plan,
    past: Past,
    message: String,
    by: Speaker,
    link: &Arc<Link>,
) -> StopCause {
    let mut past = past;
    let resumed = !past.lines.is_empty();
    let prefix = fingerprint(&[&provider.name(), &plan.model, &plan.system, &link.catalogue().text()]);
    if past.prefix.as_ref() != Some(&prefix) {
        // The messages belong to this beginning, down to the byte. With another one the run is retold instead.
        past.history.clear();
    }
    link.write(Line::Start {
        provider: provider.name(),
        model: plan.model.clone(),
        effort: plan.effort.clone(),
        strategy: plan.strategy.clone(),
        system: plan.system.clone(),
        tools: link.catalogue().names(),
        prefix,
        resumed,
    });
    link.publish();
    if plan.limit_usd.is_some() && !provider.knows_price(&plan.model) {
        return StopCause::PriceUnknown { model: plan.model };
    }
    let task = Task { model: plan.model, effort: plan.effort, system: plan.system, past };
    let mut session = match link.unless_stopped(provider.open(task, link.clone())).await {
        Ok(session) => session,
        Err(cause) => return cause,
    };
    let mut next = link.opening(message, by);
    let cause = loop {
        if let Err(cause) = session.turn(&next).await {
            break cause;
        }
        match link.after_turn().await {
            Some(text) => next = text,
            None => break StopCause::Finished,
        }
    };
    session.close().await;
    cause
}

fn fingerprint(parts: &[&str]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update(part.len().to_le_bytes());
        hash.update(part);
    }
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Default)]
struct Done {
    cause: Mutex<Option<StopCause>>,
    bell: Condvar,
}

impl Done {
    fn set(&self, cause: StopCause) {
        *self.cause.lock().unwrap_or_else(PoisonError::into_inner) = Some(cause);
        self.bell.notify_all();
    }
}

/// A run while it goes on. Dropping it does not stop it.
#[derive(Clone)]
pub struct Run {
    link: Option<Arc<Link>>,
    done: Arc<Done>,
}

impl Run {
    fn with(&self, work: impl FnOnce(&Link)) {
        if let Some(link) = &self.link {
            work(link);
        }
    }

    /// Holds the next tool call and the next request. What is going on is finished.
    pub fn pause(&self) {
        self.with(Link::pause);
    }
    pub fn go_on(&self) {
        self.with(Link::go_on);
    }
    /// The user works by hand; the AI waits until [`Run::hand_back`], also if it had finished meanwhile.
    pub fn take_over(&self) {
        self.with(Link::take_over);
    }
    pub fn hand_back(&self, note: Option<String>) {
        self.with(|link| link.hand_back(note));
    }
    /// A message of the user, or the answer if the AI asked something.
    pub fn say(&self, text: impl Into<String>) {
        self.with(|link| link.say(text.into()));
    }
    /// The user did in the app what a question in words asked for. `what` is read only if such a question is open, and says
    /// what they did. False if none is open.
    pub fn done_instead(&self, what: impl FnOnce() -> Option<String>) -> bool {
        self.link.as_ref().is_some_and(|link| link.done_instead(what))
    }
    /// Something in the project changed. Whoever waits for that looks again.
    pub fn changed(&self) {
        self.with(Link::changed);
    }
    /// The user agrees to what the AI wants to change, or not. False if it does not wait for that.
    pub fn decide(&self, verdict: Verdict) -> bool {
        self.link.as_ref().is_some_and(|link| link.decide(verdict))
    }
    pub fn stop(&self) {
        self.with(|link| link.stop_with(StopCause::Stopped));
    }
    pub fn set_limits(&self, usd: Option<f64>, tokens: Option<u64>) {
        self.with(|link| link.set_limits(usd, tokens));
    }

    pub fn state(&self) -> AiState {
        match (&self.link, self.ended()) {
            (Some(link), None) => link.state(),
            (_, Some(cause)) => cause.state(),
            (None, None) => AiState::Running,
        }
    }
    pub fn usage(&self) -> Usage {
        self.link.as_ref().map(|l| l.usage()).unwrap_or_default()
    }

    pub fn ended(&self) -> Option<StopCause> {
        self.done.cause.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Waits for the end, at most this long.
    pub fn wait(&self, most: Duration) -> Option<StopCause> {
        let guard = self.done.cause.lock().unwrap_or_else(PoisonError::into_inner);
        let (guard, _) =
            self.done.bell.wait_timeout_while(guard, most, |c| c.is_none()).unwrap_or_else(PoisonError::into_inner);
        guard.clone()
    }
}
