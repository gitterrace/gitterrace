//! The file page shows a Jupyter notebook as its cells beside the source, and a notebook that
//! does not parse as source alone.

use gitterrace_testkit::Fixture;

use crate::tests::get;

#[tokio::test]
async fn notebook_blob_renders_its_cells_beside_the_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let p = dir.path();
    let nb = r##"{"cells":[{"cell_type":"markdown","source":"# Hi"},
        {"cell_type":"code","source":"x = 1","outputs":[{"output_type":"display_data",
        "data":{"text/html":"<script>bad()</script>"}}]}]}"##;
    let _ = Fixture::init(p).write("a.ipynb", nb).write("b.ipynb", "{broken").commit("feat: nb");
    let app = crate::tests::new_app(p);
    let (s, body) = get(&app, "/blob/HEAD/a.ipynb").await;
    assert_eq!(s, 200);
    assert!(body.contains("class=\"nb-cell\""), "{body}");
    assert!(body.contains("data-pane=\"source\""));
    assert!(!body.contains("<script>bad"));
    let (s, body) = get(&app, "/blob/HEAD/b.ipynb").await;
    assert_eq!(s, 200);
    assert!(!body.contains("nb-cell"));
    assert!(body.contains("broken"), "{body}");
    assert!(body.contains("data-copyable"));
}
