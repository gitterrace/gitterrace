use axum::http::StatusCode;

use crate::tests::{fixture, get};
use crate::{Access, ENDPOINTS};

/// Class guard: an endpoint declared `Access::Local` is refused by a committed-only handle,
/// whatever it composes. The field is required, so a new endpoint cannot skip the declaration,
/// and a refactor that skips the helpers fails here.
#[tokio::test]
async fn every_endpoint_documented_as_public_refused_answers_403_on_a_public_handle() {
    let (d, s) = fixture();
    std::fs::write(d.path().join("a.txt"), "secret\n").expect("write");
    let s = s.committed_only();
    let mut checked = Vec::new();
    for e in ENDPOINTS.iter().filter(|e| e.access == Access::Local) {
        let (st, v) = get(&s, e.path).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{}: {v}", e.path);
        assert!(!v.to_string().contains("secret"), "{}", e.path);
        checked.push(e.path);
    }
    assert!(checked.contains(&"/work_state"), "{checked:?}");
    assert!(checked.contains(&"/worktree"), "{checked:?}");
}

/// The summary tells a reader what the field enforces: an endpoint says it is refused on a
/// public server exactly when it is `Access::Local`.
#[test]
fn summaries_name_a_public_refusal_exactly_for_local_endpoints() {
    for e in ENDPOINTS {
        assert_eq!(
            e.summary.contains("Refused on a public server"),
            e.access == Access::Local,
            "{}",
            e.path
        );
    }
}
