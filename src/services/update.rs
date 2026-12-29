//! Getting a newer version of the app: it is loaded here, checked, and given to Android to install.
//! What was loaded before a break is used again.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use futures_util::StreamExt as _;
use sha2::{Digest as _, Sha256};
use tokio::sync::watch;
use tokio::task::AbortHandle;

use super::news::{self, Release};
use crate::config::care_strings as text;
use crate::state::Ctx;

const APK: &str = "application/vnd.android.package-archive";
const FOLDER: &str = "update";

#[derive(Debug, Clone, PartialEq, Default)]
pub enum State {
    #[default]
    Idle,
    /// Bytes that are here, and all of them.
    Loading(u64, u64),
    /// Checked and ready to be installed.
    Ready(PathBuf),
    Failed(String),
}

static STATE: LazyLock<watch::Sender<State>> = LazyLock::new(|| watch::channel(State::Idle).0);
static WORK: Mutex<Option<AbortHandle>> = Mutex::new(None);

pub fn state() -> State {
    STATE.borrow().clone()
}

pub fn watch() -> watch::Receiver<State> {
    STATE.subscribe()
}

fn say(state: State) {
    STATE.send_replace(state);
}

/// Whether the app can bring a version to the phone by itself.
pub fn possible() -> bool {
    cfg!(target_os = "android")
}

fn folder(ctx: &Ctx) -> Option<PathBuf> {
    Some(ctx.platform.data_dir().ok()?.join(FOLDER))
}

fn file_of(dir: &Path, version: &str) -> PathBuf {
    dir.join(format!("Yuri AI-{version}.apk"))
}

/// Takes away what is left of versions that are installed by now or were overtaken.
pub fn tidy(ctx: &Ctx) {
    let Some(dir) = folder(ctx) else { return };
    let wanted = news::known(ctx).map(|v| file_of(&dir, &v));
    let all = std::fs::read_dir(&dir).into_iter().flatten().flatten();
    for file in all.map(|e| e.path()) {
        let own = wanted
            .as_ref()
            .is_some_and(|w| file == *w || file == w.with_extension("part"));
        if !own {
            let _ = std::fs::remove_file(file);
        }
    }
}

fn sum_of(file: &Path) -> Option<String> {
    let mut from = std::fs::File::open(file).ok()?;
    let mut sum = Sha256::new();
    std::io::copy(&mut from, &mut sum).ok()?;
    Some(sum.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Loads the file of a version and checks it against the sum that was published with it.
async fn load(release: &Release, dir: &Path, tell: impl Fn(u64, u64)) -> Result<PathBuf, String> {
    let done = file_of(dir, &release.version);
    let right = |file: &Path| sum_of(file).is_some_and(|s| s == release.sum);
    if right(&done) {
        return Ok(done);
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let part = done.with_extension("part");
    let have = part.metadata().map_or(0, |m| m.len());
    let have = if have < release.size { have } else { 0 };
    let net = |_| text::UPDATE_BROKE.to_string();
    let http = reqwest::Client::builder()
        .user_agent("Yuri AI")
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(40))
        .build()
        .map_err(net)?;
    let mut call = http.get(&release.url);
    if have > 0 {
        call = call.header("Range", format!("bytes={have}-"));
    }
    let answer = call
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(net)?;
    // A server that knows no parts sends all of it again.
    let goes_on = have > 0 && answer.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    let mut have = if goes_on { have } else { 0 };
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(goes_on)
        .truncate(!goes_on)
        .open(&part)
        .map_err(|e| e.to_string())?;
    tell(have, release.size);
    let mut parts = answer.bytes_stream();
    while let Some(piece) = parts.next().await {
        let piece = piece.map_err(net)?;
        file.write_all(&piece)
            .map_err(|_| text::UPDATE_ROOM.to_string())?;
        have += piece.len() as u64;
        if have > release.size {
            break;
        }
        tell(have, release.size);
    }
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    if !right(&part) {
        let short = have < release.size;
        if !short {
            let _ = std::fs::remove_file(&part);
        }
        let why = if short {
            text::UPDATE_BROKE
        } else {
            text::UPDATE_DAMAGED
        };
        return Err(why.to_string());
    }
    std::fs::rename(&part, &done).map_err(|e| e.to_string())?;
    Ok(done)
}

/// Loads the newest version in the background and opens Android's question to install it.
pub fn start(ctx: &Ctx) {
    if matches!(state(), State::Loading(..)) {
        return;
    }
    say(State::Loading(0, 1));
    let ctx = ctx.clone();
    let work = crate::terminal::RUNTIME.spawn(async move {
        let Some(release) = news::release(&ctx).await else {
            return say(State::Failed(text::UPDATE_BROKE.into()));
        };
        let Some(dir) = folder(&ctx) else {
            return say(State::Failed(text::UPDATE_BROKE.into()));
        };
        crate::platform::reply_running(text::UPDATE_LOADING, "");
        let end = load(&release, &dir, |have, all| {
            say(State::Loading(have, all.max(1)))
        })
        .await;
        crate::platform::reply_stopped();
        match end {
            Ok(file) => {
                say(State::Ready(file));
                // Android opens nothing for an app that is not on the screen.
                if crate::pilot::access().is_some_and(|a| a.front) {
                    install();
                } else {
                    crate::platform::notify_done(text::UPDATE_READY, text::UPDATE_TAP, "");
                }
            }
            Err(why) => say(State::Failed(why)),
        }
    });
    *WORK.lock().unwrap_or_else(PoisonError::into_inner) = Some(work.abort_handle());
}

/// Stops loading; what is here is used the next time.
pub fn stop() {
    let work = WORK.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(work) = work {
        work.abort();
        crate::platform::reply_stopped();
    }
    say(State::Idle);
}

/// Opens Android's question to install the version that is ready.
pub fn install() {
    let State::Ready(file) = state() else { return };
    // Copying it for the installer takes a moment.
    std::thread::spawn(move || {
        if let Err(why) = crate::platform::open_file(&file, APK) {
            say(State::Failed(why));
        }
    });
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::sync::{Arc, Mutex};

    use super::*;

    const BODY: &[u8] = b"an app of thirty bytes, or so..";

    fn hex(body: &[u8]) -> String {
        let sum = Sha256::digest(body);
        sum.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// A server that can send the rest of the file, and keeps what it was asked.
    fn server() -> (String, Arc<Mutex<Vec<String>>>) {
        let door = std::net::TcpListener::bind("127.0.0.1:0").expect("door");
        let place = format!("http://{}/a.apk", door.local_addr().expect("address"));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = asked.clone();
        std::thread::spawn(move || {
            for line in door.incoming() {
                let mut line = line.expect("line");
                let mut all = vec![0; 4000];
                let n = line.read(&mut all).unwrap_or(0);
                let words = String::from_utf8_lossy(&all[..n]).to_lowercase();
                let from = words
                    .split_once("range: bytes=")
                    .and_then(|(_, r)| r.split('-').next()?.parse::<usize>().ok());
                kept.lock().expect("asked").push(words);
                let (code, body) = match from {
                    Some(at) => (206, &BODY[at..]),
                    None => (200, BODY),
                };
                let head = format!(
                    "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                line.write_all(head.as_bytes()).ok();
                line.write_all(body).ok();
            }
        });
        (place, asked)
    }

    #[tokio::test]
    async fn a_version_is_loaded_checked_and_gone_on_with() {
        let (url, asked) = server();
        let dir = std::env::temp_dir().join(format!("aureo-up-{}", uuid::Uuid::new_v4()));
        let release = |sum: String| Release {
            version: "9.9.9".into(),
            url: url.clone(),
            size: BODY.len() as u64,
            sum,
            notes: String::new(),
        };
        std::fs::create_dir_all(&dir).expect("dir");
        // Broken off after ten bytes.
        std::fs::write(dir.join("Yuri AI-9.9.9.part"), &BODY[..10]).expect("part");
        let seen = Mutex::new(0);
        let good = release(hex(BODY));
        let tell = |have, _| *seen.lock().expect("seen") = have;
        let file = load(&good, &dir, tell).await.expect("loaded");
        assert_eq!(std::fs::read(&file).expect("file"), BODY);
        assert_eq!(*seen.lock().expect("seen"), BODY.len() as u64);
        assert!(asked.lock().expect("asked")[0].contains("bytes=10-"));
        // It is there: nothing is loaded again.
        load(&good, &dir, |_, _| {}).await.expect("there");
        assert_eq!(asked.lock().expect("asked").len(), 1);
        // Another file than the published one is never given to Android.
        std::fs::remove_file(&file).expect("away");
        let bad = load(&release(hex(b"other")), &dir, |_, _| {}).await;
        assert_eq!(bad, Err(text::UPDATE_DAMAGED.to_string()));
        assert!(!file.exists() && !dir.join("Yuri AI-9.9.9.part").exists());
        std::fs::remove_dir_all(dir).ok();
    }
}
