//! SVG images in an export. The copy never ships an SVG file (a static host serves it without
//! the sandbox, see `Allowed::allows`), but an SVG an `<img>` or `<source>` loads cannot run
//! scripts: a browser renders an image in secure static mode. So each such reference to a
//! repository SVG is replaced by the image's bytes as a `data:` URL, which the page policy
//! (`img-src 'self' data:`) allows. A README logo then shows in the copy as it does served.

use axum::{Router, http::StatusCode};

use crate::export::relative::Hits;
use crate::export::write::fetch;

/// Largest SVG embedded, in bytes: each copy is repeated in every page that shows it. Not
/// configurable: a bigger one keeps its link, so the cap only bounds page size.
const MAX_SVG: usize = 256 * 1024;
/// The tags through which an element loads a picture.
const IMAGE_TAGS: [&str; 3] = ["<img ", "<source ", "<image "];

/// `html` with every image reference to a repository SVG replaced by its `data:` URL. A
/// reference the router does not answer, or one over [`MAX_SVG`], stays as it was, and the
/// unlink pass drops it like any other link the copy cannot serve.
pub(super) async fn embed_svgs(router: &Router, html: &str) -> anyhow::Result<String> {
    // Nothing to embed on most pages: answer them with one search, not a rebuild.
    if !html.contains(".svg") {
        return Ok(html.to_owned());
    }
    let mut out = String::with_capacity(html.len());
    let mut tags = Hits::new(html, &IMAGE_TAGS);
    let mut done = 0;
    while let Some((at, _)) = tags.first() {
        let end = html[at..].find('>').map_or(html.len(), |e| at + e + 1);
        out.push_str(&html[done..at]);
        out.push_str(&embed_in_tag(router, &html[at..end]).await?);
        done = end;
        tags.skip_to(end);
    }
    out.push_str(&html[done..]);
    Ok(out)
}

async fn embed_in_tag(router: &Router, tag: &str) -> anyhow::Result<String> {
    let mut out = tag.to_owned();
    for attr in [" src=\"", " srcset=\"", " href=\""] {
        let Some(at) = out.find(attr) else { continue };
        let start = at + attr.len();
        let Some(len) = out[start..].find('"') else { continue };
        let url = out[start..start + len].to_owned();
        if let Some(data) = svg_data(router, &url).await? {
            out.replace_range(start..start + len, &data);
        }
    }
    Ok(out)
}

/// The `data:` URL of the repository SVG `url` names, if it is one the router serves.
async fn svg_data(router: &Router, url: &str) -> anyhow::Result<Option<String>> {
    let path = url.replace("&amp;", "&");
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let local = crate::export::relative::repo_local(path);
    if !local.starts_with("/raw/") || !path.to_ascii_lowercase().ends_with(".svg") {
        return Ok(None);
    }
    let (status, _, body) = fetch(router, &gitterrace_git::percent_decode(path)).await?;
    if status != StatusCode::OK || body.len() > MAX_SVG {
        return Ok(None);
    }
    let b64 = gitterrace_actions::base64(&body, gitterrace_actions::Base64::Standard);
    Ok(Some(format!("data:image/svg+xml;base64,{b64}")))
}

#[cfg(test)]
mod tests {
    use super::IMAGE_TAGS;
    use crate::export::relative::Hits;

    #[test]
    fn finds_every_image_element_and_nothing_else() {
        let first = |s| Hits::new(s, &IMAGE_TAGS).first().map(|(a, _)| a);
        assert_eq!(first("<p><img src=x>"), Some(3));
        assert_eq!(first("<picture><source srcset=x>"), Some(9));
        assert_eq!(first("<a href=\"/raw/HEAD/a.svg\">"), None);
    }
}
