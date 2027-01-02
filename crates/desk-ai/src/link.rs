//! Between a provider and the app: every text, request and tool call of a run passes here.
//!
//! This is where pausing, taking over, questions, limits, news and the transcript are implemented, once for all
//! providers. A provider only translates.

use crate::conductor::{Host, Plan};
use crate::event::{CostBasis, PlanUse, RunEvent};
use crate::secret::Scrubber;
use crate::stop::{Limit, StopCause};
use crate::tools::{
    Call, Cancel, Catalogue, Nature, OnProgress, Png, Progress, ToolOutput, ToolSpec, Verdict, append, plain_name,
};
use crate::transcript::{ImageRef, Line, Record, Speaker};
use desk_core::model::{AiState, Usage, Wish};
use desk_core::text;
use desk_core::text::Text;
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// Tool with which the AI asks the user. Belongs to every run that may ask.
pub const ASK: &str = "ask_user";
/// While a call is held, the waiting side hears from us this often, so that it does not give up.
const SIGN_OF_LIFE: Duration = Duration::from_secs(20);
/// How long a call waits for the answer it belongs to, if the two come on different ways.
const OVERTAKEN: Duration = Duration::from_secs(5);
/// How long a tool may take to notice that it was stopped.
const GRACE: Duration = Duration::from_secs(5);
/// From this part of a limit on the AI is told once that the run will end.
const NEARLY: f64 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hold {
    No,
    Paused,
    TakenOver,
}

/// What the run waits for: words of the user, or their agreement to a command.
struct Question {
    text: String,
    wants: Option<Box<Wish>>,
}

enum Answer {
    Words(String),
    Verdict(Verdict),
    /// Not words: the user did in the app what the question asked for. The text says what they did.
    Done(String),
}

struct Inner {
    hold: Hold,
    /// The user has worked by hand and given the case back, and the model has not heard of it yet.
    handed_back: bool,
    question: Option<Question>,
    answer: Option<Answer>,
    inbox: VecDeque<String>,
    usage: Usage,
    limit_usd: Option<f64>,
    limit_tokens: Option<u64>,
    /// The AI has heard that little is left of the present limit.
    warned: bool,
    /// Why the run is to stop; the first reason counts.
    wanted: Option<StopCause>,
    ended: Option<StopCause>,
    published: Option<AiState>,
    parts: u64,
    /// Tool calls under way.
    running: u32,
    /// Calls that were part of an answer read so far. None: this service does not name them.
    announced: Option<HashSet<String>>,
}

/// A result as every provider passes it on.
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    pub text: String,
    pub images: Vec<Png>,
    pub is_error: bool,
}

pub struct Link {
    host: Host,
    model: String,
    may_ask: bool,
    catalogue: Catalogue,
    scrubber: Scrubber,
    inner: Mutex<Inner>,
    /// Held while a state is made known, so that the app hears of states in their order.
    telling: Mutex<()>,
    me: Weak<Link>,
    bell: watch::Sender<()>,
    stop: CancellationToken,
}

/// Counts a tool call for as long as it exists.
struct UnderWay<'a>(&'a Link);

impl<'a> UnderWay<'a> {
    fn new(link: &'a Link) -> Self {
        link.inner().running += 1;
        Self(link)
    }
}

impl Drop for UnderWay<'_> {
    fn drop(&mut self) {
        self.0.inner().running -= 1;
        self.0.bell.send_replace(());
    }
}

/// A question that is open for as long as this exists, also if whoever waits for the answer goes away.
struct Asked<'a>(&'a Link);

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        {
            let mut inner = self.0.inner();
            inner.question = None;
            inner.answer = None;
        }
        self.0.publish();
    }
}

fn now() -> String {
    jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn ask_spec() -> ToolSpec {
    ToolSpec {
        name: ASK.into(),
        description: "Asks the user a question and waits for the answer. Use it when only a person can decide, for \
                      example about the origin of the sample or a measurement that could be made. Never for what \
                      `case.look` states (formula, solvent, kinds of experiments) or what the app is asking the user itself. \
                      Ask one question at a time, understandable without knowing what you did before, and say what depends \
                      on the answer."
            .into(),
        input: json!({
            "type": "object",
            "properties": { "question": { "type": "string" } },
            "required": ["question"],
            "additionalProperties": false
        }),
        output: None,
        nature: Nature { read_only: true, destructive: false, idempotent: false },
    }
}

/// Whether the answer came from the model that was asked. Services add a date to a name, put the maker before it, or
/// name a default tag; anything else is another model.
pub(crate) fn same_model(asked: &str, got: &str) -> bool {
    let plain = |s: &str| {
        let s = s.rsplit('/').next().unwrap_or(s);
        s.strip_suffix(":latest").unwrap_or(s).to_ascii_lowercase()
    };
    let (asked, got) = (plain(asked), plain(got));
    asked == got
        || got.strip_prefix(&asked).is_some_and(|rest| {
            rest.starts_with(['-', '@'])
                && rest.chars().filter(char::is_ascii_digit).count() >= 6
                && rest.chars().all(|c| c.is_ascii_digit() || c == '-' || c == '@')
        })
}

impl Link {
    pub(crate) fn new(host: Host, plan: &Plan, usage: Usage, scrubber: Scrubber) -> Result<Arc<Self>, StopCause> {
        let mut tools = host.tools.list();
        if plan.may_ask {
            tools.push(ask_spec());
        }
        let catalogue =
            Catalogue::new(tools).map_err(|name| StopCause::Unexpected(format!("the tool {name} exists twice")))?;
        Ok(Arc::new_cyclic(|me| Self {
            host,
            model: plan.model.clone(),
            may_ask: plan.may_ask,
            catalogue,
            scrubber,
            inner: Mutex::new(Inner {
                hold: Hold::No,
                handed_back: false,
                question: None,
                answer: None,
                inbox: VecDeque::new(),
                usage,
                limit_usd: plan.limit_usd,
                limit_tokens: plan.limit_tokens,
                warned: false,
                wanted: None,
                ended: None,
                published: None,
                parts: 0,
                running: 0,
                announced: Some(HashSet::new()),
            }),
            telling: Mutex::new(()),
            me: me.clone(),
            bell: watch::Sender::new(()),
            stop: CancellationToken::new(),
        }))
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, event: RunEvent) {
        (self.host.events)(event);
    }

    pub(crate) fn write(&self, line: Line) {
        if let Ok(json) = serde_json::to_string(&Record { at: now(), line }) {
            (self.host.transcript)(self.scrubber.clean(&json));
        }
    }

    // ---- what the app does ----

    pub(crate) fn pause(&self) {
        self.hold(|h| if h == Hold::No { Hold::Paused } else { h });
    }
    pub(crate) fn go_on(&self) {
        self.hold(|h| if h == Hold::Paused { Hold::No } else { h });
    }
    pub(crate) fn take_over(&self) {
        self.hold(|_| Hold::TakenOver);
    }
    pub(crate) fn hand_back(&self, note: Option<String>) {
        if let Some(note) = note.filter(|n| !n.trim().is_empty()) {
            self.say(note);
        }
        {
            let mut inner = self.inner();
            inner.handed_back |= inner.hold == Hold::TakenOver;
        }
        self.hold(|_| Hold::No);
    }

    fn hold(&self, change: impl FnOnce(Hold) -> Hold) {
        {
            let mut inner = self.inner();
            inner.hold = change(inner.hold);
        }
        self.publish();
        self.bell.send_replace(());
    }

    /// A message of the user. While the AI waits for an answer, it is the answer.
    pub(crate) fn say(&self, text: String) {
        {
            let mut inner = self.inner();
            if inner.question.as_ref().is_some_and(|q| q.wants.is_none()) && inner.answer.is_none() {
                inner.answer = Some(Answer::Words(text));
            } else {
                inner.inbox.push_back(text);
            }
        }
        self.bell.send_replace(());
    }

    /// Instead of answering in words, the user did something in the app. That answers a question in words, which often asks
    /// for exactly such a step; `what` says what they did. An agreement needs a clear yes or no and is never given this way.
    /// False if no question in words is open, and then nothing of `what` is used.
    pub(crate) fn done_instead(&self, what: impl FnOnce() -> Option<String>) -> bool {
        {
            let mut inner = self.inner();
            if inner.question.as_ref().is_none_or(|q| q.wants.is_some()) || inner.answer.is_some() {
                return false;
            }
            // Under the lock, so that nothing else takes the question in between; the caller reads no state of the app here.
            let Some(what) = what() else { return false };
            inner.answer = Some(Answer::Done(what));
        }
        self.bell.send_replace(());
        true
    }

    /// Something in the project changed: an answer to a question of the app may be in it.
    pub(crate) fn changed(&self) {
        self.bell.send_replace(());
    }

    /// The user agrees to what the AI wants to change, or not. False if it does not want anything.
    pub(crate) fn decide(&self, verdict: Verdict) -> bool {
        {
            let mut inner = self.inner();
            if inner.question.as_ref().is_none_or(|q| q.wants.is_none()) || inner.answer.is_some() {
                return false;
            }
            inner.answer = Some(Answer::Verdict(verdict));
        }
        self.bell.send_replace(());
        true
    }

    pub(crate) fn set_limits(&self, usd: Option<f64>, tokens: Option<u64>) {
        let mut inner = self.inner();
        inner.limit_usd = usd;
        inner.limit_tokens = tokens;
        inner.warned = false;
    }

    /// Ends the run for this reason, unless it is already ending for another.
    pub fn stop_with(&self, cause: StopCause) {
        self.inner().wanted.get_or_insert(cause);
        self.stop.cancel();
        self.bell.send_replace(());
    }

    /// Stops whatever is still going on, without giving a reason.
    pub(crate) fn halt(&self) {
        self.stop.cancel();
        self.bell.send_replace(());
    }

    /// Waits until no tool is at work any more, so that nothing happens after the end of a run. Tools that do not notice
    /// that they were stopped are left behind after a while.
    pub(crate) async fn quiet(&self) {
        let mut bell = self.bell.subscribe();
        let all_done = async {
            while self.inner().running > 0 {
                let _ = bell.changed().await;
            }
        };
        let _ = tokio::time::timeout(GRACE * 2, all_done).await;
    }

    /// Settles the end of the run. Whatever the provider says, the reason we stopped it for goes first.
    pub(crate) fn end(&self, cause: StopCause) -> StopCause {
        let cause = {
            let mut inner = self.inner();
            let cause = inner.wanted.clone().unwrap_or(cause);
            inner.ended.get_or_insert(cause).clone()
        };
        self.stop.cancel();
        self.publish();
        self.bell.send_replace(());
        cause
    }

    pub(crate) fn state(&self) -> AiState {
        let inner = self.inner();
        match (&inner.ended, inner.hold, &inner.question) {
            (Some(cause), ..) => cause.state(),
            (None, Hold::TakenOver, _) => AiState::TakenOver,
            (None, Hold::Paused, _) => AiState::Paused,
            (None, Hold::No, Some(q)) => AiState::Asking { question: q.text.clone(), wants: q.wants.clone() },
            (None, Hold::No, None) => AiState::Running,
        }
    }

    pub(crate) fn usage(&self) -> Usage {
        self.inner().usage.clone()
    }

    pub(crate) fn publish(&self) {
        let _one_at_a_time = self.telling.lock().unwrap_or_else(PoisonError::into_inner);
        let state = self.state();
        {
            let mut inner = self.inner();
            if inner.published.as_ref() == Some(&state) {
                return;
            }
            inner.published = Some(state.clone());
        }
        self.write(Line::State { state: state.clone() });
        self.tell(RunEvent::State { state });
    }

    // ---- what a provider asks ----

    pub(crate) fn catalogue(&self) -> &Catalogue {
        &self.catalogue
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.is_cancelled()
    }

    /// Resolves when the run is to stop. Providers wait for this beside everything else.
    pub async fn stopped(&self) {
        self.stop.cancelled().await;
    }

    /// Runs a piece of work until it is done or the run is to stop.
    pub async fn unless_stopped<T>(&self, work: impl Future<Output = Result<T, StopCause>>) -> Result<T, StopCause> {
        tokio::select! {
            biased;
            () = self.stopped() => Err(StopCause::Stopped),
            done = work => done,
        }
    }

    /// Waits until `ready` gives something or the run is to stop. `idle` is called from time to time meanwhile.
    async fn wait_for<T>(&self, mut idle: impl FnMut(), mut ready: impl FnMut(&mut Inner) -> Option<T>) -> Option<T> {
        let mut bell = self.bell.subscribe();
        loop {
            if self.is_stopped() {
                return None;
            }
            if let Some(found) = ready(&mut self.inner()) {
                return Some(found);
            }
            tokio::select! {
                _ = bell.changed() => {}
                () = self.stopped() => {}
                () = tokio::time::sleep(SIGN_OF_LIFE) => idle(),
            }
        }
    }

    /// Said once for each limit: a run that ends at it without a word has shown nothing, however far it was.
    fn nearly_over(&self) -> Option<String> {
        let mut inner = self.inner();
        let cost = inner.limit_usd.zip(inner.usage.cost_usd).map(|(most, used)| used / most);
        // Counts of tokens are far below what a float holds exactly.
        #[allow(clippy::cast_precision_loss)]
        let tokens = inner.limit_tokens.map(|most| inner.usage.counted() as f64 / most as f64);
        let part = cost.into_iter().chain(tokens).fold(0.0, f64::max);
        if inner.warned || part < NEARLY || part >= 1.0 {
            return None;
        }
        inner.warned = true;
        Some(format!(
            "[Limit] {:.0} % of what the user allows for this run is used; at 100 % it ends at once. Begin nothing large any more. \
             Declare what you know now, with what is open, also if it is undecided.",
            part * 100.0
        ))
    }

    fn over_limit(&self) -> Option<Limit> {
        let inner = self.inner();
        let cost = inner.limit_usd.is_some_and(|most| inner.usage.cost_usd.is_some_and(|c| c >= most));
        let tokens = inner.limit_tokens.is_some_and(|most| inner.usage.counted() >= most);
        cost.then_some(Limit::Cost).or(tokens.then_some(Limit::Tokens))
    }

    /// Before each request to a service: waits while paused, then checks the limits against what is used and what the
    /// request will cost at least. Returns the dollars left for the answer, which may be less than nothing.
    pub async fn before_request(&self, expected_usd: Option<f64>) -> Result<Option<f64>, StopCause> {
        if self.wait_for(|| {}, |inner| (inner.hold == Hold::No).then_some(())).await.is_none() {
            return Err(StopCause::Stopped);
        }
        let left = {
            let inner = self.inner();
            inner.limit_usd.map(|most| most - inner.usage.cost_usd.unwrap_or(0.0) - expected_usd.unwrap_or(0.0))
        };
        match self.over_limit() {
            Some(limit) => {
                self.stop_with(StopCause::Limit(limit));
                Err(StopCause::Limit(limit))
            }
            None => Ok(left),
        }
    }

    /// A call was read in an answer.
    pub fn announce(&self, call: &str) {
        if let Some(all) = &mut self.inner().announced {
            all.insert(call.to_owned());
        }
        self.bell.send_replace(());
    }

    /// Waits until the answer that contains a call was read, for providers where the call may be faster. Before that it is
    /// not known which model speaks and what it has read.
    pub(crate) async fn until_announced(&self, call: &str) {
        let known =
            self.wait_for(|| {}, |inner| inner.announced.as_ref().is_none_or(|all| all.contains(call)).then_some(()));
        if tokio::time::timeout(OVERTAKEN, known).await.is_err() {
            // The program names its calls in another way than before. Better without order than without tools.
            self.inner().announced = None;
        }
    }

    /// Carries out a tool call: waits while paused, checks the limits, writes it down, adds the news.
    pub async fn call(
        &self,
        id: &str,
        tool: &str,
        input: Result<Value, String>,
        cancel: Cancel,
        on_progress: Option<OnProgress>,
    ) -> Rendered {
        let _under_way = UnderWay::new(self);
        let shown = input.clone().unwrap_or_else(Value::String);
        self.write(Line::Call { call: id.to_owned(), tool: tool.to_owned(), input: shown.clone() });
        self.tell(RunEvent::Call { call: id.to_owned(), tool: tool.to_owned(), input: shown });
        let output = self.carry_out(id, tool, input, cancel, on_progress).await.within_limits();
        // The model goes on anyway and hears of the changes with this result.
        self.inner().handed_back = false;
        let mut text = output.full_text();
        if !self.is_stopped()
            && let Some(news) = (self.host.news)()
        {
            append(&mut text, &format!("[Changed by the user since your last call]\n{news}"));
        }
        if let Some(words) = self.nearly_over() {
            append(&mut text, &words);
        }
        self.write(Line::Result {
            call: id.to_owned(),
            text: text.clone(),
            images: output.images.iter().map(ImageRef::from).collect(),
            is_error: output.is_error,
        });
        self.tell(RunEvent::CallEnded { call: id.to_owned(), is_error: output.is_error });
        Rendered { text, images: output.images, is_error: output.is_error }
    }

    async fn carry_out(
        &self,
        id: &str,
        tool: &str,
        input: Result<Value, String>,
        cancel: Cancel,
        on_progress: Option<OnProgress>,
    ) -> ToolOutput {
        const STOPPED: &str = "The run was stopped before this was done.";
        let alive = || {
            if let Some(tell) = &on_progress {
                tell(Progress { done: 0.0, total: None, text: "waiting for the user".into() });
            }
        };
        let released = tokio::select! {
            () = cancel.0.cancelled() => None,
            r = self.wait_for(alive, |inner| (inner.hold == Hold::No).then_some(())) => r,
        };
        if released.is_none() {
            return ToolOutput::error(STOPPED);
        }
        if let Some(limit) = self.over_limit() {
            self.stop_with(StopCause::Limit(limit));
            return ToolOutput::error("The limit set by the user is reached. The run ends here.");
        }
        let input = match input {
            Ok(input @ Value::Object(_)) => input,
            Ok(Value::Null) => json!({}),
            Ok(_) => return ToolOutput::error("The input has to be a JSON object."),
            Err(e) => return ToolOutput::error(format!("The input is not valid JSON ({e}). Please repeat the call.")),
        };
        let Some(name) = self.catalogue.original(tool).map(str::to_owned) else {
            let asked = plain_name(tool);
            let tools = self.host.tools.clone();
            let own = tokio::task::spawn_blocking(move || tools.unknown(&asked)).await;
            if let Ok(Some(answer)) = own {
                return answer;
            }
            let names = self.catalogue.names().join(", ");
            return ToolOutput::error(format!("There is no tool “{tool}”. Available: {names}."));
        };
        if name == ASK {
            return self.ask(&input, &cancel, alive).await;
        }
        let stop = self.stop.clone();
        let both = cancel.clone();
        let watcher = tokio::spawn(async move {
            tokio::select! {
                () = stop.cancelled() => both.cancel(),
                () = both.0.cancelled() => {}
            }
        });
        let events = self.host.events.clone();
        let (me, here, given_up) = (self.me.clone(), tokio::runtime::Handle::current(), cancel.clone());
        let alive_too = on_progress.clone();
        let call = Call {
            id: id.to_owned(),
            cancel: cancel.clone(),
            on_progress: {
                let id = id.to_owned();
                Arc::new(move |p: Progress| {
                    if let Some(tell) = &on_progress {
                        tell(p.clone());
                    }
                    events(RunEvent::progress(&id, p));
                })
            },
            on_wish: Arc::new(move |wish| {
                let link = me.upgrade().filter(|l| l.may_ask)?;
                let alive = || {
                    if let Some(tell) = &alive_too {
                        tell(Progress { done: 0.0, total: None, text: "waiting for the user".into() });
                    }
                };
                // Tools run on a thread of their own, where waiting is allowed.
                here.block_on(link.agreement(wish, &given_up, alive))
            }),
        };
        let tools = self.host.tools.clone();
        let mut work = tokio::task::spawn_blocking(move || tools.call(&name, input, &call));
        let done = tokio::select! {
            done = &mut work => Some(done),
            () = async { cancel.0.cancelled().await; tokio::time::sleep(GRACE).await } => None,
        };
        watcher.abort();
        match done {
            Some(Ok(output)) => output,
            Some(Err(_)) => ToolOutput::error("This tool failed because of a mistake in the app. Try another way."),
            None => ToolOutput::error(STOPPED),
        }
    }

    /// Waits while the app itself asks the user something: two questions are never open at once. True if it did wait.
    async fn until_the_app_has_its_answer(&self, cancel: &Cancel, mut alive: impl FnMut()) -> bool {
        let mut bell = self.bell.subscribe();
        let mut waited = false;
        // Not under the lock: the app looks into the project to answer.
        while !self.is_stopped() && !cancel.0.is_cancelled() && (self.host.asking)() {
            waited = true;
            tokio::select! {
                _ = bell.changed() => {}
                () = self.stopped() => {}
                () = cancel.0.cancelled() => {}
                () = tokio::time::sleep(SIGN_OF_LIFE) => alive(),
            }
        }
        waited
    }

    /// Puts a question to the user and waits for the answer. None if there is no answer to come.
    async fn question(&self, question: Question, cancel: &Cancel, alive: impl FnMut()) -> Option<Answer> {
        let _open = {
            let mut inner = self.inner();
            inner.answer = None;
            inner.question = Some(question);
            Asked(self)
        };
        self.publish();
        tokio::select! {
            () = cancel.0.cancelled() => None,
            answer = self.wait_for(alive, |inner| inner.answer.take()) => answer,
        }
    }

    async fn ask(&self, input: &Value, cancel: &Cancel, mut alive: impl FnMut()) -> ToolOutput {
        let Some(text) = input.get("question").and_then(Value::as_str).map(str::trim).filter(|q| !q.is_empty()) else {
            return ToolOutput::error("`question` is missing.");
        };
        if self.inner().question.is_some() {
            return ToolOutput::error("Another question is still open. Ask one at a time.");
        }
        let waited = self.until_the_app_has_its_answer(cancel, &mut alive).await;
        if self.is_stopped() || cancel.0.is_cancelled() {
            // It was never put, so the record does not claim it.
            return ToolOutput::error("The run was stopped before the question was put.");
        }
        if waited {
            // Often it was the same question.
            return ToolOutput::text(
                "Your question was not put: the app was asking the user something itself, and they have answered that now. Look at \
                 the case again, and ask only if you still need to.",
            );
        }
        self.write(Line::Question { text: text.to_owned(), wish: None });
        match self.question(Question { text: text.to_owned(), wants: None }, cancel, alive).await {
            Some(Answer::Words(answer)) => {
                self.write(Line::Answer { text: answer.clone() });
                ToolOutput::text(format!("The user answers: {answer}"))
            }
            Some(Answer::Done(what)) => {
                self.write(Line::Answer { text: format!("Did it in the app: {what}") });
                ToolOutput::text(format!(
                    "The user did not answer in words. Instead they did this in the app:\n{what}\nLook at the case again. \
                     If this answers your question, go on; if not, ask once more."
                ))
            }
            _ => ToolOutput::error("The run was stopped before the user answered."),
        }
    }

    /// Asks the user to agree to a command that changes what a person decided.
    async fn agreement(&self, wish: Wish, cancel: &Cancel, mut alive: impl FnMut()) -> Option<Verdict> {
        if self.inner().question.is_some() {
            return None;
        }
        self.until_the_app_has_its_answer(cancel, &mut alive).await;
        let text = wish.text.en.clone();
        let wish = Box::new(wish);
        self.write(Line::Question { text: text.clone(), wish: Some(wish.clone()) });
        let question = Question { text, wants: Some(wish) };
        let Some(Answer::Verdict(verdict)) = self.question(question, cancel, alive).await else { return None };
        self.write(Line::Answer {
            text: match &verdict {
                Verdict::Agreed => "agreed".into(),
                Verdict::Declined(None) => "declined".into(),
                Verdict::Declined(Some(remark)) => format!("declined: {remark}"),
            },
        });
        Some(verdict)
    }

    /// Messages of the user that have not been passed on yet, for providers that put them into the next request.
    pub fn messages(&self) -> Option<String> {
        let all: Vec<String> = self.inner().inbox.drain(..).collect();
        (!all.is_empty()).then(|| {
            for text in &all {
                self.delivered(text);
            }
            all.join("\n\n")
        })
    }

    /// The next message of the user, as soon as there is one; for providers that can take it at any time.
    pub async fn next_message(&self) -> String {
        match self.wait_for(|| {}, |inner| inner.inbox.pop_front()).await {
            Some(text) => {
                self.delivered(&text);
                text
            }
            // The run is stopping; the provider notices that elsewhere.
            None => std::future::pending().await,
        }
    }

    fn delivered(&self, text: &str) {
        self.write(Line::Said { by: Speaker::User, text: text.to_owned() });
        self.tell(RunEvent::Delivered { text: text.to_owned() });
    }

    /// The model has ended its turn. Gives the text for another turn if the user wants one, or nothing if the run is
    /// over. While the user works by hand, this waits.
    pub(crate) async fn after_turn(&self) -> Option<String> {
        self.wait_for(|| {}, |inner| (inner.hold != Hold::TakenOver).then_some(())).await?;
        // Also if this happened while the model was still speaking.
        let by_hand = std::mem::take(&mut self.inner().handed_back);
        let said = self.messages();
        if !by_hand && said.is_none() {
            return None;
        }
        let mut text = String::new();
        if by_hand {
            append(&mut text, "The user worked on the project and hands it back to you. Please go on.");
        }
        if let Some(news) = (self.host.news)() {
            append(&mut text, &format!("[Changed by the user since your last call]\n{news}"));
        }
        if !text.is_empty() {
            self.write(Line::Said { by: Speaker::App, text: text.clone() });
        }
        if let Some(said) = said {
            append(&mut text, &said);
        }
        Some(text)
    }

    /// The first text of a run or of its continuation, with what changed meanwhile.
    pub(crate) fn opening(&self, message: String, by: Speaker) -> String {
        let mut text = message;
        if let Some(news) = (self.host.news)() {
            append(&mut text, &format!("[Changed by the user since your last call]\n{news}"));
        }
        self.write(Line::Said { by, text: text.clone() });
        text
    }

    /// The model begins a new answer. Providers call this when everything given to them so far has reached the model.
    pub fn turn_begins(&self) {
        (self.host.turn)();
    }

    /// Checks the name in an answer. Another model ends the run.
    pub fn check_model(&self, got: &str) -> Result<(), StopCause> {
        if same_model(&self.model, got) {
            return Ok(());
        }
        let cause = StopCause::OtherModel { asked: self.model.clone(), got: got.to_owned() };
        self.stop_with(cause.clone());
        Err(cause)
    }

    /// A number for the next text or thought.
    pub fn next_part(&self) -> u64 {
        let mut inner = self.inner();
        inner.parts += 1;
        inner.parts
    }
    pub fn text(&self, part: u64, more: &str) {
        if !more.is_empty() {
            self.tell(RunEvent::Text { part, more: more.to_owned() });
        }
    }
    pub fn thought(&self, part: u64, more: &str) {
        if !more.is_empty() {
            self.tell(RunEvent::Thought { part, more: more.to_owned() });
        }
    }
    pub fn withdraw(&self, part: u64) {
        self.tell(RunEvent::Withdrawn { part });
    }
    /// A text is complete.
    pub fn text_done(&self, text: &str) {
        if !text.trim().is_empty() {
            self.write(Line::Text { text: text.to_owned() });
        }
    }
    pub fn thought_done(&self, text: &str) {
        if !text.trim().is_empty() {
            self.write(Line::Thought { text: text.to_owned() });
        }
    }

    pub fn set_basis(&self, basis: CostBasis) {
        self.inner().usage.basis = basis;
    }

    /// One more request was answered. Once the cost of one request is unknown, so is the sum.
    pub fn used(&self, tokens: &crate::prices::Tokens, cost: Option<f64>) {
        self.change_usage(|usage| {
            let first = usage.requests == 0;
            usage.input_tokens += tokens.input;
            usage.output_tokens += tokens.output;
            usage.cache_read_tokens += tokens.cache_read;
            usage.cache_write_tokens += tokens.cache_write_5m + tokens.cache_write_1h;
            usage.requests += 1;
            usage.cost_usd = match (usage.cost_usd, cost) {
                (Some(sum), Some(cost)) => Some(sum + cost),
                (None, Some(cost)) if first => Some(cost),
                _ => None,
            };
        });
    }

    pub(crate) fn change_usage(&self, change: impl FnOnce(&mut Usage)) {
        let usage = {
            let mut inner = self.inner();
            change(&mut inner.usage);
            inner.usage.clone()
        };
        self.write(Line::Usage { usage: usage.clone() });
        self.tell(RunEvent::Usage { usage });
    }

    pub fn plan(&self, plan: PlanUse) {
        self.tell(RunEvent::Plan { plan });
    }

    pub fn retrying(&self, attempt: u32, of: u32, wait: Duration, why: Text) {
        self.write(Line::Retry { attempt, why: why.en.clone() });
        let wait_ms = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
        self.tell(RunEvent::Retrying { attempt, of, wait_ms, why });
    }

    pub fn notice(&self, text: Text) {
        self.write(Line::Notice { text: text.en.clone() });
        self.tell(RunEvent::Notice { text });
    }

    /// Text of a service, cleaned of keys, short enough to show.
    pub fn foreign(&self, text: &str) -> String {
        self.scrubber.clean(&text.chars().take(500).collect::<String>())
    }

    pub fn foreign_notice(&self, text: &str) {
        let said = self.foreign(text);
        self.notice(text!("The service says: {}", "Der Dienst meldet: {}"; said));
    }
}

#[cfg(test)]
mod tests {
    use super::same_model;

    #[test]
    fn dated_names_are_the_same_model_and_others_are_not() {
        for (asked, got) in [
            ("claude-opus-5-6", "claude-opus-5-6"),
            ("claude-haiku-4-5", "claude-haiku-4-5-20251001"),
            ("claude-opus-4-5", "claude-opus-4-5@20251101"),
            ("gpt-5.6-terra", "gpt-5.6-terra-2026-08-07"),
            ("anthropic/claude-opus-5-6", "claude-opus-5-6"),
            ("qwen3-vl", "qwen3-vl:latest"),
        ] {
            assert!(same_model(asked, got), "{asked} {got}");
        }
        for (asked, got) in [
            ("claude-opus-5-6", "claude-opus-5"),
            ("claude-opus-5", "claude-opus-5-6"),
            ("gpt-5.6-terra", "gpt-5.6-terra-mini"),
            ("qwen3-vl:8b", "qwen3-vl:2b"),
            ("claude-opus-5-6", ""),
        ] {
            assert!(!same_model(asked, got), "{asked} {got}");
        }
    }
}
