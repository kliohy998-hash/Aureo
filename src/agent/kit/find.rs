//! Finding what the files of a page name: parts of the kit, and photos.

use crate::agent::files::links::{dir_of, resolve};
use crate::agent::workspace::Workspace;

/// Kinds of files that can name others.
const KINDS: [&str; 20] = [
    "html", "htm", "css", "js", "mjs", "ts", "jsx", "tsx", "vue", "svelte", "astro", "scss",
    "json", "razor", "cshtml", "cs", "php", "py", "erb", "ejs",
];
/// Where frameworks keep what is served from the top: a file that tells which one it is, and the
/// folder beside it.
const SERVED: [(&str, &str); 13] = [
    ("svelte.config.js", "static"),
    ("angular.json", "public"),
    ("package.json", "public"),
    // Written before the package file at times.
    ("vite.config.ts", "public"),
    ("vite.config.js", "public"),
    ("next.config.ts", "public"),
    ("next.config.mjs", "public"),
    ("astro.config.mjs", "public"),
    ("nuxt.config.ts", "public"),
    ("artisan", "public"),
    ("manage.py", "static"),
    ("wwwroot/app.css", "wwwroot"),
    ("Program.cs", "wwwroot"),
];
/// The folder whose missing pictures the app looks for.
const PHOTOS: &str = "photos/";

fn kind(path: &str) -> String {
    path.rsplit_once('.').map_or("", |(_, e)| e).to_lowercase()
}

pub fn holds_links(path: &str) -> bool {
    KINDS.contains(&kind(path).as_str()) && !path.ends_with("kit.css") && !path.ends_with("kit.js")
}

/// Everything in the text that ends in `end` and could be an address.
fn addresses<'a>(text: &'a str, end: &str) -> Vec<&'a str> {
    let part = |c: char| c.is_ascii_alphanumeric() || "/._-~:%@${}".contains(c);
    let mut out = Vec::new();
    for (at, _) in text.match_indices(end) {
        let stop = at + end.len();
        if text[stop..].starts_with(|c: char| c.is_ascii_alphanumeric() || "._-".contains(c)) {
            continue;
        }
        let from = text[..at]
            .char_indices()
            .rev()
            .take_while(|(_, c)| part(*c))
            .last()
            .map_or(at, |(i, _)| i);
        out.push(&text[from..stop]);
    }
    out
}

/// The nearest folder, from the one of `path` upwards, for which `is` holds.
fn above(path: &str, is: impl Fn(&str) -> bool) -> Option<String> {
    let mut dir = dir_of(path);
    loop {
        let begin = match dir {
            "" => String::new(),
            d => format!("{d}/"),
        };
        if is(&begin) {
            return Some(dir.to_string());
        }
        if dir.is_empty() {
            return None;
        }
        dir = dir_of(dir);
    }
}

/// The folder of the nearest framework from which files are served.
fn served(ws: &Workspace, path: &str) -> Option<String> {
    let found = SERVED.iter().filter_map(|(mark, folder)| {
        let dir = above(path, |d| ws.has_file(&format!("{d}{mark}")))?;
        let full = match dir.as_str() {
            "" => (*folder).to_string(),
            d => format!("{d}/{folder}"),
        };
        Some((dir.len(), full))
    });
    // The nearest one; of two in the same folder the first.
    found
        .fold(None, |best: Option<(usize, String)>, one| match best {
            Some(b) if b.0 >= one.0 => Some(b),
            _ => Some(one),
        })
        .map(|(_, full)| full)
}

/// The folder an address in this file starts from. A script's addresses start at its page.
fn base(ws: &Workspace, path: &str, link: &str, imported: bool) -> String {
    let page = above(path, |d| ws.has_file(&format!("{d}index.html")));
    if link.starts_with('/') {
        if let Some(folder) = served(ws, path) {
            return folder;
        }
        return page.unwrap_or_default();
    }
    let script = !matches!(kind(path).as_str(), "html" | "htm" | "css" | "scss");
    // A part of a framework is no page: what it names lies where the server looks for it.
    if script && !imported && !link.starts_with('.') && crate::agent::pages::needs_server(ws) {
        if let Some(folder) = served(ws, path) {
            return folder;
        }
    }
    match page.filter(|_| script && !imported) {
        Some(d) => d,
        None => dir_of(path).to_string(),
    }
}

fn place(ws: &Workspace, path: &str, link: &str, imported: bool) -> Option<String> {
    if link.contains(['$', '{', '}', '%']) || link.contains("//") {
        return None;
    }
    resolve(
        &base(ws, path, link, imported),
        link.trim_start_matches('/'),
    )
}

/// Where the parts of the kit belong that this file names.
pub fn parts(ws: &Workspace, path: &str, text: &str) -> Vec<String> {
    ["kit.css", "kit.js"]
        .into_iter()
        .flat_map(|name| {
            addresses(text, name)
                .into_iter()
                .filter(move |l| l.rsplit('/').next() == Some(name))
        })
        .filter_map(|l| place(ws, path, l, true))
        .collect()
}

/// Where the photos belong that this file names.
pub fn photos(ws: &Workspace, path: &str, text: &str) -> Vec<String> {
    addresses(text, ".jpg")
        .into_iter()
        .filter(|l| l.contains(PHOTOS))
        .filter_map(|l| place(ws, path, l, false))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_go_where_the_framework_serves_them() {
        let dir = std::env::temp_dir().join(format!("aureo-served-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("dir");
        let ws = Workspace::open(&dir.to_string_lossy());
        for f in [
            "web/package.json",
            "kit/package.json",
            "kit/svelte.config.js",
            "net/Program.cs",
            "early/vite.config.ts",
            "net/client/package.json",
            "django/manage.py",
            "plain/index.html",
        ] {
            ws.write(f, "x").expect("write");
        }
        let of = |path: &str| photos(&ws, path, "src=\"/photos/hall.jpg\"").pop();
        for (path, there) in [
            ("web/src/App.tsx", "web/public/photos/hall.jpg"),
            ("kit/src/routes/+page.svelte", "kit/static/photos/hall.jpg"),
            (
                "net/Components/Pages/Home.razor",
                "net/wwwroot/photos/hall.jpg",
            ),
            ("net/Data/Seed.cs", "net/wwwroot/photos/hall.jpg"),
            (
                "net/client/src/App.tsx",
                "net/client/public/photos/hall.jpg",
            ),
            (
                "django/shop/templates/a.html",
                "django/static/photos/hall.jpg",
            ),
            ("early/src/App.tsx", "early/public/photos/hall.jpg"),
            ("plain/js/app.js", "plain/photos/hall.jpg"),
        ] {
            assert_eq!(of(path).as_deref(), Some(there), "{path}");
        }
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn addresses_end_where_they_end() {
        let text = "href=\"a/kit.css\" 'kit.css.map' url(../b/kit.css) my-kit.css";
        assert_eq!(
            addresses(text, "kit.css"),
            ["a/kit.css", "../b/kit.css", "my-kit.css"]
        );
    }
}
