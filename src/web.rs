//! The website kiln serves to a paired browser, built into the binary. Files live in `web/`.

macro_rules! files {
    ($($p:literal)*) => { &[$(($p, include_bytes!(concat!("../web/", $p)) as &[u8])),*] };
}

static FILES: &[(&str, &[u8])] = files! {
    "app.js"
    "fonts/FunnelDisplay.woff2"
    "fonts/FunnelSans.woff2"
    "fonts/JetBrainsMono.woff2"
    "icon.svg"
    "index.html"
    "land.js"
    "lands/aurora-day.webp"
    "lands/aurora-night.webp"
    "lands/beach-day.webp"
    "lands/beach-night.webp"
    "lands/city-day.webp"
    "lands/city-night.webp"
    "lands/dawn-day.webp"
    "lands/dawn-night.webp"
    "lands/dunes-day.webp"
    "lands/dunes-night.webp"
    "lands/dusk-day.webp"
    "lands/dusk-night.webp"
    "lands/ember-day.webp"
    "lands/ember-night.webp"
    "lands/jungle-day.webp"
    "lands/jungle-night.webp"
    "lands/night-day.webp"
    "lands/night-night.webp"
    "lands/peaks-day.webp"
    "lands/peaks-night.webp"
    "lands/sea-day.webp"
    "lands/sea-night.webp"
    "lands/storm-day.webp"
    "lands/storm-night.webp"
    "mode.js"
    "relay.js"
    "tools.js"
    "net.js"
    "obj/bowl.alpha.webp"
    "obj/bowl.day.webp"
    "obj/bowl.fire-bowl-approval.webp"
    "obj/bowl.fire-bowl-working.webp"
    "obj/bowl.moon.webp"
    "obj/bowl.raw.webp"
    "obj/cup.alpha.webp"
    "obj/cup.day.webp"
    "obj/cup.fire-cup-approval.webp"
    "obj/cup.fire-cup-working.webp"
    "obj/cup.moon.webp"
    "obj/jar.alpha.webp"
    "obj/jar.day.webp"
    "obj/jar.fire-jar-approval.webp"
    "obj/jar.fire-jar-working.webp"
    "obj/jar.moon.webp"
    "obj/kiln.alpha.webp"
    "obj/kiln.day.webp"
    "obj/kiln.fire-kiln.webp"
    "obj/kiln.moon.webp"
    "obj/pick.alpha.webp"
    "obj/pick.day.webp"
    "obj/pick.moon.webp"
    "obj/pick.spot-bowl.webp"
    "obj/pick.spot-cup.webp"
    "obj/pick.spot-jar.webp"
    "obj/pick.spot-vase.webp"
    "obj/rooms.alpha.webp"
    "obj/rooms.day.webp"
    "obj/rooms.fire-bowl-working.webp"
    "obj/rooms.fire-cup-approval.webp"
    "obj/rooms.fire-cup-working.webp"
    "obj/rooms.fire-jar-working.webp"
    "obj/rooms.fire-vase-working.webp"
    "obj/rooms.glazed.webp"
    "obj/rooms.moon.webp"
    "obj/vase.alpha.webp"
    "obj/vase.day.webp"
    "obj/vase.fire-vase-approval.webp"
    "obj/vase.fire-vase-working.webp"
    "obj/vase.moon.webp"
    "pieces/bowl-approval.webp"
    "pieces/bowl-done.webp"
    "pieces/bowl-idle.webp"
    "pieces/bowl-working.webp"
    "pieces/cup-approval.webp"
    "pieces/cup-done.webp"
    "pieces/cup-idle.webp"
    "pieces/cup-working.webp"
    "pieces/jar-approval.webp"
    "pieces/jar-done.webp"
    "pieces/jar-idle.webp"
    "pieces/jar-working.webp"
    "pieces/vase-approval.webp"
    "pieces/vase-done.webp"
    "pieces/vase-idle.webp"
    "pieces/vase-working.webp"
    "scene.js"
    "style.css"
    "talk.js"
    "theme.js"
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
