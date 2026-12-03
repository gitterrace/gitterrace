use std::io;

use gitterrace_git::{SnapFile, Snapshot};

use super::{FILE, id_of};
use crate::Index;

fn snap(path: &str, text: &str) -> SnapFile {
    SnapFile {
        path: path.to_owned(),
        hash: gitterrace_git::content_id(text.as_bytes()),
        text: Some(text.as_bytes().to_vec()),
    }
}

/// A checkpoint of `files` whose scan was complete.
fn add(
    idx: &Index,
    files: &[SnapFile],
    head: &str,
    auto: bool,
    label: &str,
    cap: u64,
    now: i64,
) -> io::Result<(String, bool)> {
    let snap = Snapshot { files: files.to_vec(), files_omitted: false };
    let r = idx.checkpoint_add_report(&snap, head, auto, label, cap, now)?;
    Ok((r.id, r.is_new))
}

/// The files of checkpoint `id` with their copies, `None` for an unknown id.
fn files_of(idx: &Index, id: &str) -> io::Result<Option<Vec<SnapFile>>> {
    Ok(idx.checkpoint(id)?.map(|c| c.files))
}

fn open() -> io::Result<(tempfile::TempDir, Index)> {
    let tmp = tempfile::tempdir()?;
    let idx = Index::open_dir(tmp.path().join("gitterrace"))?;
    Ok((tmp, idx))
}

#[test]
fn a_checkpoint_round_trips_and_the_same_state_dedupes() -> io::Result<()> {
    let (_t, idx) = open()?;
    let files = [snap("a.txt", "one\n"), snap("b/c.txt", "two\n")];
    let (id, new) = add(&idx, &files, "abc", false, "first", 1 << 20, 100)?;
    assert!(new && id.starts_with("cp-") && id.len() == 15);
    let (again, new) = add(&idx, &files, "abc", true, "", 1 << 20, 200)?;
    assert_eq!((again.as_str(), new), (id.as_str(), false));
    let list = idx.checkpoint_list()?;
    assert_eq!(list.items.len(), 1);
    assert_eq!((list.items[0].files, list.items[0].created), (2, 100));
    assert!(list.bytes_used > 0);
    let back = files_of(&idx, &id)?.expect("known");
    assert_eq!(back, files);
    assert!(files_of(&idx, "cp-000000000000")?.is_none());
    Ok(())
}

#[test]
fn the_cap_drops_the_oldest_copies_and_keeps_their_names() -> io::Result<()> {
    let (_t, idx) = open()?;
    let mut ids = Vec::new();
    for i in 0..3 {
        // Random-looking text so zstd cannot shrink it below the cap.
        let mut x = 12_345_u32 + u32::try_from(i).unwrap_or(0);
        let text: String = (0..2000)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                char::from(b'a' + u8::try_from((x >> 16) % 26).unwrap_or(0))
            })
            .collect();
        ids.push(add(&idx, &[snap("f", &text)], "h", false, "", 3000, i64::from(i))?.0);
    }
    let list = idx.checkpoint_list()?;
    assert_eq!(list.items.len(), 3, "a dropped copy keeps its checkpoint");
    assert!(list.bytes_used <= 3000, "{}", list.bytes_used);
    let oldest = files_of(&idx, &ids[0])?.expect("kept");
    assert!(oldest[0].text.is_none() && !oldest[0].hash.is_empty());
    let newest = files_of(&idx, &ids[2])?.expect("kept");
    assert!(newest[0].text.is_some());
    Ok(())
}

#[test]
fn a_torn_tail_is_ignored_and_the_next_write_repairs_it() -> io::Result<()> {
    let (_t, idx) = open()?;
    let (id, _) = add(&idx, &[snap("a", "1\n")], "h", false, "", 1 << 20, 1)?;
    let path = idx.dir().join(FILE);
    let whole = std::fs::read(&path)?;
    let mut torn = whole.clone();
    torn.extend_from_slice(&whole[..whole.len() - 3]);
    std::fs::write(&path, &torn)?;
    assert_eq!(idx.checkpoint_list()?.items.len(), 1);
    assert!(files_of(&idx, &id)?.is_some());
    add(&idx, &[snap("b", "2\n")], "h", false, "", 1 << 20, 2)?;
    assert_eq!(idx.checkpoint_list()?.items.len(), 2);
    assert!(std::fs::read(&path)?.starts_with(&whole));
    Ok(())
}

#[test]
fn a_flipped_byte_in_a_copy_reads_as_a_gone_copy() -> io::Result<()> {
    let (_t, idx) = open()?;
    let (id, _) = add(&idx, &[snap("a", "hello hello hello\n")], "h", false, "", 1 << 20, 1)?;
    let path = idx.dir().join(FILE);
    let mut b = std::fs::read(&path)?;
    let last = b.len() - 1;
    b[last] ^= 0xff;
    std::fs::write(&path, &b)?;
    let files = files_of(&idx, &id)?.expect("header intact");
    assert!(files[0].text.is_none());
    Ok(())
}

#[test]
fn the_id_does_not_depend_on_file_order() {
    let a = [snap("a", "1"), snap("b", "2")];
    let b = [snap("b", "2"), snap("a", "1")];
    assert_eq!(id_of(&a, ""), id_of(&b, ""));
    assert_ne!(id_of(&a, ""), id_of(&[snap("a", "1"), snap("b", "3")], ""));
}

/// One hand-built frame: the way a planted log gets past the checksums.
fn frame(files: Vec<super::FileMeta>, blobs: &[u8]) -> io::Result<Vec<u8>> {
    let meta = super::Meta {
        id: "cp-planted00000".to_owned(),
        created: 1,
        head: "h".to_owned(),
        auto: false,
        label: String::new(),
        files,
        omitted: false,
        copies_omitted: 0,
        dropped: 0,
    };
    super::encode(&meta, blobs)
}

fn planted(idx: &Index, bytes: &[u8]) -> io::Result<std::path::PathBuf> {
    let path = idx.dir().join(FILE);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

fn file_with(copy: super::Copy) -> super::FileMeta {
    super::FileMeta { path: "a".to_owned(), hash: "x".to_owned(), copy: Some(copy) }
}

/// A fixed part that declares `blob_len` blob bytes after a one-byte header.
fn fixed_claiming(blob_len: u64) -> Vec<u8> {
    let hdr = b"{";
    let mut b = super::MAGIC.to_vec();
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&crc32fast::hash(hdr).to_le_bytes());
    b.extend_from_slice(&blob_len.to_le_bytes());
    b.extend_from_slice(hdr);
    b
}

#[test]
fn a_length_that_wraps_the_end_offset_is_damage_not_a_panic() -> io::Result<()> {
    let (_t, idx) = open()?;
    planted(&idx, &fixed_claiming(u64::MAX - 5))?;
    assert_eq!(idx.checkpoint_list()?.items.len(), 0);
    assert!(files_of(&idx, "cp-planted00000")?.is_none());
    Ok(())
}

#[test]
fn a_sparse_file_claiming_a_huge_blob_is_refused_before_any_allocation() -> io::Result<()> {
    let (_t, idx) = open()?;
    let claim = 3u64 << 30;
    let path = planted(&idx, &fixed_claiming(claim))?;
    let f = std::fs::OpenOptions::new().write(true).open(&path)?;
    f.set_len(super::FIXED + 1 + claim)?;
    drop(f);
    assert_eq!(idx.checkpoint_list()?.items.len(), 0);
    assert!(files_of(&idx, "cp-planted00000")?.is_none());
    Ok(())
}

#[test]
fn a_log_with_too_many_frames_lists_only_the_cap() -> io::Result<()> {
    let (_t, idx) = open()?;
    let one = frame(Vec::new(), &[])?;
    planted(&idx, &one.repeat(super::MAX_CHECKPOINTS + 50))?;
    assert_eq!(idx.checkpoint_list()?.items.len(), super::MAX_CHECKPOINTS);
    Ok(())
}

/// A damaged first frame: no checkpoint before the damage reads, so the log is not ours to
/// rewrite. The write refuses and both files stay as they were.
#[test]
fn a_damaged_first_frame_still_refuses_and_leaves_the_log_alone() -> io::Result<()> {
    let (_t, idx) = open()?;
    let bytes = fixed_claiming(u64::MAX);
    let path = planted(&idx, &bytes)?;
    let err = add(&idx, &[snap("a", "1\n")], "h", false, "", 1 << 20, 2).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert_eq!(std::fs::read(&path)?, bytes, "the user's bytes are not rewritten");
    assert!(!idx.dir().join(super::DAMAGED).exists(), "nothing moved aside");
    Ok(())
}

/// Damage after good frames: every whole checkpoint before it is kept through an add, a list
/// and a restore, and the damaged bytes move aside byte for byte, not dropped.
#[test]
fn a_damaged_tail_after_good_frames_moves_aside_and_every_checkpoint_stays() -> io::Result<()> {
    let (_t, idx) = open()?;
    let (one, _) = add(&idx, &[snap("a", "first\n")], "h", false, "one", 1 << 20, 1)?;
    let (two, _) = add(&idx, &[snap("b", "second\n")], "h", false, "two", 1 << 20, 2)?;
    let path = idx.dir().join(FILE);
    let good = std::fs::read(&path)?;
    // A header that fails its checksum: damage, not a write cut short.
    let mut tail = fixed_claiming(0);
    tail[8] ^= 0xFF;
    tail.extend_from_slice(b"rest of a frame this build cannot read");
    std::fs::write(&path, [good.as_slice(), &tail].concat())?;
    let (three, new) = add(&idx, &[snap("c", "third\n")], "h", false, "three", 1 << 20, 3)?;
    assert!(new);
    let kept = std::fs::read(idx.dir().join(super::DAMAGED))?;
    assert_eq!(kept, tail, "the damaged bytes are kept byte for byte");
    let ids: Vec<String> = idx.checkpoint_list()?.items.into_iter().map(|i| i.id).collect();
    assert_eq!(ids, [three.clone(), two.clone(), one.clone()]);
    for (id, path, text) in
        [(&one, "a", "first\n"), (&two, "b", "second\n"), (&three, "c", "third\n")]
    {
        let files = files_of(&idx, id)?.expect("listed checkpoint restores");
        assert_eq!(files[0].path, path);
        assert_eq!(files[0].text.as_deref(), Some(text.as_bytes()), "{id}");
    }
    Ok(())
}

/// A move a crash cut short left the same bytes aside: the next write goes on. Other bytes
/// there are another damage's, and the write refuses rather than overwrite them.
#[test]
fn a_second_damage_never_overwrites_the_bytes_already_moved_aside() -> io::Result<()> {
    let (_t, idx) = open()?;
    add(&idx, &[snap("a", "first\n")], "h", false, "", 1 << 20, 1)?;
    let path = idx.dir().join(FILE);
    let good = std::fs::read(&path)?;
    let aside = idx.dir().join(super::DAMAGED);
    std::fs::write(&path, [good.as_slice(), &[0xAB; 24]].concat())?;
    std::fs::write(&aside, [0xAB; 24])?;
    add(&idx, &[snap("b", "2\n")], "h", false, "", 1 << 20, 2)?;
    let now = std::fs::read(&path)?;
    std::fs::write(&path, [now.as_slice(), &[0xCD; 24]].concat())?;
    let err = add(&idx, &[snap("c", "3\n")], "h", false, "", 1 << 20, 3).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert_eq!(std::fs::read(&aside)?, [0xAB; 24], "the first damage is kept");
    assert_eq!(idx.checkpoint_list()?.items.len(), 2, "the readable frames still list");
    Ok(())
}

/// A frame cut short by a crash is a torn tail, not damage: the next write drops it without
/// moving anything aside.
#[test]
fn a_torn_tail_is_dropped_without_moving_anything_aside() -> io::Result<()> {
    let (_t, idx) = open()?;
    add(&idx, &[snap("a", "first\n")], "h", false, "", 1 << 20, 1)?;
    let path = idx.dir().join(FILE);
    let good = std::fs::read(&path)?;
    let torn = &fixed_claiming(1 << 10)[..];
    std::fs::write(&path, [good.as_slice(), torn].concat())?;
    add(&idx, &[snap("b", "2\n")], "h", false, "", 1 << 20, 2)?;
    assert!(!idx.dir().join(super::DAMAGED).exists());
    assert_eq!(idx.checkpoint_list()?.items.len(), 2);
    Ok(())
}

#[test]
fn copies_that_point_outside_their_blob_read_as_gone() -> io::Result<()> {
    let (_t, idx) = open()?;
    let z = zstd::bulk::compress(b"hello\n", 3)?;
    let ok = super::Copy { off: 0, len: z.len() as u64, size: 6, crc: crc32fast::hash(&z) };
    let wild = |off, len| super::Copy { off, len, ..ok.clone() };
    let files = vec![
        file_with(ok.clone()),
        file_with(wild(u64::MAX, 4)),
        file_with(wild(2, u64::MAX)),
        file_with(wild(0, super::MAX_COPY + 1)),
        file_with(wild(z.len() as u64, 1)),
    ];
    planted(&idx, &frame(files, &z)?)?;
    let got = files_of(&idx, "cp-planted00000")?.expect("header sound");
    let texts: Vec<bool> = got.iter().map(|f| f.text.is_some()).collect();
    assert_eq!(texts, [true, false, false, false, false]);
    Ok(())
}

#[test]
fn a_copy_that_unpacks_past_its_stated_size_or_the_cap_reads_as_gone() -> io::Result<()> {
    let (_t, idx) = open()?;
    let big = vec![b'a'; 100_000];
    let z = zstd::bulk::compress(&big, 3)?;
    let crc = crc32fast::hash(&z);
    let len = z.len() as u64;
    let lies = super::Copy { off: 0, len, size: 10, crc };
    let huge = super::Copy { off: 0, len, size: super::MAX_COPY + 1, crc };
    planted(&idx, &frame(vec![file_with(lies), file_with(huge)], &z)?)?;
    let got = files_of(&idx, "cp-planted00000")?.expect("header sound");
    assert!(got.iter().all(|f| f.text.is_none()));
    Ok(())
}

/// Text zstd cannot shrink, so a snapshot of a few of them is bigger than a small cap.
fn noise(seed: u32, n: usize) -> String {
    let mut x = seed;
    (0..n)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            char::from(b'a' + u8::try_from((x >> 16) % 26).unwrap_or(0))
        })
        .collect()
}

#[test]
fn the_first_checkpoint_keeps_within_the_cap_and_names_what_it_dropped() -> io::Result<()> {
    let (_t, idx) = open()?;
    let files: Vec<SnapFile> =
        (0..6).map(|i| snap(&format!("f{i}"), &noise(i + 1, 4000))).collect();
    let (id, _) = add(&idx, &files, "h", false, "", 3000, 1)?;
    let list = idx.checkpoint_list()?;
    assert!(list.bytes_used <= 3000, "{}", list.bytes_used);
    let back = files_of(&idx, &id)?.expect("kept");
    assert_eq!(back.len(), 6, "every path stays");
    assert!(back.iter().all(|f| !f.hash.is_empty()));
    assert!(back.iter().all(|f| f.text.is_none()), "a frame over the cap keeps no copy");
    Ok(())
}

#[test]
fn a_cap_stored_log_survives_a_lower_cap_unread_until_the_next_write() -> io::Result<()> {
    let (_t, idx) = open()?;
    let (id, _) = add(&idx, &[snap("a", "x\n")], "h", false, "", 1 << 20, 1)?;
    let before = std::fs::read(idx.dir().join(FILE))?;
    assert!(files_of(&idx, &id)?.is_some(), "a reader never deletes");
    assert_eq!(std::fs::read(idx.dir().join(FILE))?, before);
    Ok(())
}

#[test]
fn the_same_files_at_another_head_are_another_checkpoint() -> io::Result<()> {
    let (_t, idx) = open()?;
    let (one, _) = add(&idx, &[], "aaa", false, "", 1 << 20, 1)?;
    let (two, new) = add(&idx, &[], "bbb", false, "", 1 << 20, 2)?;
    assert!(new && one != two);
    assert_eq!(idx.checkpoint(&two)?.expect("kept").head, "bbb");
    Ok(())
}

/// Guard class: any state that matches an older frame but not the newest. The newest checkpoint
/// must be the state last saved, and the id returned must be the one the list shows first.
#[test]
fn returning_to_an_older_state_is_a_new_newest_checkpoint() -> io::Result<()> {
    let (_t, idx) = open()?;
    let a = [snap("f", "A\n")];
    let b = [snap("f", "B\n")];
    let (ida, _) = add(&idx, &a, "h", false, "", 1 << 20, 1)?;
    add(&idx, &b, "h", false, "", 1 << 20, 2)?;
    let (again, new) = add(&idx, &a, "h", false, "", 1 << 20, 3)?;
    assert!(new, "A after B is not nothing-changed");
    assert_eq!(again, ida);
    let list = idx.checkpoint_list()?;
    assert_eq!(list.items.len(), 3);
    assert_eq!((list.items[0].id.as_str(), list.items[0].created), (ida.as_str(), 3));
    let (_, new) = add(&idx, &a, "h", false, "", 1 << 20, 4)?;
    assert!(!new, "the same state as the newest still dedupes");
    Ok(())
}

#[test]
fn an_id_with_two_frames_reads_the_newest_one() -> io::Result<()> {
    let (_t, idx) = open()?;
    let a = [snap("f", "A\n")];
    let (id, _) = add(&idx, &a, "h", false, "", 0, 1)?;
    add(&idx, &[snap("f", "B\n")], "h", false, "", 1 << 20, 2)?;
    add(&idx, &a, "h", false, "", 1 << 20, 3)?;
    let back = files_of(&idx, &id)?.expect("kept");
    assert!(back[0].text.is_some(), "the old frame lost its copy, the newest has it");
    Ok(())
}

#[test]
fn a_checkpoint_remembers_that_its_file_list_was_cut() -> io::Result<()> {
    let (_t, idx) = open()?;
    let cut = Snapshot { files: vec![snap("a", "1\n")], files_omitted: true };
    let id = idx.checkpoint_add_report(&cut, "h", false, "", 1 << 20, 1)?.id;
    let (whole, _) = add(&idx, &[snap("b", "2\n")], "h", false, "", 1 << 20, 2)?;
    let flags: Vec<bool> = idx.checkpoint_list()?.items.iter().map(|c| c.files_omitted).collect();
    assert_eq!(flags, [false, true]);
    assert!(idx.checkpoint(&id)?.expect("kept").files_omitted);
    assert!(!idx.checkpoint(&whole)?.expect("kept").files_omitted);
    Ok(())
}

/// A log written before the field existed has no `omitted` and reads as complete.
#[test]
fn a_header_without_the_omitted_field_reads_as_complete() {
    let m: super::Meta = serde_json::from_str(
        r#"{"id":"cp-x","created":1,"head":"h","auto":false,"label":"","files":[]}"#,
    )
    .expect("parse");
    assert!(!m.omitted);
}

#[test]
fn a_long_unicode_label_is_cut_to_200_characters_at_the_index() -> io::Result<()> {
    let (_t, idx) = open()?;
    let long = "\u{e9}\u{1f600}".repeat(150);
    add(&idx, &[snap("a.txt", "one\n")], "abc", false, &long, 1 << 20, 100)?;
    let label = &idx.checkpoint_list()?.items[0].label;
    assert_eq!(label.chars().count(), 200);
    assert!(long.starts_with(label.as_str()));
    Ok(())
}

#[test]
fn the_label_limit_is_defined_once() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let api = std::fs::read_to_string(root.join("gitterrace-api/src/core/checkpoints.rs"))
        .unwrap_or_default();
    assert!(!api.contains("take("), "the api must pass labels through to the index limit");
    let own = std::fs::read_to_string(root.join("gitterrace-index/src/checkpoints.rs"))
        .unwrap_or_default();
    assert_eq!(own.matches("take(MAX_LABEL)").count(), 1);
    assert_eq!(own.matches("take(200)").count(), 0);
}

/// Bytes zstd cannot shrink.
fn incompressible(seed: u64, n: usize) -> Vec<u8> {
    let mut x = seed | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

#[test]
fn an_incompressible_copy_at_the_size_limit_reads_back() -> io::Result<()> {
    let (_t, idx) = open()?;
    let bytes = incompressible(7, super::MAX_COPY as usize);
    let file = SnapFile {
        path: "blob.txt".to_owned(),
        hash: gitterrace_git::content_id(&bytes),
        text: Some(bytes),
    };
    let (id, _) = add(&idx, std::slice::from_ref(&file), "h", false, "", 1 << 30, 1)?;
    assert!(idx.checkpoint_list()?.items[0].bytes > super::MAX_COPY);
    assert_eq!(files_of(&idx, &id)?.expect("known"), [file]);
    Ok(())
}

#[test]
fn the_cumulative_header_bound_is_met_exactly_at_the_limit() {
    let half = super::MAX_HEADERS / 2;
    assert_eq!(super::cap::oldest_to_drop(&[half, half], super::MAX_HEADERS), 0);
    assert_eq!(super::cap::oldest_to_drop(&[half, half + 1], super::MAX_HEADERS), 1);
    assert_eq!(super::cap::oldest_to_drop(&[1, half, half], super::MAX_HEADERS), 1);
    assert_eq!(
        super::cap::oldest_to_drop(&[super::MAX_HEADERS + 1], super::MAX_HEADERS),
        0,
        "newest"
    );
}

/// A meta whose header is exactly `n` bytes: one path pads it.
fn meta_with_header(n: usize) -> super::Meta {
    let mut m = super::Meta {
        id: "cp-000000000000".to_owned(),
        created: 1,
        head: "h".to_owned(),
        auto: false,
        label: String::new(),
        files: vec![super::FileMeta { path: String::new(), hash: String::new(), copy: None }],
        omitted: false,
        copies_omitted: 0,
        dropped: 0,
    };
    let base = serde_json::to_vec(&m).map_or(0, |v| v.len());
    m.files[0].path = "p".repeat(n - base);
    m
}

#[test]
fn a_header_is_written_at_the_reader_limit_and_refused_one_byte_over() -> io::Result<()> {
    let (_t, idx) = open()?;
    let limit = super::MAX_HEADER as usize;
    let at = planted(&idx, &super::encode(&meta_with_header(limit), &[])?)?;
    let found = super::scan(&mut std::fs::File::open(at)?)?;
    assert!(!found.damaged && found.frames.len() == 1);
    let err = super::encode(&meta_with_header(limit + 1), &[]).expect_err("one over");
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    Ok(())
}

/// Guard class: a write that gives up stored user data (a checkpoint dropped for the header
/// budget, a copy skipped for the restore budget) says so in its result and in the list, so
/// no limit acts silently.
#[test]
fn a_header_budget_drop_is_reported_by_the_write_and_stays_in_the_list() -> io::Result<()> {
    let (_t, idx) = open()?;
    let small = super::Budgets { headers: 700, ..super::Budgets::with_cap(1 << 20) };
    let snap_of = |i: usize| Snapshot {
        files: vec![snap(&format!("f{i}.txt"), &format!("v{i}\n"))],
        files_omitted: false,
    };
    let mut dropped = 0;
    let mut ids = Vec::new();
    for i in 0..12 {
        let r = idx.checkpoint_add_with(&snap_of(i), "h", false, "", 1, small)?;
        dropped += r.dropped;
        ids.push(r.id);
    }
    assert!(dropped > 0, "the small budget must have forced a drop");
    let list = idx.checkpoint_list()?;
    assert!(!list.items.is_empty() && list.items.len() < 12);
    assert_eq!(list.items[0].id, ids[11], "the newest always stays");
    assert_eq!(list.dropped, dropped, "the list reports every checkpoint the writes dropped");
    assert_eq!(list.items.len() + list.dropped, 12, "nothing vanishes unaccounted");
    Ok(())
}

#[test]
fn a_restore_budget_omission_is_reported_by_the_write_and_the_list() -> io::Result<()> {
    let (_t, idx) = open()?;
    let small = super::Budgets { restore: 10, ..super::Budgets::with_cap(1 << 20) };
    let files = [snap("a.txt", "123456\n"), snap("b.txt", "abcdef\n"), snap("c.txt", "xy\n")];
    let snap = Snapshot { files: files.to_vec(), files_omitted: false };
    let r = idx.checkpoint_add_with(&snap, "h", false, "", 1, small)?;
    assert_eq!(r.copies_omitted, 1, "b.txt does not fit the budget of 10 bytes");
    assert_eq!(idx.checkpoint_list()?.items[0].copies_omitted, 1);
    let got = files_of(&idx, &r.id)?.expect("known");
    assert!(got[0].text.is_some() && got[1].text.is_none() && got[2].text.is_some());
    Ok(())
}

/// Saving the same state again answers the checkpoint already there, and with it what that one
/// left out: the reader is told the copies are missing whichever click made it.
#[test]
fn a_deduplicated_save_reports_what_the_kept_checkpoint_left_out() -> io::Result<()> {
    let (_t, idx) = open()?;
    let small = super::Budgets { restore: 10, ..super::Budgets::with_cap(1 << 20) };
    let files = [snap("a.txt", "123456\n"), snap("b.txt", "abcdef\n")];
    let snap = Snapshot { files: files.to_vec(), files_omitted: false };
    let first = idx.checkpoint_add_with(&snap, "h", false, "", 1, small)?;
    let again = idx.checkpoint_add_with(&snap, "h", false, "", 2, small)?;
    assert!(!again.is_new);
    assert_eq!(again.id, first.id);
    assert_eq!(again.copies_omitted, first.copies_omitted);
    assert_eq!(again.copies_omitted, 1);
    Ok(())
}

/// A checkpoint whose copies the byte cap strips keeps only names and hashes: the write says
/// how many copies it gave up, the first one and a later one alike.
#[test]
fn copies_the_byte_cap_strips_are_reported_by_the_write() -> io::Result<()> {
    let (_t, idx) = open()?;
    let big = "x".repeat(4096) + "\n";
    let tiny = super::Budgets::with_cap(16);
    let one = Snapshot { files: vec![snap("a.txt", &big)], files_omitted: false };
    let r = idx.checkpoint_add_with(&one, "h", false, "", 1, tiny)?;
    assert_eq!(r.copies_omitted, 1, "the first checkpoint lost its copy to the cap");
    let two =
        Snapshot { files: vec![snap("b.txt", &big), snap("c.txt", &big)], files_omitted: false };
    let r = idx.checkpoint_add_with(&two, "h", false, "", 2, tiny)?;
    assert_eq!(r.copies_omitted, 2, "a later checkpoint lost both to the cap");
    assert!(files_of(&idx, &r.id)?.expect("known").iter().all(|f| f.text.is_none()));
    assert_eq!(idx.checkpoint_list()?.items[0].copies_omitted, 2);
    Ok(())
}
