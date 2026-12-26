//! Where a run stops for something only the person or the screen can give.

use std::time::Duration;

use tokio::sync::oneshot;

use super::{lock, stamp, Approval, Asked, Decision, Run, Trial, Verdict};
use crate::agent::protocol::ask::Question;
use crate::config::code_strings as text;
use crate::state::session::asks::{self, Ask, Kind, Who};

/// A screen that has not looked for this long is not there.
const AWAY: Duration = Duration::from_secs(2);
/// Longest one page is tried.
const TRY_LIMIT: Duration = Duration::from_secs(25);

/// How a question was answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Said(String),
    /// The person leaves the choice to the model.
    Skipped,
    Stopped,
}

/// The card that asks for leave.
fn card(go: &str, a: &Approval) -> Ask {
    let title = match a.op {
        "run" if !a.preview.is_empty() => a.preview.as_str(),
        "run" => text::ASK_RUN,
        "mcp" => text::ASK_MCP,
        "write" | "append" => text::ASK_WRITE,
        "delete" => text::ASK_DELETE,
        "move" => text::ASK_MOVE,
        "mkdir" => text::ASK_MKDIR,
        _ => text::ASK_EDIT,
    };
    let runs = a.op == "run";
    let always = match a.op {
        "run" | "mcp" => text::ALWAYS_THIS,
        _ => text::AUTO_HINT,
    };
    Ask {
        command: runs,
        more: if runs {
            String::new()
        } else {
            a.preview.clone()
        },
        added: a.added,
        removed: a.removed,
        hint: if runs {
            text::ASK_RUN_HINT.to_string()
        } else {
            String::new()
        },
        ..Ask::new(
            Who::Swift,
            Kind::Leave {
                always: Some(always),
            },
            go,
            title,
            &a.path,
        )
    }
}

impl Run {
    /// Tells a person who is elsewhere that the work waits for them.
    fn call(&self, title: &str, words: &str) {
        crate::platform::notify_done(title, words, &self.go);
        // The running notice says it too, for someone who leaves while it is open.
        crate::platform::reply_retitled(title, &self.go);
    }

    /// The running notice says again that the agent works.
    pub fn goes_on(&self) {
        crate::platform::reply_retitled(text::RUNNING_TITLE, &self.go);
    }

    /// Shows a change and waits for the decision. Stopping counts as rejecting.
    pub async fn ask(&self, approval: Approval) -> Decision {
        // Before anyone can see that it waits, so that no answer comes too early.
        let said = asks::ask(card(&self.go, &approval));
        self.update(|l| l.pending = Some(approval));
        // The running notice says it too, for someone who leaves while it is open.
        crate::platform::reply_retitled(text::NOTIFY_APPROVAL, &self.go);
        let decision = tokio::select! {
            d = said => d,
            () = self.stop_requested() => Decision::Reject,
        };
        self.update(|l| l.pending = None);
        self.goes_on();
        decision
    }

    /// Puts a question to the person and waits.
    pub async fn inquire(&self, question: Question) -> Answer {
        if self.is_stopped() {
            return Answer::Stopped;
        }
        let (tx, rx) = oneshot::channel();
        let words = question.question.clone();
        // Both at once, so a message that arrives now either answers it or waits its turn.
        self.update(|l| {
            *lock(&self.reply) = Some(tx);
            l.question = Some(Asked {
                number: stamp(),
                question,
            });
        });
        let _shown = asks::show(Ask::new(Who::Swift, Kind::Words, &self.go, &words, ""));
        self.call(text::NOTIFY_QUESTION, &words);
        let answer = tokio::select! {
            said = rx => match said {
                Ok(Some(words)) => Answer::Said(words),
                Ok(None) => Answer::Skipped,
                Err(_) => Answer::Stopped,
            },
            () = self.stop_requested() => Answer::Stopped,
        };
        self.update(|l| {
            lock(&self.reply).take();
            l.question = None;
        });
        self.goes_on();
        answer
    }

    /// Has the screen try a page. `None` when no screen shows the conversation, or it was
    /// stopped.
    pub async fn try_page(&self, page: &str) -> Option<Verdict> {
        if lock(&self.seen).is_none_or(|t| t.elapsed() > AWAY) {
            return None;
        }
        let (tx, rx) = oneshot::channel();
        *lock(&self.verdict) = Some(tx);
        self.update(|l| {
            l.status = text::TESTING.to_string();
            l.trial = Some(Trial {
                page: page.to_string(),
                number: stamp(),
            });
        });
        let verdict = tokio::select! {
            v = rx => v.ok(),
            () = tokio::time::sleep(TRY_LIMIT) => None,
            () = self.stop_requested() => None,
        };
        self.update(|l| l.trial = None);
        verdict
    }
}
