//! What the app may use on this phone: what is allowed, and the way to allow it or take it back.

use std::time::{Duration, Instant};

use dioxus::dioxus_core::Task;
use dioxus::prelude::*;

use crate::config::{care_strings as care, pilot_strings as text};
use crate::pilot::{self, Access};
use crate::state::session::Nav;
use crate::ui::components::icon::{Glyph, Icon};
use crate::ui::components::page_header::PageHeader;

/// How often the page looks again; the answers change in Android's settings.
const LOOK: Duration = Duration::from_millis(900);
/// From this Android version on, apps from outside a store need one more switch.
const RESTRICTED_FROM: i32 = 33;

/// Icon, name, what for, whether it is there, and its name for the phone.
type Row = (Glyph, &'static str, &'static str, bool, &'static str);

/// The rows under their headings.
fn groups(a: &Access) -> [(&'static str, Vec<Row>); 2] {
    let pilot = vec![
        (
            Glyph::Hand,
            text::NEED_SERVICE,
            if a.auto {
                text::NEED_SERVICE_AUTO
            } else {
                text::NEED_SERVICE_WHY
            },
            a.service,
            "service",
        ),
        (
            Glyph::User,
            text::NEED_CONTACTS,
            text::NEED_CONTACTS_WHY,
            a.contacts,
            "contacts",
        ),
        (
            Glyph::Call,
            text::NEED_PHONE,
            text::NEED_PHONE_WHY,
            a.phone,
            "phone",
        ),
        (
            Glyph::Gear,
            text::NEED_WRITE,
            text::NEED_WRITE_WHY,
            a.write,
            "write",
        ),
        (
            Glyph::Moon,
            text::NEED_DND,
            text::NEED_DND_WHY,
            a.dnd,
            "dnd",
        ),
        (
            Glyph::Map,
            care::PLACE_ACCESS,
            care::PLACE_WHY,
            a.place,
            "place",
        ),
    ];
    let app = vec![
        (Glyph::Mic, text::NEED_MIC, text::NEED_MIC_WHY, a.mic, "mic"),
        (
            Glyph::Bell,
            text::NEED_NOTIFY,
            text::NEED_NOTIFY_WHY,
            a.notify,
            "notify",
        ),
        (
            Glyph::Folder,
            text::NEED_FILES,
            text::NEED_FILES_WHY,
            a.files,
            "files",
        ),
        (
            Glyph::Clock,
            text::NEED_BATTERY,
            text::NEED_BATTERY_WHY,
            a.battery,
            "battery",
        ),
    ];
    [(text::PILOT, pilot), (text::WHOLE_APP, app)]
}

/// How many are allowed, of how many.
fn tally(a: &Access) -> (usize, usize) {
    let all: Vec<Row> = groups(a).into_iter().flat_map(|g| g.1).collect();
    (all.iter().filter(|r| r.3).count(), all.len())
}

/// Where to look in Android's settings to take `what` back.
fn way_back(what: &str) -> &'static str {
    match what {
        "mic" | "contacts" | "phone" | "place" => text::BACK_RUNTIME,
        "service" => text::BACK_SERVICE,
        "battery" => text::BACK_BATTERY,
        _ => text::BACK_SWITCH,
    }
}

/// What Android asks for at once comes first; what has a settings page of its own follows, and the
/// accessibility service, which needs the most steps, is last.
const ORDER: [&str; 10] = [
    "notify", "mic", "files", "contacts", "phone", "place", "write", "dnd", "battery", "service",
];
/// How long a dialog or a settings page may take to open.
const OPENS: Duration = Duration::from_secs(3);
/// How often it is looked whether the person is back.
const BACK: Duration = Duration::from_millis(250);

fn has(a: &Access, what: &str) -> bool {
    groups(a)
        .iter()
        .flat_map(|g| &g.1)
        .any(|r| r.4 == what && r.3)
}

/// What is still missing, in the order it is asked for.
fn missing(a: &Access) -> Vec<&'static str> {
    ORDER.into_iter().filter(|w| !has(a, w)).collect()
}

/// Asks for one after the other. What the person does not allow is passed over.
async fn walk(mut at: Signal<Option<&'static str>>, mut tried: Signal<bool>) {
    let Some(a) = pilot::access() else { return };
    for what in missing(&a) {
        // Android wants the place first while the app is open, then always.
        for _ in 0..if what == "place" { 2 } else { 1 } {
            if pilot::access().is_none_or(|a| has(&a, what)) {
                break;
            }
            at.set(Some(what));
            if what == "service" {
                tried.set(true);
            }
            pilot::grant(what);
            let front = || pilot::access().is_none_or(|a| a.front);
            let since = Instant::now();
            while front() && since.elapsed() < OPENS {
                tokio::time::sleep(BACK).await;
            }
            while !front() {
                tokio::time::sleep(BACK).await;
            }
            // One dialog has to be gone before the next comes.
            tokio::time::sleep(BACK).await;
        }
    }
    at.set(None);
}

/// Every permission with its switch, and one button that asks for all that are missing.
/// `first`: on the first start, where the ways around Android are left out.
#[component]
pub fn PermissionList(#[props(default)] first: bool) -> Element {
    let mut access = use_signal(pilot::access);
    // The switch was opened once, but it is still off: probably greyed out by Android.
    let mut tried = use_signal(|| false);
    let at = use_signal(|| None::<&'static str>);
    let mut walking = use_signal(|| None::<Task>);
    use_future(move || async move {
        loop {
            tokio::time::sleep(LOOK).await;
            let now = pilot::access();
            if *access.peek() != now {
                access.set(now);
            }
        }
    });
    let Some(a) = access() else {
        return rsx! { p { class: "muted", "{text::PERMISSIONS_PHONE}" } };
    };
    let (on, all) = tally(&a);
    rsx! {
        p { class: "muted perm-lead", role: "status", "{on} {text::OF} {all} {text::ALLOWED_COUNT}" }
        if on < all {
            if at().is_some() {
                button { class: "outline wide perm-all", onclick: move |_| {
                    if let Some(task) = walking.take() { task.cancel(); }
                    let mut at = at;
                    at.set(None);
                }, "{care::PERM_STOP}" }
            } else {
                button { class: "primary wide perm-all", onclick: move |_| walking.set(Some(spawn(walk(at, tried)))), Icon { glyph: Glyph::Shield } "{care::PERM_ALL}" }
            }
            p { class: "muted small perm-note", "{care::PERM_ALL_HINT}" }
        }
        for (title, rows) in groups(&a) {
            div { key: "{title}", class: "section-title", "{title}" }
            div { class: "card-list",
                for (glyph, name, why, on, what) in rows {
                    div { key: "{what}", class: if at() == Some(what) { "pilot-need now" } else { "pilot-need" },
                        Icon { glyph }
                        span { class: "grow", strong { "{name}" } small { class: "muted", "{why}" } }
                        if on {
                            button { class: "perm-on", "aria-label": "{text::TAKE_BACK} {name}", onclick: move |_| {
                                // There is nothing to switch in Android's settings then.
                                if what == "service" && a.auto { crate::ui::toast(text::AUTO_TOLD); return; }
                                crate::ui::toast(way_back(what));
                                pilot::revoke(what);
                            }, Icon { glyph: Glyph::Check } "{text::ALLOWED}" Icon { glyph: Glyph::Chevron } }
                        } else {
                            button { class: "solid", "aria-label": "{text::ALLOW} {name}", onclick: move |_| {
                                if what == "service" { tried.set(true); }
                                pilot::grant(what);
                            }, "{text::ALLOW}" }
                        }
                    }
                }
            }
            if title == text::PILOT && !a.auto && !first {
                p { class: "muted small perm-note", "{text::SERVICE_PAYS}" }
                pre { class: "small perm-note perm-command", "{text::SERVICE_COMMAND}" }
            }
            if title == text::PILOT && !a.service {
                p { class: "muted small perm-note", "{text::SERVICE_STEPS}" }
                if tried() && at().is_none() && a.sdk >= RESTRICTED_FROM {
                    div { class: "pilot-blocked",
                        p { "{text::BLOCKED}" }
                        button { class: "outline", onclick: move |_| pilot::grant("restricted"), Icon { glyph: Glyph::Shield } "{text::OPEN_INFO}" }
                    }
                }
            }
        }
    }
}

#[component]
pub fn PermissionsPage(page: Nav) -> Element {
    let mut page = page;
    let phone = use_hook(|| pilot::access().is_some());
    rsx! {
        main { class: "main",
            PageHeader { title: text::PERMISSIONS.to_string(), on_back: move |()| page.back() }
            div { class: "page", div { class: "column",
                PermissionList {}
                if phone {
                    p { class: "muted small perm-note", "{text::PERMISSIONS_HINT}" }
                    button { class: "outline wide", onclick: move |_| pilot::grant("info"), Icon { glyph: Glyph::Gear } "{text::ALL_IN_ANDROID}" }
                }
            } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_allowed_is_counted() {
        let a = Access {
            mic: true,
            files: true,
            ..Access::default()
        };
        assert_eq!(tally(&a), (2, 10));
        let names: Vec<&str> = groups(&a)
            .iter()
            .flat_map(|g| g.1.iter().map(|r| r.4))
            .collect();
        for n in &names {
            assert!(!way_back(n).is_empty());
            assert_eq!(names.iter().filter(|m| *m == n).count(), 1, "{n}");
            assert!(ORDER.contains(n), "{n} is never asked for");
        }
        assert_eq!(missing(&a).len(), 8);
        assert_eq!(missing(&a).first(), Some(&"notify"));
        assert_eq!(missing(&a).last(), Some(&"service"));
    }
}
