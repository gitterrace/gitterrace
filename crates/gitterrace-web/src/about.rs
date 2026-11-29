//! The "about" documents of a tree (README, licence, security policy and so on), shown as tabs
//! in the card under the file list. Which files count is decided here and nowhere else.

use gitterrace_git::{TreeEntry, TreeEntryKind};

use crate::dochead::{DocAction, DocHead, DocTab};
use crate::{fmt, markdown};

/// The kinds, in tab order: slug, label, and the upper-case stems in order of preference.
const KINDS: [(&str, &str, &[&str]); 6] = [
    ("readme", "README", &["README"]),
    ("license", "LICENSE", &["LICENSE", "LICENCE", "COPYING"]),
    ("contributing", "CONTRIBUTING", &["CONTRIBUTING"]),
    ("security", "SECURITY", &["SECURITY"]),
    ("conduct", "CODE OF CONDUCT", &["CODE_OF_CONDUCT"]),
    ("changelog", "CHANGELOG", &["CHANGELOG"]),
];
const EXTS: [&str; 4] = [".md", ".markdown", ".txt", ""];

/// One present document: the kind's slug and label, and the file name inside the tree.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Doc {
    pub(crate) slug: &'static str,
    pub(crate) label: &'static str,
    pub(crate) file: String,
}

/// The card: its header (the tab row, or the label when one document is present) and the
/// active document.
pub(crate) struct About {
    pub(crate) head: DocHead,
    pub(crate) html: String,
    pub(crate) markdown: bool,
    /// The document's path in the repo, so marked prose maps to its source lines.
    pub(crate) file: String,
}

/// Preference of `name` for a kind: (stem, extension, not upper-case), lower is better.
fn rank(name: &str, stems: &[&str]) -> Option<(usize, usize, bool)> {
    let upper = name.to_ascii_uppercase();
    EXTS.iter().enumerate().find_map(|(e, ext)| {
        let stem = upper.strip_suffix(&ext.to_ascii_uppercase())?;
        let s = stems.iter().position(|k| *k == stem)?;
        Some((s, e, name != upper))
    })
}

/// The present documents among `entries` (one directory), in tab order. Only regular files
/// count: a folder or symlink called LICENSE is ignored.
pub(crate) fn find(entries: &[TreeEntry]) -> Vec<Doc> {
    KINDS
        .iter()
        .filter_map(|(slug, label, stems)| {
            entries
                .iter()
                .filter(|e| e.kind == TreeEntryKind::File)
                .filter_map(|e| Some((rank(&e.name, stems)?, &e.name)))
                .min()
                .map(|(_, name)| Doc { slug, label, file: name.clone() })
        })
        .collect()
}

/// Where a tab of the about card leads. Served, `?doc=` reloads the page on the card (`#about`
/// lands the reload on it, not the top). Exported, the first document is the page and the rest
/// are their files' pages.
fn tab_href(exporting: bool, first: bool, rev: &str, dir: &str, page: &str, d: &Doc) -> String {
    if !exporting {
        return fmt::href(&format!("{page}?doc={}#about", d.slug));
    }
    if first {
        return fmt::href(page);
    }
    let file = if dir.is_empty() { d.file.clone() } else { format!("{dir}/{}", d.file) };
    fmt::href(&format!("/blob/{}/{}", fmt::enc_seg(rev), fmt::enc_path(&file)))
}

/// Builds the card for `docs`, showing the one whose slug is `want` (else the first). `page` is
/// the page's own path, to which `?doc=` is appended. `None` when there is no document.
pub(crate) fn card(
    a: &crate::app::App,
    id: &str,
    rev: &str,
    dir: &str,
    page: &str,
    docs: &[Doc],
    want: Option<&str>,
) -> Option<About> {
    let active = docs.iter().find(|d| Some(d.slug) == want).or_else(|| docs.first())?;
    let file = if dir.is_empty() { active.file.clone() } else { format!("{dir}/{}", active.file) };
    let is_md = std::path::Path::new(&active.file)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
        // Preview off: a Markdown document shows as its text, as a LICENSE does.
        && crate::features::on(gitterrace_config::Feature::MarkdownPreview);
    let mut outline = String::new();
    let html = match a.repo.blob(id, &file).ok().and_then(|b| b.text) {
        Some(t) if is_md => {
            let doc = markdown::render_doc(
                &t,
                markdown::Base::new(rev, dir)
                    .highlight(crate::views::Render::of(a).highlight_bytes),
            );
            outline = markdown::outline_menu(&doc.outline, true);
            doc.html
        }
        Some(t) => format!("<pre>{}</pre>", fmt::esc_text(&t)),
        None => "<p class=\"muted\">Too large or not text.</p>".to_owned(),
    };
    // A static copy ignores a query, so there a tab names a page that exists: the first
    // document is the page itself, any other its file's page.
    let exporting = a.env.exporting();
    let tabs = if docs.len() > 1 {
        docs.iter()
            .enumerate()
            .map(|(i, d)| DocTab {
                href: tab_href(exporting, i == 0, rev, dir, page, d),
                label: d.label,
                on: d.slug == active.slug,
            })
            .collect()
    } else {
        Vec::new()
    };
    Some(About {
        head: DocHead {
            title: active.label.to_owned(),
            tabs,
            outline,
            actions: vec![DocAction {
                label: "Open file",
                href: fmt::href(&format!("/blob/{}/{}", fmt::enc_seg(rev), fmt::enc_path(&file))),
            }],
            ..DocHead::default()
        },
        html,
        markdown: is_md,
        file,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, kind: TreeEntryKind) -> TreeEntry {
        TreeEntry { name: name.into(), kind, size: None }
    }

    #[test]
    fn fixed_order_case_insensitive_one_per_kind() {
        let f = TreeEntryKind::File;
        let docs = find(&[
            e("contributing.md", f),
            e("SECURITY.md", f),
            e("LICENSE.txt", f),
            e("LICENSE", f),
            e("Readme.markdown", f),
            e("README.txt", f),
            e("a.rs", f),
        ]);
        let got: Vec<_> = docs.iter().map(|d| (d.slug, d.file.as_str())).collect();
        assert_eq!(
            got,
            [
                ("readme", "Readme.markdown"),
                ("license", "LICENSE.txt"),
                ("contributing", "contributing.md"),
                ("security", "SECURITY.md"),
            ]
        );
    }

    #[test]
    fn folders_symlinks_and_submodules_are_ignored() {
        let docs = find(&[
            e("LICENSE", TreeEntryKind::Dir),
            e("SECURITY.md", TreeEntryKind::Symlink),
            e("CHANGELOG", TreeEntryKind::Submodule),
            e("README.md", TreeEntryKind::File),
        ]);
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].slug, "readme");
    }
}
