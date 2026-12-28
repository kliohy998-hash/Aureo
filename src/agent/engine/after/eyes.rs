//! Looking at pages and documents: when the model asks for it, and by itself when the work is
//! finished, so that nothing is handed over that nobody has seen.

use serde_json::json;

use super::super::act::Done;
use super::super::report::End;
use super::super::{Session, Step, Turn};
use crate::agent::eye::review::{self, Original};
use crate::agent::eye::{self, marks};
use crate::agent::jobs;
use crate::agent::pages;
use crate::agent::protocol::Action;
use crate::agent::workspace::Workspace;
use crate::config::code_strings as text;
use crate::domain::Profile;
use crate::storage::repos::code::{self, Kind, Project};

/// Reviews of something new, and of a small change to what was there.
const REVIEWS: usize = 6;
const REVIEWS_COPY: usize = 7;
const REVIEWS_SMALL: usize = 1;
/// Times the model is told that it ended with faults left, and faults named then.
const INSISTS: usize = 2;
const NAMED: usize = 24;
/// Pages looked at in one review.
const PAGES: usize = 3;

/// Said when the work ends on a page of a framework that nobody has seen.
const SHOW_IT: &str = "Nobody has seen this work yet, not even you. Start the project's server now with \
<aureo:run background=\"yes\" about=\"Start the server\">, the one that reloads changes by itself where there is \
one, on localhost and a port above 1024. If it does not start, repair the cause. When it answers, end your reply with \
your message about the whole work: the app then opens it at phone and desktop width and shows you the pictures.";
/// Goes with the pictures of such a page.
const SERVED: &str = "\n\nThis is the first page of the running server. Look at the other routes yourself with \
<aureo:look url=\"...\"/>, each at least once, and judge them the same way. If this server does not reload changes by \
itself, send its command again after your changes, so that the next pictures show them.";

/// The looks at the work of one request.
#[derive(Default)]
pub struct Looks {
    count: usize,
    /// Changes made by the last one.
    at: usize,
    /// The page the work is to look like.
    pub original: Option<Original>,
    /// Faults measured at the last look and at the last trial.
    left: Vec<String>,
    pub tried: Vec<String>,
    /// What the check of a file that was made says it lacks.
    pub lacks: Vec<String>,
    /// Times the model was reminded of them.
    insisted: usize,
    /// It was told that a page of a framework needs its server to be seen.
    asked: bool,
}

impl Session<'_> {
    /// The model that answers next.
    fn viewer(&self, project: &Project) -> Option<Profile> {
        let picked = self.ctx.work_model(project.profile_id.as_ref());
        let routes = self.ctx.coding_routes(picked.as_deref(), false);
        routes.into_iter().next().map(|r| r.profile)
    }

    fn says(&self, what: &str) {
        self.run
            .update(|l| l.status = format!("{} {what}", text::LOOKING_AT));
    }

    /// A look the model asked for.
    pub(in crate::agent::engine) async fn look(
        &self,
        ws: &Workspace,
        action: &Action,
        project: &Project,
    ) -> Done {
        let failed = |why: String| {
            let note = format!("could not look at {}", action.target());
            Done::new(action, false, note, why)
        };
        let Action::Look { target, pages } = action else {
            return failed(String::new());
        };
        self.says(target);
        let tell = |line: String| self.run.update(|l| l.status = line);
        let look = eye::see(ws, &project.id, target, pages, tell);
        let seen = tokio::select! {
            seen = look => seen,
            () = self.run.stop_requested() => return failed("The person stopped it.".into()),
        };
        let seen = match seen {
            Ok(seen) => seen,
            Err(why) => return failed(why),
        };
        let Some(by) = self.viewer(project) else {
            return failed(text::NO_MODEL.into());
        };
        let told = review::told(self.ctx, &by, &seen, &format!("This is {target}.")).await;
        let mut done = Done::new(action, true, format!("looked at {target}"), told.clone());
        done.original = seen
            .amount
            .filter(|_| eye::is_address(target) && !eye::is_own(target))
            .map(|amount| Original {
                address: target.clone(),
                amount,
                marks: marks::only(&told),
                places: seen.places.clone(),
            });
        done
    }

    /// Looks at the original when the model did not, or did so in an earlier request.
    async fn recall(&self, ws: &Workspace, turn: &mut Turn) {
        if !turn.copy || turn.looks.original.is_some() {
            return;
        }
        if let (Some(target), Some(project)) = (review::spec::address(ws), self.project()) {
            let pages = String::new();
            let action = Action::Look { target, pages };
            turn.looks.original = self.look(ws, &action, &project).await.original;
        }
    }

    /// Shows the model its finished work. The request ends when there is nothing new to see.
    pub(in crate::agent::engine) async fn review(&self, ws: &Workspace, turn: &mut Turn) -> Step {
        let changed_now = self.run.snapshot().changed;
        self.recall(ws, turn).await;
        let most = match (turn.large, &turn.looks.original) {
            (true, Some(_)) => REVIEWS_COPY,
            (true, None) => REVIEWS,
            _ => REVIEWS_SMALL,
        };
        // Nothing was changed since the last look, though faults were measured.
        let left =
            turn.looks.count > 0 && turn.looks.at == changed_now && !turn.looks.left.is_empty();
        if left && turn.large && turn.looks.insisted < INSISTS {
            turn.looks.insisted += 1;
            let meta = json!([{"op": "check", "ok": false, "path": "",
                "note": format!("{} {}", turn.looks.left.len(), text::FAULTS_LEFT),
                "why": turn.looks.left.join("\n")}]);
            let named = &turn.looks.left[..turn.looks.left.len().min(NAMED)];
            self.add(Kind::Result, &review::insist(named), &meta.to_string());
            return Step::Next;
        }
        let project = self.project();
        let Some(project) = project.filter(|_| turn.looks.count < most) else {
            return Step::End(End::Done);
        };
        if turn.looks.count > 0 && turn.looks.at == changed_now {
            return Step::End(End::Done);
        }
        let c = self.ctx;
        let changed: Vec<String> = code::before(&c.db, &c.owner_id, self.at, turn.id)
            .unwrap_or_default()
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        let mut shown = pages::to_try(ws, &changed, PAGES);
        let framed = pages::is_framed(ws, &changed);
        if framed {
            // The page of a framework is seen where its server shows it.
            shown.clear();
            match jobs::serving(self.at, 0) {
                Some(address) => shown.push(address),
                None if turn.large && !turn.looks.asked && crate::agent::shell::possible() => {
                    turn.looks.asked = true;
                    self.add(Kind::Result, SHOW_IT, "[]");
                    return Step::Next;
                }
                None => {}
            }
        }
        let files = Self::made(turn);
        let targets = review::targets(&shown, &files);
        let Some(by) = self.viewer(&project).filter(|_| !targets.is_empty()) else {
            return Step::End(End::Done);
        };
        self.says(&targets.join(", "));
        let look = review::look(ws, &project.id, &targets, |name| self.says(&name));
        let r = tokio::select! {
            r = look => r,
            () = self.run.stop_requested() => return Step::End(End::Stopped),
        };
        if r.names.is_empty() {
            return Step::End(End::Done);
        }
        turn.looks.count += 1;
        turn.looks.at = changed_now;
        turn.mending = false;
        let about = "This is work somebody just finished for a person.";
        let told = review::told(c, &by, &r.seen, about).await;
        let nth = review::Nth(turn.looks.count, most);
        let original = turn.looks.original.as_ref();
        turn.looks.left.clone_from(&r.seen.faults);
        turn.looks.left.append(&mut turn.looks.tried.clone());
        if turn.large && original.is_none() {
            let lacks = r.seen.lacks.iter().map(|l| (*l).to_string());
            turn.looks.left.extend(lacks);
        }
        if let Some(o) = original.filter(|_| turn.large) {
            turn.looks.left.extend(review::unlike(&r, o));
        }
        let mut words = review::ask(&r, turn.large, nth, original, &told);
        words.push_str(&review::verdict::told(&turn.looks.lacks));
        if framed {
            words.push_str(SERVED);
        }
        turn.looks.left.extend(turn.looks.lacks.iter().cloned());
        let note = format!("looked at {}", r.names.join(", "));
        let meta = json!([{"op": "look", "ok": true, "path": r.names.join(", "), "note": note}]);
        self.add(Kind::Result, &words, &meta.to_string());
        Step::Next
    }
}
