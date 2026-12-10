//! Checks over the footer of the built docs pages.

use crate::site::built::footer_of;
use crate::site::tests::generated;

/// The class this guards: a docs page whose footer lost the kit's shape (the brand column, then
/// the link columns with Legal last), repeats a link, or puts the page's own source link
/// anywhere but right after the version in the brand column. `site-frame.py` checks the
/// rest of the shape on the built site.
#[test]
fn the_docs_footer_is_brand_then_columns_with_edit_after_version_and_legal_last() {
    let (pages, _) = generated();
    let mut seen = 0;
    for (path, html) in pages.iter().filter(|(p, _)| p.starts_with("docs/")) {
        let foot = footer_of(html).unwrap_or("");
        let (brand, cols) = foot.split_once("<nav class=\"cols\"").unwrap_or_default();
        assert!(brand.contains("<div class=\"brandcol\">"), "{path}: {foot}");
        let legal = cols.rsplit_once("<div class=\"col").map_or("", |c| c.1);
        assert!(legal.starts_with(" legal\">") && legal.contains("/legal/"), "{path}: {cols}");
        assert!(!brand.contains("/legal/"), "{path}: a legal link in the brand column");
        let hrefs = crate::site::attrs(foot, "href");
        let mut once = hrefs.clone();
        once.sort_unstable();
        once.dedup();
        assert_eq!(hrefs.len(), once.len(), "{path}: a link twice");
        if brand.contains("class=\"edit\"") {
            seen += 1;
            let links: Vec<&str> = brand.split("<a ").skip(1).collect();
            let version = links.iter().position(|l| l.starts_with("class=\"version\""));
            let edit = links.iter().position(|l| l.starts_with("class=\"edit\""));
            assert!(version.zip(edit).is_some_and(|(v, e)| e == v + 1), "{path}: {brand}");
        }
    }
    assert!(seen > 0, "no docs page has an Edit link");
}
