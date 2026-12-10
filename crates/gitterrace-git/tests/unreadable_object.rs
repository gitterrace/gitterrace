//! A revision that names an object the store cannot read is a store fault, not a missing name.

use std::fs;

use gitterrace_git::{Error, Repo};
use gitterrace_testkit::Fixture;

#[test]
fn an_unreadable_commit_object_reports_the_read_fault_not_a_missing_revision() {
    let tmp = tempfile::tempdir().expect("tmp");
    let f = Fixture::init(tmp.path()).write("a.txt", "a\n").commit("feat: one");
    let id = f.git(&["rev-parse", "HEAD"]);
    let id = id.trim();
    let loose = f.path().join(".git/objects").join(&id[..2]).join(&id[2..]);
    let mut perms = fs::metadata(&loose).expect("stat").permissions();
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "the test overwrites its own object"
    )]
    perms.set_readonly(false);
    fs::set_permissions(&loose, perms).expect("chmod");
    fs::write(&loose, b"not a zlib stream").expect("corrupt");
    let repo = Repo::discover(f.path()).expect("open");
    match repo.resolve(id) {
        Err(Error::Git(why)) => assert!(why.contains(&id[..2]), "{why}"),
        other => panic!("want a read fault, got {other:?}"),
    }
}

#[test]
fn an_absent_object_is_still_a_missing_revision() {
    let tmp = tempfile::tempdir().expect("tmp");
    let f = Fixture::init(tmp.path()).write("a.txt", "a\n").commit("feat: one");
    let repo = Repo::discover(f.path()).expect("open");
    let absent = "0123456789abcdef0123456789abcdef01234567";
    assert!(matches!(repo.resolve(absent), Err(Error::RevNotFound(_))));
}
