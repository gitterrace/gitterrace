//! README images in an export: every picture the served page shows, the copy shows too.

/// Class: an image a README embeds loses its picture in the copy. The served page loads it from
/// `/raw`; the copy must keep every `src` and `srcset` pointing at something it can show, a
/// written file or a `data:` URL, for raster and SVG images, under the repository prefix.
#[tokio::test]
async fn export_keeps_every_readme_image() {
    let dir = tempfile::tempdir().expect("tempdir");
    let readme = concat!(
        "<picture><source media=\"(prefers-color-scheme: dark)\" srcset=\"d.svg\">",
        "<img alt=\"logo\" src=\"l.svg\"></picture>\n\n",
        "<picture><source media=\"(prefers-color-scheme: dark)\" srcset=\"d.png\">",
        "<img alt=\"shot\" src=\"l.png\"></picture>\n\n![md](l.png)\n"
    );
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"/>";
    let fx = gitterrace_testkit::Fixture::init(&dir.path().join("r"))
        .write("README.md", readme)
        .write("l.svg", svg)
        .write("d.svg", svg);
    for png in ["l.png", "d.png"] {
        std::fs::write(fx.path().join(png), b"\x89PNG\r\n\x1a\n").expect("png");
    }
    let fx = fx.commit("docs: images");
    let out = dir.path().join("out");
    let scope = crate::export::scope_of(5, 64 * 1024, false);
    crate::export::export(&[fx.path().to_path_buf()], &out, &scope, None).await.expect("export");
    let page_dir = out.join("r/r/blob/HEAD/README.md");
    let page = std::fs::read_to_string(page_dir.join("index.html")).expect("README page");
    let body = page.split("md-pane").nth(1).expect("the rendered pane");
    let body = body.split("data-pane=\"source\"").next().unwrap_or(body);
    let mut seen = 0;
    for tag in body.split('<').filter(|t| t.starts_with("img ") || t.starts_with("source ")) {
        let url = ["src=\"", "srcset=\""]
            .iter()
            .find_map(|a| tag.split(a).nth(1).and_then(|v| v.split('"').next()))
            .unwrap_or_else(|| panic!("an image without a picture: <{tag}"));
        seen += 1;
        if url.starts_with("data:image/svg+xml;base64,") {
            continue;
        }
        assert!(page_dir.join(url).is_file(), "<{tag} names no written file");
    }
    assert_eq!(seen, 5, "{body}");
}
