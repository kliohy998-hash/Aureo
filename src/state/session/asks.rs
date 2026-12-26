//! Everything in the app that waits for a yes: a command in a chat, a step of Swift, a question of
//! Flora. One list for all of them, shown as cards in the corner of the app, and as notifications
//! while the app is not in front. Whichever is answered first counts, and the others go.

use std::future::Future;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::json;
use tokio::sync::{oneshot, watch};

use crate::agent::run::{stamp, Decision};
use crate::config::care_strings as text;
use crate::pilot::hands::{Hands as _, Phone};
use crate::pilot::Question;

/// Who asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    Aureo,
    Swift,
    Flora,
}

impl Who {
    pub fn name(self) -> &'static str {
        match self {
            Self::Aureo => text::ASKS_AUREO,
            Self::Swift => text::ASKS_SWIFT,
            Self::Flora => text::ASKS_FLORA,
        }
    }
}

/// What answers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Allow or Cancel. `always` says what allowing for good means, where that can be done.
    Leave { always: Option<&'static str> },
    /// Whether to open something that is ready.
    Offer,
    /// Words, or one of several answers, which are given on its own page.
    Words,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    /// Never the same twice, so a late tap cannot answer the next question.
    pub id: u64,
    pub who: Who,
    pub kind: Kind,
    /// Its page, as notifications name it.
    pub go: String,
    pub title: String,
    /// The command, file or tool it is about.
    pub what: String,
    /// `what` is a command.
    pub command: bool,
    /// The change as diff lines, or the details of a tool.
    pub more: String,
    pub added: usize,
    pub removed: usize,
    /// What is good to know before saying yes.
    pub hint: String,
}

impl Ask {
    pub fn new(who: Who, kind: Kind, go: &str, title: &str, what: &str) -> Self {
        Self {
            id: stamp(),
            who,
            kind,
            go: go.to_string(),
            title: title.to_string(),
            what: what.to_string(),
            command: false,
            more: String::new(),
            added: 0,
            removed: 0,
            hint: String::new(),
        }
    }
}

struct Open {
    ask: Ask,
    answer: Option<oneshot::Sender<Decision>>,
}

static OPEN: Mutex<Vec<Open>> = Mutex::new(Vec::new());
static NEWS: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::channel(0).0);

fn open() -> MutexGuard<'static, Vec<Open>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Tells when the list has changed.
pub fn news() -> watch::Receiver<u64> {
    NEWS.subscribe()
}

/// What waits, oldest first.
pub fn list() -> Vec<Ask> {
    open().iter().map(|o| o.ask.clone()).collect()
}

/// Lets the app and the phone know.
fn changed() {
    NEWS.send_modify(|n| *n += 1);
    if !cfg!(target_os = "android") {
        return;
    }
    // The phone may take a moment, and the one who asks may be the screen itself.
    std::thread::spawn(|| {
        // One after the other, and each with the newest list, so that none comes back.
        static TURN: Mutex<()> = Mutex::new(());
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let all: Vec<_> = list()
            .into_iter()
            .filter(|a| a.kind != Kind::Words)
            .map(|a| {
                json!({
                    "id": a.id.to_string(),
                    "go": a.go,
                    "title": format!("{}: {}", a.who.name(), a.title),
                    "text": a.what,
                    "always": matches!(a.kind, Kind::Leave { always: Some(_) }),
                    "offer": a.kind == Kind::Offer,
                })
            })
            .collect();
        let _ = Phone.call("asks", json!({ "list": all }));
    });
}

/// Takes away what an earlier run of the app left on the phone.
pub fn begin() {
    changed();
}

/// Keeps a question in the list. It goes when this is dropped, also when the work behind it is
/// stopped in the middle.
pub struct Held(u64);

impl Drop for Held {
    fn drop(&mut self) {
        let before = open().len();
        open().retain(|o| o.ask.id != self.0);
        if open().len() != before {
            changed();
        }
    }
}

fn add(ask: Ask, answer: Option<oneshot::Sender<Decision>>) -> Held {
    let held = Held(ask.id);
    open().push(Open { ask, answer });
    changed();
    held
}

/// Shows a question that is answered on its own page.
pub fn show(ask: Ask) -> Held {
    add(ask, None)
}

/// Puts a question, at once, and waits for the answer. Nothing but a clear yes is one.
pub fn ask(ask: Ask) -> impl Future<Output = Decision> {
    let (tx, rx) = oneshot::channel();
    let held = add(ask, Some(tx));
    async move {
        let _held = held;
        rx.await.unwrap_or(Decision::Reject)
    }
}

/// Answers one question. `false` when it is not open any more.
pub fn decide(id: u64, decision: Decision) -> bool {
    let found = {
        let mut all = open();
        let at = all.iter().position(|o| o.ask.id == id);
        at.map(|at| all.remove(at))
    };
    let Some(o) = found else { return false };
    if o.ask.who == Who::Flora {
        *flora_told() = Some((o.ask.title.clone(), Instant::now()));
        let (title, yes) = (o.ask.title.clone(), decision != Decision::Reject);
        // It may speak and hide the pill, which is nothing for the thread of the screen.
        std::thread::spawn(move || crate::pilot::answer_to(&title, yes));
    } else if let Some(tx) = o.answer {
        let _ = tx.send(decision);
    }
    changed();
    true
}

/// Answers all that this page asks, for someone who answered in another way.
pub fn decide_at(go: &str, decision: Decision) {
    let ids: Vec<u64> = open()
        .iter()
        .filter(|o| o.ask.go == go && o.answer.is_some())
        .map(|o| o.ask.id)
        .collect();
    for id in ids {
        decide(id, decision);
    }
}

/// How long the same question of Flora is not shown again: she needs a moment to take the answer.
const TAKES: Duration = Duration::from_millis(1_500);

fn flora_told() -> MutexGuard<'static, Option<(String, Instant)>> {
    static TOLD: Mutex<Option<(String, Instant)>> = Mutex::new(None);
    TOLD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Flora's question as it stands now, if there is one. One that Swift asks through her is there
/// already.
pub fn flora(question: Option<&Question>) {
    let question = question.filter(|q| !q.work);
    let answered = flora_told()
        .as_ref()
        .filter(|t| t.1.elapsed() < TAKES)
        .map(|t| t.0.clone());
    let question = question.filter(|q| answered.as_ref() != Some(&q.text));
    let differs = {
        let mut all = open();
        let now = all.iter().find(|o| o.ask.who == Who::Flora);
        let same = now.map(|o| o.ask.title.as_str()) == question.map(|q| q.text.as_str());
        if !same {
            all.retain(|o| o.ask.who != Who::Flora);
            if let Some(q) = question {
                let kind = match (q.confirm, q.offer) {
                    (false, _) => Kind::Words,
                    (_, true) => Kind::Offer,
                    _ => Kind::Leave { always: None },
                };
                let ask = Ask::new(Who::Flora, kind, "pilot", &q.text, "");
                all.push(Open { ask, answer: None });
            }
        }
        !same
    };
    if differs {
        changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(go: &str) -> Ask {
        let kind = Kind::Leave {
            always: Some("for good"),
        };
        Ask::new(Who::Swift, kind, go, "Run this command?", "make")
    }

    fn mine(go: &str) -> Vec<Ask> {
        list().into_iter().filter(|a| a.go == go).collect()
    }

    #[tokio::test]
    async fn each_question_gets_its_own_answer() {
        let (one, two) = (command("asks-a"), command("asks-a"));
        let (a, b) = (one.id, two.id);
        let first = tokio::spawn(ask(one));
        let second = tokio::spawn(ask(two));
        while mine("asks-a").len() < 2 {
            tokio::task::yield_now().await;
        }
        assert!(decide(b, Decision::Allow));
        assert_eq!(second.await.expect("second"), Decision::Allow);
        assert_eq!(mine("asks-a").len(), 1, "the other still waits");
        // The same button once more, as on a notification that was late.
        assert!(!decide(b, Decision::Allow));
        decide_at("asks-b", Decision::Allow);
        assert_eq!(mine("asks-a")[0].id, a);
        decide_at("asks-a", Decision::Reject);
        assert_eq!(first.await.expect("first"), Decision::Reject);
        assert!(mine("asks-a").is_empty());
    }

    #[tokio::test]
    async fn what_is_stopped_asks_no_more() {
        let id = {
            let one = command("asks-c");
            let id = one.id;
            let work = ask(one);
            let soon = tokio::time::timeout(Duration::from_millis(20), work).await;
            assert!(soon.is_err());
            id
        };
        assert!(mine("asks-c").is_empty() && !decide(id, Decision::Allow));
    }

    #[test]
    fn flora_asks_once_and_not_for_swift() {
        let q = |text: &str, work| Question {
            text: text.into(),
            confirm: true,
            work,
            ..Question::default()
        };
        let hers = || {
            let all = list().into_iter().filter(|a| a.who == Who::Flora);
            all.map(|a| (a.id, a.title)).collect::<Vec<_>>()
        };
        flora(Some(&q("Send it?", false)));
        let first = hers();
        flora(Some(&q("Send it?", false)));
        assert_eq!((hers(), first.len()), (first.clone(), 1));
        assert!(decide(first[0].0, Decision::Allow));
        // She has not taken the answer yet.
        flora(Some(&q("Send it?", false)));
        assert!(hers().is_empty());
        flora(Some(&q("Call Ravi?", false)));
        assert_eq!(hers()[0].1, "Call Ravi?");
        flora(Some(&q("Swift wants to run make", true)));
        assert!(hers().is_empty());
        flora(None);
    }
}
