//! A newer version of the app: what is new in it, and getting it without leaving the app.

use dioxus::prelude::*;

use crate::config::care_strings as text;
use crate::markdown::render::Markdown;
use crate::services::news;
use crate::services::update::{self, State};
use crate::state::Ctx;
use crate::storage::repos::settings;
use crate::ui::components::icon::{Glyph, Icon};
use crate::ui::sheets::Popup;

/// The version whose card was put away; it does not come back for that one.
const KEY_LATER: &str = "updates.later";

fn mb(n: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let n = n as f64 / 1_000_000.0;
    format!("{n:.1} MB")
}

/// The whole way from "what is new" to Android's question.
#[component]
pub fn UpdatePopup(ctx: Ctx, version: String, on_close: EventHandler<()>) -> Element {
    let mut now = use_signal(update::state);
    use_future(move || async move {
        let mut news = update::watch();
        loop {
            now.set(update::state());
            if news.changed().await.is_err() {
                break;
            }
        }
    });
    let release = use_resource({
        let ctx = ctx.clone();
        move || {
            let ctx = ctx.clone();
            async move { news::release(&ctx).await }
        }
    });
    let (notes, size) = match &*release.read() {
        Some(Some(r)) => (Some(r.notes.clone()), r.size),
        Some(None) => (Some(String::new()), 0),
        None => (None, 0),
    };
    let own = update::possible();
    let get = move |_| {
        if own {
            update::start(&ctx);
        } else {
            crate::ui::open_outside(news::PAGE);
        }
    };
    let again = get.clone();
    rsx! {
        Popup { title: "Yuri AI {version}", wide: true, on_close,
            div { class: "form update-form",
                div { class: "update-notes",
                    match notes {
                        None => rsx! { p { class: "muted", role: "status", "{text::UPDATE_READING}" } },
                        Some(n) if n.is_empty() => rsx! { p { class: "muted", "{text::UPDATE_NO_NOTES}" } },
                        Some(n) => rsx! { Markdown { text: n } },
                    }
                }
                match now() {
                    State::Loading(have, all) => rsx! {
                        div { class: "update-going", role: "status",
                            progress { max: "{all}", value: "{have}", "aria-label": text::UPDATE_LOADING }
                            span { class: "muted", if all > 1 { "{mb(have)} {text::UPDATE_OF} {mb(all)}" } else { "{text::UPDATE_LOADING}" } }
                        }
                        div { class: "form-acts",
                            button { class: "outline", onclick: move |_| update::stop(), "{text::UPDATE_STOP}" }
                            button { class: "solid", onclick: move |_| on_close.call(()), "{text::UPDATE_HIDE}" }
                        }
                    },
                    State::Ready(_) => rsx! {
                        p { "{text::UPDATE_CHECKED}" }
                        div { class: "form-acts",
                            button { class: "outline", onclick: move |_| on_close.call(()), "{text::UPDATE_LATER}" }
                            button { class: "primary", onclick: move |_| update::install(), "{text::UPDATE_INSTALL}" }
                        }
                    },
                    State::Failed(why) => rsx! {
                        p { class: "error", role: "alert", "{why}" }
                        div { class: "form-acts",
                            button { class: "outline", onclick: move |_| crate::ui::open_outside(news::PAGE), "{text::UPDATE_PAGE}" }
                            button { class: "primary", onclick: again, "{text::UPDATE_AGAIN}" }
                        }
                    },
                    State::Idle => rsx! {
                        div { class: "form-acts",
                            button { class: "outline", onclick: move |_| on_close.call(()), "{text::UPDATE_LATER}" }
                            button { class: "primary", onclick: get, Icon { glyph: Glyph::Download }
                                if own && size > 0 { "{text::UPDATE_NOW} · {mb(size)}" } else if own { "{text::UPDATE_NOW}" } else { "{text::UPDATE_PAGE}" } }
                        }
                    },
                }
            }
        }
    }
}

/// Says once for each version that it is there, on whatever page is open.
#[component]
pub fn UpdateCard(ctx: Ctx) -> Element {
    let mut found = use_signal(|| None::<String>);
    let mut open = use_signal(|| false);
    let c = ctx.clone();
    use_future(move || {
        let ctx = c.clone();
        async move {
            let mut news = news::heard();
            loop {
                let later = settings::get(&ctx.db, &ctx.owner_id, KEY_LATER)
                    .ok()
                    .flatten();
                let on = settings::get_bool(&ctx.db, &ctx.owner_id, news::KEY_ON, true);
                found.set(news::known(&ctx).filter(|v| on && later.as_ref() != Some(v)));
                if news.changed().await.is_err() {
                    break;
                }
            }
        }
    });
    let Some(version) = found() else {
        return rsx! {};
    };
    let away = {
        let (ctx, version) = (ctx.clone(), version.clone());
        use_callback(move |()| {
            let _ = settings::set(&ctx.db, &ctx.owner_id, KEY_LATER, &version);
            found.set(None);
        })
    };
    rsx! {
        if open() {
            UpdatePopup { ctx, version, on_close: move |()| { open.set(false); away.call(()); } }
        } else {
            div { class: "ask-corner update-corner",
                div { class: "ask-card", role: "status",
                    div { class: "ask-card-body",
                        strong { "Yuri AI {version} {text::UPDATE_THERE}" }
                        p { class: "muted ask-card-hint", "{text::UPDATE_CARD}" }
                    }
                    div { class: "approval-actions",
                        button { class: "outline", onclick: move |_| away.call(()), "{text::UPDATE_LATER}" }
                        button { class: "primary", onclick: move |_| open.set(true), "{text::UPDATE_SEE}" }
                    }
                }
            }
        }
    }
}
