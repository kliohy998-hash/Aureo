//! Projects from when the app was called NyxAI. They lie in a folder of that name, which the app
//! does not look into any more.

use std::path::{Path, PathBuf};

use super::create::{place, PROJECTS_DIR};
use crate::storage::db::Db;
use crate::storage::repos::code;

const OLD_DIR: &str = "Documents/NyxAI-Projects";

/// The folder for projects, made when it is missing, so that a person finds it.
pub fn own_folder(storage: &Path) -> Option<PathBuf> {
    let own = storage.join(PROJECTS_DIR);
    let _ = std::fs::create_dir_all(&own);
    own.is_dir().then_some(own)
}

fn inside(dir: &Path) -> Vec<PathBuf> {
    let list = std::fs::read_dir(dir);
    let mut all: Vec<_> = list.into_iter().flatten().flatten().collect();
    all.sort_by_key(std::fs::DirEntry::file_name);
    all.into_iter().map(|e| e.path()).collect()
}

/// How much waits in the old folder. An empty one is taken away.
pub fn waiting(storage: &Path) -> usize {
    let old = storage.join(OLD_DIR);
    let count = inside(&old).len();
    if count == 0 {
        // Only ever takes away a folder without anything in it.
        let _ = std::fs::remove_dir(&old);
    }
    count
}

/// `name`, or with a number behind it when that is taken.
fn free(own: &Path, name: &str) -> PathBuf {
    std::iter::once(own.join(name))
        .chain((2..).map(|n| own.join(format!("{name} {n}"))))
        .find(|p| p.symlink_metadata().is_err())
        .unwrap_or_else(|| own.join(name))
}

/// Moves what is in the old folder, and lets the projects know where they are now. What is at work
/// stays, and nothing is written over. Gives how much was moved and how much is left.
pub fn bring(db: &Db, owner: &str, storage: &Path, busy: impl Fn(&str) -> bool) -> (usize, usize) {
    let Some(own) = own_folder(storage) else {
        return (0, waiting(storage));
    };
    let known = code::list(db, owner).unwrap_or_default();
    let shown = |p: &Path| place(&p.to_string_lossy());
    let mut moved = 0;
    for from in inside(&storage.join(OLD_DIR)) {
        let was = shown(&from);
        // Those of this folder, and of folders in it.
        let there: Vec<_> = known
            .iter()
            .filter_map(|p| {
                let at = place(&p.root);
                let below = at.strip_prefix(&was)?;
                (below.is_empty() || below.starts_with('/'))
                    .then(|| (p, below.trim_start_matches('/').to_string()))
            })
            .collect();
        let name = from.file_name().unwrap_or_default().to_string_lossy();
        let to = free(&own, &name);
        if there.iter().any(|(p, _)| busy(&p.id)) || std::fs::rename(&from, &to).is_err() {
            continue;
        }
        moved += 1;
        for (p, below) in there {
            let root = if below.is_empty() {
                to.clone()
            } else {
                to.join(below)
            };
            let _ = code::moved(db, owner, &p.id, &root.to_string_lossy());
        }
    }
    (moved, waiting(storage))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::repos::code::Project;

    #[test]
    fn old_projects_come_along_and_nothing_is_written_over() {
        let phone = std::env::temp_dir().join(format!("aureo-old-{}", uuid::Uuid::new_v4()));
        let old = phone.join(OLD_DIR);
        for (dir, text) in [("Shop", "old"), ("Blog", "blog"), ("Busy", "busy")] {
            std::fs::create_dir_all(old.join(dir).join("app")).expect("dir");
            std::fs::write(old.join(dir).join("a.txt"), text).expect("file");
        }
        let own = own_folder(&phone).expect("own");
        std::fs::create_dir_all(own.join("Shop")).expect("dir");
        std::fs::write(own.join("Shop/a.txt"), "new").expect("file");

        let db = Db::open_in_memory().expect("db");
        crate::storage::repos::owners::create(&db, "a", "h", 1).expect("owner");
        let me = "a".to_string();
        let add = |id: &str, root: PathBuf| {
            let p = Project {
                id: id.into(),
                name: id.into(),
                root: root.to_string_lossy().into_owned(),
                auto: true,
                plan: false,
                session: 0,
                profile_id: None,
                updated_at: 1,
            };
            code::create(&db, &me, &p).expect("project");
        };
        add("shop", old.join("Shop"));
        add("app", old.join("Blog/app"));
        add("busy", old.join("Busy"));
        add("new", own.join("Shop"));
        assert_eq!(waiting(&phone), 3);
        assert_eq!(bring(&db, &me, &phone, |id| id == "busy"), (2, 1));

        let root = |id: &str| PathBuf::from(code::get(&db, &me, id).expect("project").root);
        assert_eq!(root("shop"), own.join("Shop 2"));
        assert_eq!(root("app"), own.join("Blog").join("app"));
        assert_eq!(root("busy"), old.join("Busy"));
        assert_eq!(root("new"), own.join("Shop"));
        let read = |p: &str| std::fs::read_to_string(own.join(p)).expect("text");
        assert_eq!(
            (read("Shop/a.txt"), read("Shop 2/a.txt")),
            ("new".into(), "old".into())
        );

        // Later, when it rests; then the old folder goes.
        assert_eq!(bring(&db, &me, &phone, |_| false), (1, 0));
        assert!(root("busy").is_dir() && !old.exists());
        assert_eq!(waiting(&phone), 0);
        std::fs::remove_dir_all(&phone).expect("clean");
    }
}
