//! Fixture agent transcripts: a temp folder shaped like `~/.claude/projects` and the JSON lines
//! Claude Code writes, so a test never reads a real transcript folder.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tempfile::TempDir;

/// A session id of the shape the real ones have.
pub const SESSION: &str = "0b09390d-f2f7-4aa1-a5fa-2e5d656eb867";

/// A transcripts root in a temp folder, removed on drop.
pub struct Transcripts {
    dir: TempDir,
}

impl Default for Transcripts {
    fn default() -> Self {
        Self::new()
    }
}

impl Transcripts {
    pub fn new() -> Self {
        Self { dir: tempfile::tempdir().expect("temp transcripts root") }
    }

    /// The root a test hands to the reader.
    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    /// Writes `lines` as `<root>/<folder>/<session>.jsonl` and returns its path.
    pub fn write(&self, folder: &str, session: &str, lines: &[String]) -> PathBuf {
        let d = self.dir.path().join(folder);
        fs::create_dir_all(&d).expect("project folder");
        let p = d.join(format!("{session}.jsonl"));
        let mut text = lines.join("\n");
        text.push('\n');
        fs::write(&p, text).expect("transcript");
        p
    }
}

fn base(kind: &str, session: &str, cwd: &str, branch: &str, ts: &str) -> Value {
    json!({
        "type": kind, "sessionId": session, "cwd": cwd, "gitBranch": branch,
        "timestamp": ts, "isSidechain": false,
    })
}

/// A user prompt record.
pub fn user(session: &str, cwd: &str, branch: &str, ts: &str, text: &str) -> String {
    let mut v = base("user", session, cwd, branch, ts);
    v["message"] = json!({"role": "user", "content": text});
    v.to_string()
}

/// An assistant record holding one `Edit` tool call.
pub fn edit(session: &str, cwd: &str, branch: &str, ts: &str, path: &str, new: &str) -> String {
    let input = json!({"file_path": path, "old_string": "x", "new_string": new});
    tool(session, cwd, branch, ts, "Edit", &input)
}

/// An assistant record holding one `Write` tool call.
pub fn write_file(
    session: &str,
    cwd: &str,
    branch: &str,
    ts: &str,
    path: &str,
    content: &str,
) -> String {
    tool(session, cwd, branch, ts, "Write", &json!({"file_path": path, "content": content}))
}

fn tool(session: &str, cwd: &str, branch: &str, ts: &str, name: &str, input: &Value) -> String {
    let mut v = base("assistant", session, cwd, branch, ts);
    v["message"] = json!({
        "role": "assistant",
        "content": [{"type": "tool_use", "id": "t1", "name": name, "input": input}],
    });
    v.to_string()
}
