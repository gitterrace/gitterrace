//! Table cells for the narrow layout, which hides the header row.

use pulldown_cmark::{CowStr, Event, Tag, TagEnd};

use crate::site::docs::esc;

/// `events` with each body cell of a table written as `<td data-label="<its column header>">`, so
/// the narrow layout, which hides the header row, can show the column name beside the value.
/// A column's alignment is dropped: the frame allows no `style` attribute.
pub(super) fn label_cells(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    let mut out = Vec::with_capacity(events.len());
    let mut heads: Vec<String> = Vec::new();
    let (mut in_head, mut col) = (false, 0);
    for ev in events {
        match ev {
            Event::Start(Tag::Table(a)) => {
                heads.clear();
                out.push(Event::Start(Tag::Table(a)));
            }
            Event::Start(Tag::TableHead) => {
                in_head = true;
                col = 0;
                out.push(ev);
            }
            Event::End(TagEnd::TableHead) => {
                in_head = false;
                out.push(ev);
            }
            Event::Start(Tag::TableRow) => {
                col = 0;
                out.push(ev);
            }
            Event::Start(Tag::TableCell) if in_head => {
                heads.push(String::new());
                out.push(Event::Html(CowStr::from("<th>")));
            }
            Event::Start(Tag::TableCell) => {
                let label = heads.get(col).map_or("", String::as_str);
                out.push(Event::Html(CowStr::from(format!("<td data-label=\"{}\">", esc(label)))));
            }
            Event::End(TagEnd::TableCell) => {
                col += 1;
                out.push(ev);
            }
            Event::Text(ref t) | Event::Code(ref t) if in_head => {
                if let Some(h) = heads.last_mut() {
                    h.push_str(t);
                }
                out.push(ev);
            }
            ev => out.push(ev),
        }
    }
    out
}
