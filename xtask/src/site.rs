//! `target/site/`: the website (landing page, docs, changelog and legal pages), built from the
//! repo's own sources (Cargo.toml facts, clap, the registries, `docs/why.md`, the brand SVGs, the
//! screenshots and the vendored theme). A fact is never typed here, and the site is never
//! tracked, so what `check` guards is always a fresh build.

use std::fmt::Write as _;
use std::path::Path;

use crate::facts::Workspace;
use crate::out::Out;
use crate::readme_agents_md;
use crate::site::frame::{Body, Site, page};
use anyhow::{Context as _, Result};

mod agents;
mod bar;
mod changelog;
mod diagram;
pub mod disk;
mod docnav;
mod docs;
mod fit;
mod frame;
mod guards;
mod landing;
pub mod legal;
mod search;
mod shots;
mod twins;

pub use landing::SHOTS;
pub(crate) use landing::sizes;
use shots::check_shots;

const FONTS: [(&str, &str); 3] = [
    ("fraunces", "fraunces-latin-wght-normal.woff2"),
    ("bricolage-grotesque", "bricolage-grotesque-latin-wght-normal.woff2"),
    ("jetbrains-mono", "jetbrains-mono-latin-wght-normal.woff2"),
];
/// The kit's site part, which `assets/site.css` bundles in the order the frame links it.
const KIT_FONTS_CSS: &str = include_str!("../../vendor/schwarzwald/kit/fonts/fonts.css");
const KIT_TOKENS_CSS: &str = include_str!("../../vendor/schwarzwald/kit/site/tokens/kandel.css");
const KIT_FRAME_CSS: &str = include_str!("../../vendor/schwarzwald/kit/site/frame.css");
/// Where `generate` writes the website, relative to the repo root.
pub const SITE_DIR: &str = "target/site";

/// The path of `rel` in the built site.
/// Every `attr="value"` of `html`, in order.
fn attrs<'a>(html: &'a str, attr: &str) -> Vec<&'a str> {
    let pat = format!(" {attr}=\"");
    html.split(&pat).skip(1).filter_map(|r| r.split_once('"').map(|v| v.0)).collect()
}

pub fn at(rel: &str) -> String {
    format!("{SITE_DIR}/{rel}")
}
const BRAND: [&str; 5] = ["logo-light", "logo-dark", "mark-light", "mark-dark", "mark"];
/// The two mailboxes of the site: the legal pages name `SUPPORT_EMAIL` for contact and rights
/// requests, and `SECURITY_EMAIL` for vulnerability reports, which is also `security.txt`'s
/// first Contact. The legal sources are Markdown, so a test holds their addresses to these.
pub(crate) const SUPPORT_EMAIL: &str = "support@gitterrace.dev";
pub(crate) const SECURITY_EMAIL: &str = "security@gitterrace.dev";

/// The site's own rules after the kit's frame in `site.css`: the landing's `x-` classes only.
const PAGE_CSS: &str = include_str!("../templates/site.css");

/// Whether `out` is a file of the built site rather than a tracked file.
pub fn is_site(out: &Out) -> bool {
    match out {
        Out::File { path, .. } | Out::Bytes { path, .. } => {
            path.strip_prefix(SITE_DIR).is_some_and(|p| p.starts_with('/'))
        }
        Out::Block { .. } | Out::Dir { .. } => false,
    }
}

/// Writes the site files of `outs` under `dest`, into an emptied `dest/SITE_DIR`, so no file of
/// an earlier build survives. Returns that dir.
pub fn build(dest: &Path, outs: Vec<Out>) -> Result<std::path::PathBuf> {
    let site = dest.join(SITE_DIR);
    match std::fs::remove_dir_all(&site) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(e).with_context(|| format!("emptying {}", site.display()));
        }
        _ => {}
    }
    let outs: Vec<Out> = outs.into_iter().filter(is_site).collect();
    crate::out::apply(dest, outs, crate::out::Mode::Write)?;
    Ok(site)
}

pub fn render(root: &Path, ws: &Workspace) -> Result<Vec<Out>> {
    let read = |rel: &str| -> Result<String> {
        std::fs::read_to_string(root.join(rel)).with_context(|| format!("reading {rel}"))
    };
    let pkg = ws.packages.get("gitterrace").context("package gitterrace")?;
    let mut outs = Vec::new();
    outs.push(Out::file(at("assets/site.css"), css()));
    for (dir, file) in FONTS {
        let path = format!("vendor/schwarzwald/kit/fonts/{dir}/{file}");
        let bytes = std::fs::read(root.join(&path)).with_context(|| format!("reading {path}"))?;
        outs.push(Out::bytes(at(&format!("assets/fonts/{dir}/{file}")), bytes));
        outs.push(Out::file(
            at(&format!("assets/fonts/{dir}-OFL.txt")),
            read(&format!("vendor/schwarzwald/kit/fonts/{dir}/OFL.txt"))?,
        ));
    }
    // Committed in docs/brand, so the built site links a file that exists. Under icons/, since
    // site/assets/*.png is the ignored, deploy-rendered link preview.
    let icon = "docs/brand/apple-touch-icon.png";
    let bytes = std::fs::read(root.join(icon)).with_context(|| format!("reading {icon}"))?;
    outs.push(Out::bytes(at("assets/icons/apple-touch-icon.png"), bytes));
    for name in BRAND {
        outs.push(Out::file(
            at(&format!("assets/{name}.svg")),
            read(&format!("docs/brand/{name}.svg"))?,
        ));
    }

    check_shots(root)?;
    outs.extend(shots::site_shots(root)?);

    let repo = &pkg.repository;
    let home = pkg.homepage.trim_end_matches('/');
    let log = read(docs::CHANGELOG)?;
    let version_href = changelog::version_href(&log, &pkg.version);
    let docs_list = docs::list(root)?;
    let site = Site {
        home,
        repo,
        name: &pkg.name,
        demo: &ws.demo,
        license: &pkg.license,
        version: &pkg.version,
        version_href: &version_href,
        line: &pkg.description,
        docs_list: &docs_list,
    };
    let pitch = pitch(&pkg.description)?;
    let h = landing::body(ws, &pitch, &docs::Links::new(repo), &read)?;
    let ld = format!(
        "<script type=\"application/ld+json\">{}</script>\n",
        agents::json_ld(pkg, &ws.targets)
    );
    outs.push(Out::file(
        at("index.html"),
        page(&site, &Body { desc: &pitch, inner: &h, head: &ld, ..Body::default() }),
    ));
    let (pages, paths, twins) = docs::pages(root, &site)?;
    outs.extend(search::outs(&site, &pages, &twins)?);
    outs.extend(pages);
    outs.extend(twins.iter().map(twins::Twin::out));
    let host = host_files(&site, &twins, &crate::security_expires::expires(&log)?, &outs);
    outs.extend(host);
    let sources = agents::sources(&twins);
    let dates = agents::lastmods(root, &sources.values().cloned().collect())?;
    outs.push(Out::file(at("sitemap.xml"), agents::sitemap(home, &paths, &sources, &dates)));
    outs.push(Out::file(at("llms.txt"), agents::llms(&site, &pitch, &twins)));
    outs.push(Out::file(at("llms-full.txt"), agents::llms_full(&site, &pitch, &twins)));
    Ok(version_assets(outs))
}

/// Every `/assets/<file>` a built page or stylesheet names gets `?v=` and the first hex of
/// the file's sha256. A new build of a changed file is a new URL, so `_headers` can keep
/// `/assets/*` a year without a page ever meeting a stale picture, font or stylesheet. The
/// absolute link-preview URL (`og:image`) is left alone: crawlers fetch it once, by name.
fn version_assets(outs: Vec<Out>) -> Vec<Out> {
    // Stylesheets name fonts, so they are versioned first: a stylesheet's own hash then covers
    // the bytes it is served with, and its URL changes when a font it names does.
    let fonts = sums(&outs);
    let outs: Vec<Out> = outs
        .into_iter()
        .map(|o| match o {
            Out::File { path, body } if has_ext(&path, "css") => {
                let body = versioned(&body, &fonts);
                Out::File { path, body }
            }
            other => other,
        })
        .collect();
    let all = sums(&outs);
    outs.into_iter()
        .map(|o| match o {
            // A page is fitted again: a version can push a line past the width.
            Out::File { path, body } if has_ext(&path, "html") => {
                let body = fit::fit(&versioned(&body, &all));
                Out::File { path, body }
            }
            other => other,
        })
        .collect()
}

/// The first 12 hex digits of each `/assets/` file's sha256, by its path under `assets/`.
fn sums(outs: &[Out]) -> std::collections::BTreeMap<String, String> {
    use sha2::Digest as _;
    let mut sums = std::collections::BTreeMap::new();
    for o in outs {
        let (path, bytes) = match o {
            Out::File { path, body } => (path, body.as_bytes()),
            Out::Bytes { path, body } => (path, body.as_slice()),
            Out::Block { .. } | Out::Dir { .. } => continue,
        };
        if let Some(rel) = path.strip_prefix(&format!("{SITE_DIR}/assets/")) {
            let sum = sha2::Sha256::digest(bytes);
            let hex = sum.iter().take(6).fold(String::new(), |mut h, b| {
                let _ = write!(h, "{b:02x}");
                h
            });
            sums.insert(rel.to_owned(), hex);
        }
    }
    sums
}

/// Whether `path` ends in `.ext`, in any case.
fn has_ext(path: &str, ext: &str) -> bool {
    Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// `body` with each `/assets/<file>` that `sums` knows followed by its `?v=`.
fn versioned(body: &str, sums: &std::collections::BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(body.len() + 256);
    let mut rest = body;
    while let Some(at) = rest.find("/assets/") {
        let start = at + "/assets/".len();
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || "-_./".contains(c)))
            .unwrap_or(rest.len());
        let file = &rest[..end];
        out.push_str(file);
        rest = &rest[end..];
        if let Some(v) = sums.get(file)
            && !rest.starts_with('?')
        {
            out.push_str("?v=");
            out.push_str(v);
        }
    }
    out.push_str(rest);
    out
}

/// The 404 page's text: where the reader likely meant to go.
const NOT_FOUND: &str = include_str!("../templates/not_found.html");

/// The sha256 CSP source of an inline script body.
fn csp_hash(body: &str) -> String {
    use base64::Engine as _;
    use sha2::Digest as _;
    let sum = sha2::Sha256::digest(body.as_bytes());
    format!("'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(sum))
}

/// The files the static host reads beside the page: response headers, the 404 page, the
/// crawler files and the security contact. The CSP is the kit's `csp.txt` narrowed to the
/// inline scripts some page in `pages` (or the 404) carries, by their hashes.
fn host_files(site: &Site, twins: &[twins::Twin], expires: &str, pages: &[Out]) -> Vec<Out> {
    let (home, repo, name) = (site.home, site.repo, site.name);
    let not_found = page(
        site,
        &Body {
            title: "Not found",
            desc: "There is no page at this address: the home page, the docs and the changelog.",
            path: "404.html",
            inner: NOT_FOUND,
            noindex: true,
            ..Body::default()
        },
    );
    let htmls = pages.iter().filter_map(|o| match o {
        Out::File { path, body } if has_ext(path, "html") => Some(body.as_str()),
        _ => None,
    });
    let csp = frame::header_policy(htmls.chain([not_found.as_str()]));
    let headers = format!(
        "\
# Generated by `cargo xtask generate` (xtask/src/site.rs). Do not edit.
/*
  Content-Security-Policy: {csp}
  X-Content-Type-Options: nosniff
  X-Frame-Options: DENY
  Referrer-Policy: strict-origin-when-cross-origin
  Strict-Transport-Security: max-age=63072000; includeSubDomains; preload
  Permissions-Policy: accelerometer=(), camera=(), geolocation=(), gyroscope=(), \
  magnetometer=(), microphone=(), payment=(), usb=()
  Cross-Origin-Opener-Policy: same-origin

/assets/*
  Cache-Control: public, max-age=31536000, immutable

/assets/og.png
  ! Cache-Control
  Cache-Control: no-cache
",
    ) + &twins::header_blocks(twins);
    vec![
        Out::file(at("_headers"), &headers),
        Out::file(at("_redirects"), redirects(repo, name)),
        Out::file(at("404.html"), not_found),
        Out::file(
            at("robots.txt"),
            format!("User-agent: *\nAllow: /\nSitemap: {home}/sitemap.xml\n"),
        ),
        Out::file(
            at(".well-known/security.txt"),
            format!(
                "Contact: mailto:{SECURITY_EMAIL}\n\
                 Contact: {repo}/security/advisories/new\n\
                 Policy: {repo}/blob/main/SECURITY.md\n\
                 Canonical: {home}/.well-known/security.txt\n\
                 Expires: {expires}\n\
                 Preferred-Languages: en\n"
            ),
        ),
    ]
}

/// `/install.sh` sends to the release's shell installer, so the one-liner never goes stale.
/// Workers static assets accept an external target in `_redirects`; 302 because "latest" moves.
fn redirects(repo: &str, name: &str) -> String {
    format!(
        "# Generated by `cargo xtask generate` (xtask/src/site.rs). Do not edit.\n/install.sh {} \
        302\n",
        readme_agents_md::installer_url(repo, name)
    )
}

/// The one pitch sentence: the package description, which the README, the landing page and the
/// meta description show. The README header draws it as outlined text, so generation fails when
/// `TAGLINE` in `xtask/src/tagline.rs` says something else.
fn pitch(desc: &str) -> Result<String> {
    crate::tagline::same_as(desc)?;
    Ok(desc.to_owned())
}

/// The one stylesheet every page loads, so a page stays one request: the kit's faces (their
/// files under `/assets/fonts/`, so each gets its `?v=`), the default theme's tokens and the
/// frame, in the order the frame links them, then the landing's own `x-` rules.
fn css() -> String {
    let fonts = KIT_FONTS_CSS.replace("url('", "url('/assets/fonts/");
    let all = format!("{fonts}\n{KIT_TOKENS_CSS}\n{KIT_FRAME_CSS}\n{PAGE_CSS}");
    format!(
        "/* Generated by `cargo xtask generate` from the kit's site part and \
         xtask/templates/site.css. Do not edit. */\n{}",
        gitterrace_web::minify_css(&all)
    )
}

#[cfg(test)]
mod built;
#[cfg(test)]
mod footer;
#[cfg(test)]
mod prose;
#[cfg(test)]
mod repo_links;
#[cfg(test)]
mod safety;
#[cfg(test)]
mod tests;
