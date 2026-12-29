//! Whether a newer version of the app was published. Asked at GitHub once a day at most, and
//! nothing but the question goes there.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::watch;

use crate::state::{now_secs, Ctx};
use crate::storage::repos::settings;

const LATEST: &str = "https://api.github.com/repos/kliohy998-hash/Aureo/releases/latest";
pub const PAGE: &str = "https://github.com/kliohy998-hash/Aureo/releases/latest";
/// Settings: whether to ask, when it was asked, and what the answer was.
pub const KEY_ON: &str = "updates.on";
const KEY_ASKED: &str = "updates.asked";
const KEY_FOUND: &str = "updates.found";
const KEY_ABOUT: &str = "updates.about";
const DAY: i64 = 86_400;

/// A published version, and the file to install it from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub size: u64,
    /// SHA-256 of the file.
    pub sum: String,
    /// What is new, in Markdown.
    pub notes: String,
}

static HEARD: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::channel(0).0);

/// Tells when an answer about versions came in.
pub fn heard() -> watch::Receiver<u64> {
    HEARD.subscribe()
}

/// Sixty-four hexadecimal digits that stand by themselves.
fn sum_in(text: &str) -> Option<String> {
    let mut words = text.split(|c: char| !c.is_ascii_alphanumeric());
    let found = words.find(|w| w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit()));
    found.map(str::to_lowercase)
}

/// The version in GitHub's answer. Without a sum for the file there is none that could be trusted.
fn read(v: &Value) -> Option<Release> {
    let tag = v["tag_name"].as_str()?;
    let body = v["body"].as_str().unwrap_or_default().replace('\r', "");
    let named = |a: &&Value| a["name"].as_str().is_some_and(|n| n.ends_with(".apk"));
    let apk = v["assets"].as_array()?.iter().find(named)?;
    let name = apk["name"].as_str()?;
    let url = apk["browser_download_url"].as_str()?;
    let listed = || {
        body.lines()
            .find(|l| l.contains(name) && sum_in(l).is_some())
    };
    let sum = sum_in(apk["digest"].as_str().unwrap_or_default());
    let sum = sum.or_else(|| sum_in(listed()?))?;
    // How to install it by hand is of no use here.
    let notes = body.split("\n### Install").next().unwrap_or_default();
    url.starts_with("https://github.com/").then(|| Release {
        version: tag.trim_start_matches('v').to_string(),
        url: url.to_string(),
        size: apk["size"].as_u64().unwrap_or_default(),
        sum,
        notes: notes.trim().to_string(),
    })
}

/// The newest version with its file: the one that is known, or asked for now.
pub async fn release(ctx: &Ctx) -> Option<Release> {
    let kept = |ctx: &Ctx| {
        let text = settings::get(&ctx.db, &ctx.owner_id, KEY_ABOUT)
            .ok()
            .flatten()?;
        let r: Release = serde_json::from_str(&text).ok()?;
        (Some(&r.version) == known(ctx).as_ref()).then_some(r)
    };
    if let Some(r) = kept(ctx) {
        return Some(r);
    }
    look(ctx, true).await;
    kept(ctx)
}

fn parts(version: &str) -> Option<[u32; 3]> {
    let plain = version.trim().trim_start_matches('v');
    let mut all = plain.split('.').map(|p| p.parse::<u32>().ok());
    let out = [all.next()??, all.next()??, all.next()??];
    all.next().is_none().then_some(out)
}

/// Whether `there` is newer than `here`. A preview such as 1.2.0-beta.1 is none.
fn newer(there: &str, here: &str) -> bool {
    match (parts(there), parts(here)) {
        (Some(t), Some(h)) => t > h,
        _ => false,
    }
}

/// The newer version that is known, if there is one.
pub fn known(ctx: &Ctx) -> Option<String> {
    let found = settings::get(&ctx.db, &ctx.owner_id, KEY_FOUND);
    let found = found.ok().flatten()?;
    newer(&found, env!("CARGO_PKG_VERSION")).then(|| found.trim_start_matches('v').to_string())
}

async fn ask() -> Option<(String, Option<Release>)> {
    let client = reqwest::Client::builder()
        .user_agent("Yuri AI")
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .ok()?;
    let answer = client.get(LATEST).send().await.ok()?;
    let v: Value = answer.error_for_status().ok()?.json().await.ok()?;
    Some((v["tag_name"].as_str()?.to_string(), read(&v)))
}

/// Asks when it is time, or at once with `now`.
pub async fn look(ctx: &Ctx, now: bool) -> Option<String> {
    let on = settings::get_bool(&ctx.db, &ctx.owner_id, KEY_ON, true);
    let asked = settings::get(&ctx.db, &ctx.owner_id, KEY_ASKED);
    let asked: i64 = asked
        .ok()
        .flatten()
        .and_then(|t| t.parse().ok())
        .unwrap_or(0);
    if now || on && now_secs() - asked > DAY {
        if let Some((found, release)) = ask().await {
            let at = now_secs().to_string();
            let _ = settings::set(&ctx.db, &ctx.owner_id, KEY_ASKED, &at);
            let _ = settings::set(&ctx.db, &ctx.owner_id, KEY_FOUND, &found);
            let about = release.and_then(|r| serde_json::to_string(&r).ok());
            let _ = settings::set(
                &ctx.db,
                &ctx.owner_id,
                KEY_ABOUT,
                &about.unwrap_or_default(),
            );
            HEARD.send_modify(|n| *n += 1);
        }
    }
    known(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_is_taken_only_with_its_sum() {
        let sum = "ab".repeat(32);
        let asset = |digest: Value| {
            serde_json::json!({"tag_name": "v1.5.0", "body": format!("### Added\n\n- More\n\n### Install\nx\n{sum}  Aureo-1.5.0.apk"),
                "assets": [{"name": "Aureo-1.5.0.aab"}, {"name": "Aureo-1.5.0.apk", "size": 7, "digest": digest,
                    "browser_download_url": "https://github.com/a/b/Aureo-1.5.0.apk"}]})
        };
        let one = read(&asset(format!("sha256:{}", "cd".repeat(32)).into())).expect("release");
        assert_eq!((one.version.as_str(), one.size), ("1.5.0", 7));
        assert_eq!(
            (one.sum, one.notes.as_str()),
            ("cd".repeat(32), "### Added\n\n- More")
        );
        // An older answer names the sum in the notes alone.
        assert_eq!(read(&asset(Value::Null)).expect("release").sum, sum);
        let mut none = asset(Value::Null);
        none["body"] = "".into();
        assert_eq!(read(&none), None);
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(newer("v1.10.0", "1.9.3") && newer("2.0.0", "1.99.99"));
        assert!(!newer("1.1.0", "1.1.0") && !newer("v1.0.9", "1.1.0"));
        assert!(!newer("v1.2.0-beta.1", "1.1.0") && !newer("", "1.1.0"));
    }
}
