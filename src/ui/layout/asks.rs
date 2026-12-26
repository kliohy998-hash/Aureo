//! The cards in the corner that ask for leave, on every page of the app.

use std::time::{Duration, Instant};

use dioxus::prelude::*;

use crate::agent::run::Decision;
use crate::config::{care_strings as text, pilot_strings};
use crate::state::session::asks::{self, Ask, Kind, Who};
use crate::state::session::{Nav, Page, Target};
use crate::state::Ctx;
use crate::storage::repos::code;
use crate::ui::code::session::entry::{Counts, DiffView, PathName};
use crate::ui::code::session::steps::Typed;
use crate::ui::components::icon::{Glyph, Icon};
use crate::ui::components::logo::{Area, Sign};

/// A press this soon after the cards moved was meant for what stood there before.
const SETTLES: Duration = Duration::from_millis(400);

/// The page that is open, as an ask names it.
fn here(ctx: &Ctx, page: Nav, current: Signal<Option<String>>) -> Option<Target> {
    match page.get() {
        Page::Chat => current().map(Target::Chat),
        Page::Code => {
            let id = (page.project)()?;
            let session = code::get(&ctx.db, &ctx.owner_id, &id)?.session;
            Some(Target::Code(id, Some(session)))
        }
        Page::Pilot => Some(Target::Pilot),
        _ => None,
    }
}

/// Whether the open page shows the question itself. Only those that take words are shown there.
fn on_page(ask: &Ask, here: Option<&Target>, hers: bool) -> bool {
    ask.kind == Kind::Words
        && (here.is_some_and(|h| h.to_string() == ask.go)
            // Flora passes on what Swift wants to know.
            || hers && here == Some(&Target::Pilot))
}

#[component]
pub fn AskCards(
    ctx: Ctx,
    page: Nav,
    current: Signal<Option<String>>,
    on_open: EventHandler<Target>,
) -> Element {
    let mut all = use_signal(asks::list);
    let mut moved = use_signal(Instant::now);
    // The newest question that was put away.
    let mut folded = use_signal(|| 0u64);
    use_future(move || async move {
        let mut news = asks::news();
        loop {
            let now = asks::list();
            if *all.peek() != now {
                moved.set(Instant::now());
                all.set(now);
            }
            if news.changed().await.is_err() {
                break;
            }
        }
    });
    if all.read().is_empty() {
        return rsx! {};
    }
    let here = here(&ctx, page, current);
    let hers = crate::pilot::snapshot().question.is_some_and(|q| q.work);
    let mut waiting: Vec<Ask> = all()
        .into_iter()
        .filter(|a| !on_page(a, here.as_ref(), hers))
        .collect();
    // One after the other. What a tap can settle does not wait behind a question for words.
    waiting.sort_by_key(|a| a.kind == Kind::Words);
    let count = waiting.len();
    let newest = waiting.iter().map(|a| a.id).max().unwrap_or_default();
    let Some(ask) = waiting.into_iter().next() else {
        return rsx! {};
    };
    let decide = move |(id, said): (u64, Decision)| {
        if moved.peek().elapsed() >= SETTLES {
            asks::decide(id, said);
        }
    };
    // Put away until something new is asked.
    let small = folded() >= newest;
    rsx! {
        div { class: "ask-corner",
            if small {
                button { class: "ask-small", onclick: move |_| folded.set(0),
                    span { class: "ask-dot" }
                    "{ask.who.name()}: {text::ASK_WAITS}"
                }
            } else {
                Card { key: "{ask.id}", ask, count, on_open, on_decide: decide, on_fold: move |()| folded.set(newest) }
            }
        }
    }
}

#[component]
fn Card(
    ask: Ask,
    /// How many wait, this one included.
    count: usize,
    on_open: EventHandler<Target>,
    on_decide: EventHandler<(u64, Decision)>,
    on_fold: EventHandler<()>,
) -> Element {
    let id = ask.id;
    let area = match ask.who {
        Who::Aureo => Area::Chat,
        Who::Swift => Area::Code,
        Who::Flora => Area::Pilot,
    };
    let go = ask.go.clone();
    let open = use_callback(move |()| {
        if let Some(go) = Target::parse(&go) {
            on_open.call(go);
        }
    });
    let answer = move |said: Decision| move |_| on_decide.call((id, said));
    let (no, yes) = match ask.kind {
        Kind::Offer => (pilot_strings::NOT_NOW, pilot_strings::OPEN),
        _ => (text::ASK_CANCEL, text::ASK_ALLOW),
    };
    rsx! {
        div { class: "ask-card", role: "alertdialog", "aria-live": "assertive", "aria-label": "{ask.who.name()}: {ask.title} {ask.what}",
            div { class: "ask-card-top",
                button { class: "ask-card-who", "aria-label": "{text::ASK_GO} {ask.who.name()}", onclick: move |_| open.call(()),
                    Sign { area }
                    "{ask.who.name()}"
                    Icon { glyph: Glyph::Chevron }
                }
                if count > 1 { span { class: "muted small", "1 {pilot_strings::OF} {count}" } }
                button { class: "icon", "aria-label": text::ASK_FOLD, title: text::ASK_FOLD, onclick: move |_| on_fold.call(()), Icon { glyph: Glyph::ChevronDown } }
            }
            div { class: "ask-card-body",
                strong { "{ask.title}" }
                if ask.command {
                    pre { class: "ask-command", tabindex: "0", Typed { command: ask.what.clone() } }
                } else if !ask.what.is_empty() {
                    div { class: "ask-card-file",
                        PathName { path: ask.what.clone() }
                        if ask.added + ask.removed > 0 { Counts { added: ask.added as u64, removed: ask.removed as u64 } }
                    }
                }
                if ask.added + ask.removed > 0 {
                    DiffView { diff: ask.more.clone() }
                } else if !ask.more.is_empty() {
                    pre { class: "ask-command", tabindex: "0", "{ask.more}" }
                }
                if !ask.hint.is_empty() { p { class: "muted ask-card-hint", "{ask.hint}" } }
            }
            div { class: "approval-actions",
                if ask.kind == Kind::Words {
                    button { class: "primary", onclick: move |_| open.call(()), "{text::ASK_ANSWER}" }
                } else {
                    button { class: "outline", onclick: answer(Decision::Reject), "{no}" }
                    if let Kind::Leave { always: Some(means) } = ask.kind {
                        button { class: "outline", title: means, onclick: answer(Decision::AllowAll), "{text::ASK_ALWAYS}" }
                    }
                    button { class: "primary", onclick: answer(Decision::Allow), "{yes}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_not_shown_twice() {
        let go = Target::Code("p".into(), Some(3));
        let words = Ask::new(Who::Swift, Kind::Words, &go.to_string(), "Which?", "");
        assert!(on_page(&words, Some(&go), false));
        assert!(!on_page(&words, Some(&Target::Chat("c".into())), false));
        assert!(!on_page(&words, Some(&Target::Pilot), false));
        assert!(on_page(&words, Some(&Target::Pilot), true));
        // Leave is asked for in the corner wherever the person is.
        let leave = Ask {
            kind: Kind::Leave { always: None },
            ..words
        };
        assert!(!on_page(&leave, Some(&go), false));
    }
}
