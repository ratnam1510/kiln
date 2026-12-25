//! The website kiln serves to a paired browser, built into the binary. Files live in `web/`.

macro_rules! files {
    ($($p:literal)*) => { &[$(($p, include_bytes!(concat!("../web/", $p)) as &[u8])),*] };
}

static FILES: &[(&str, &[u8])] = files! {
    "app.js"
    "dots.js"
    "fonts/Geist.woff2"
    "fonts/GeistMono.woff2"
    "icon.svg"
    "index.html"
    "mode.js"
    "net.js"
    "relay.js"
    "style.css"
    "talk.js"
    "theme.js"
    "tools.js"
};

/// A file by its URL path: its type and bytes.
pub fn get(path: &str) -> Option<(&'static str, &'static [u8])> {
    let name = match path {
        "/" => "index.html",
        p => p.strip_prefix('/')?,
    };
    let (_, body) = FILES.iter().find(|(n, _)| *n == name)?;
    let kind = match name.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    };
    Some((kind, body))
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_file_the_site_names_is_built_in() {
        assert!(super::get("/").unwrap().0.starts_with("text/html"));
        assert!(super::get("/../src/main.rs").is_none());
        // Whatever is on disk ships, and nothing else is reachable.
        let mut on_disk = Vec::new();
        let mut dirs = vec![std::path::PathBuf::from("web")];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() { dirs.push(p) } else if !e.file_name().to_string_lossy().starts_with(['.', '_']) { on_disk.push(p) }
            }
        }
        for p in &on_disk {
            assert!(super::get(&format!("/{}", p.strip_prefix("web").unwrap().display())).is_some(), "{} is not in src/web.rs", p.display());
        }
        assert_eq!(on_disk.len(), super::FILES.len());
    }

    /// Two things with one id: the page fills whichever comes first, and the other stays empty.
    #[test]
    fn no_id_is_used_twice() {
        let html = include_str!("../web/index.html");
        let mut seen = std::collections::HashSet::new();
        for id in html.split(" id=\"").skip(1).filter_map(|s| s.split('"').next()) {
            assert!(seen.insert(id), "{id} is used twice in web/index.html");
        }
    }
}
