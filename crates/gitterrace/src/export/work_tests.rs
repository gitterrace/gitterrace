//! Counted work, not timed work: the export's deterministic costs against a checked-in
//! baseline, and the two ways an O(n^2) scan shows in them.
//!
//! The scenarios run in a child process, this same test selected by name with a file to write
//! to, so another test's export in the parent process cannot move the process-wide counters.
//! The parent then judges the child's counts: against `schwarzwald/config/work-baseline.json`
//! (exact, `make work-baseline` rewrites it) and against the scaling bands, which need no
//! baseline and which an update refuses to bless.
//!
//! Built only with the `count-work` feature: `make work-check`.

mod check;
mod scenarios;

use std::path::Path;
use std::process::Command;

use crate::export::work_tests::check::{Counts, drift, flat, marginal, names};
use crate::export::work_tests::scenarios::{LINK_SIZES, PAGE_SIZES};

/// Where the child writes its counts. Set, the test is the child.
const OUT_VAR: &str = "TEST_WORK_OUT";

/// Set, the parent writes the baseline instead of comparing with it.
const UPDATE_VAR: &str = "TEST_WORK_UPDATE";

const TEST_NAME: &str = "counted_work_matches_the_baseline_and_scales_linearly";

const BASELINE: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../schwarzwald/config/work-baseline.json");

/// The clock the pages read, frozen (2024-02-27): no relative date changes with the day.
const NOW: &str = "1709000000";

/// The counts of a fresh child process running every scenario.
/// `tmp` is the child's temp root, or the process's own when `None`.
fn run_child(tmp: Option<&Path>) -> Counts {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("counts.json");
    let path = module_path!().split_once("::").map_or("", |(_, rest)| rest);
    let mut cmd = Command::new(std::env::current_exe().expect("this test binary"));
    if let Some(t) = tmp {
        cmd.env("TMPDIR", t);
    }
    let o = cmd
        .arg(format!("{path}::{TEST_NAME}"))
        .args(["--exact", "--test-threads=1", "--nocapture"])
        .env(OUT_VAR, &out)
        .env("GITTERRACE_TEST_NOW", NOW)
        // A saturated machine pauses the index build by design: the count is not about load.
        .env("TEST_INDEX_LOAD", "0")
        .output()
        .expect("run the child");
    assert!(
        o.status.success(),
        "the counting child failed:\n{}\n{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    serde_json::from_slice(&std::fs::read(&out).expect("the child's counts")).expect("counts")
}

fn read_baseline(path: &Path) -> Result<Counts, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// What the counts say is wrong with the work itself, whatever the baseline holds.
fn scaling(now: &Counts) -> Vec<String> {
    let pages = names("pages-", &PAGE_SIZES, "");
    let links = names("links-", &LINK_SIZES, "x");
    let mut out = marginal(now, &pages, "link_scan_steps", "pages_rendered");
    out.extend(marginal(now, &pages, "objects_read", "pages_rendered"));
    out.extend(flat(now, &links, "link_scan_steps", "bytes_scanned"));
    out
}

/// Guard class: work that is not what it was. Every count is exact, since none holds a clock, so
/// a changed count is a changed amount of work: a drift names the scenario and counter. And the
/// work per added page, and per byte of one page, stays flat as the repository and the page grow.
#[tokio::test]
async fn counted_work_matches_the_baseline_and_scales_linearly() {
    if let Some(out) = std::env::var_os(OUT_VAR) {
        let counts = scenarios::run().await;
        std::fs::write(out, serde_json::to_vec(&counts).expect("json")).expect("write counts");
        return;
    }
    let now = run_child(None);
    let mut problems = scaling(&now);
    let baseline = Path::new(BASELINE);
    if std::env::var_os(UPDATE_VAR).is_some() {
        assert!(
            problems.is_empty(),
            "the baseline is not written over growing work:\n{}",
            problems.join("\n")
        );
        let json = serde_json::to_string_pretty(&now).expect("json") + "\n";
        std::fs::write(baseline, json).expect("write the baseline");
        return;
    }
    match read_baseline(baseline) {
        Ok(base) => problems.extend(drift(&base, &now)),
        Err(e) => problems.push(format!("no baseline to compare with: {e}")),
    }
    assert!(
        problems.is_empty(),
        "counted work changed:\n{}\nIf the change is meant, run `make work-baseline` and commit \
         schwarzwald/config/work-baseline.json with the reason.",
        problems.join("\n")
    );
}

/// Guard class: a count that depends on where the run happens. The same scenarios under a short
/// and under a long temp root must count the same, so a path, a build stamp or any other host
/// string in a page cannot slip into the baseline. The parent compares nothing here with the
/// baseline: it is the second defect the baseline check cannot see, a host that drifts alone.
#[test]
fn counts_do_not_depend_on_the_root_the_run_lives_under() {
    if std::env::var_os(OUT_VAR).is_some() {
        return;
    }
    let base = tempfile::tempdir().expect("tempdir");
    let short = base.path().join("s");
    let long = base.path().join("a-much-longer-directory-name/with/several/segments/below/it");
    for d in [&short, &long] {
        std::fs::create_dir_all(d).expect("temp root");
    }
    let drifted = drift(&run_child(Some(&short)), &run_child(Some(&long)));
    assert!(drifted.is_empty(), "counts follow the root path:\n{}", drifted.join("\n"));
}

/// Guard class: a build stamp in a page. The banner of a counted run names a fixed version, so
/// the tag, sha and `-dirty` of the checkout it was built in cannot move a page's byte count.
#[test]
fn banner_of_a_counted_run_does_not_carry_the_build_stamp() {
    let page = crate::export::snapshot::mark_snapshot(b"<body>x</body>", "HEAD", None);
    let page = String::from_utf8_lossy(&page);
    assert!(page.contains("v0.0.0"), "the banner names the fixed version: {page}");
    assert!(
        !page.contains(env!("GITTERRACE_VERSION")) || env!("GITTERRACE_VERSION") == "v0.0.0",
        "the banner carries the build stamp: {page}"
    );
}
