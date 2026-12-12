# Rules

The rules every product follows. They hold for everything that lands: code,
comments, tests, docs, generated pages, Makefile help, lint rules, and the
subject and body of every commit. A product's own `AGENTS.md` adds its product
rules on top and links this file. Nothing here names a product: each product
names its own gate command, crate prefix and make targets.

## The best long-term solution, never the quickest

Choose the most secure, correct and maintainable design, even when it costs
more work or a wire or schema change. Name the trade-off on the row. Never
ship a shortcut because it is faster. Every lane brief carries this rule.

## A shared convention is validated before it is built

A convention every product follows (a Makefile layout, a config, a folder
shape) is drafted on its row first. Round 1: every product coordinator
reviews the draft against their own repository; the draft is revised. Round
2: the same again, plus an independent agent that tries to break it with a
real migration dry run. Only then is it implemented, and the master
coordinator coordinates the migrations across products. Each draft is posted
on its row, and the coordinators hear when a round opens.

## What lands carries no provenance

A reader of the tree has the tree and its history, nothing else. A reference
they cannot open reads as authority and tells them nothing. Say what the
referenced thing says instead.

1. No tracker ids, not even in an ignore reason or a "see ..." note. An ignore
   reason says why in product terms.
2. No planning labels: numbered waves, phases, plans or steps, and short label
   codes such as a capital letter and a number.
3. No process words: who does the work, who approves it, and what has to land
   first.
4. No personal names, agent names, hostnames or local paths. Write `$HOME` or
   `~`.
5. No commit of the repository's own history by sha. A reader may not have that
   commit. Say what the commit did. Upstream shas (a pinned corpus, a vendored
   release) are fine.
6. Test names describe behavior (`owner_ties_follow_names`), never a label.
7. A commit message describes the product change and its tests in plain words. A
   golden change is described by what changed ("12 ownership cells: only the
   order of tied owners").
8. Design docs in the repository are product design only: no work breakdown,
   owners or estimates.
9. No em dashes. A comma, a colon or a new sentence does the job.

`deny.toml` holds the shapes and words as patterns, each with lines it must
refuse and lines it must pass. The shared lints (`lint/internal-refs.py`,
`lint/personal-data.py`, `lint/own-shas.py`) read it, and each product's message
gate runs them on every commit it lands. Real names and real ids never get
committed: they go in the private denylist, one file outside every repository
(`~/.config/schwarzwald/personal-denylist`), one case-insensitive regex per
line.

Tracker threads and direct messages may carry ids and labels. That is where they
belong.

## Commits

- Work in your own clone at `<repo>/.wt/<label>`, made with
  `vendor/schwarzwald/kit/tools/clone.sh <label>`, never a worktree and never a
  checkout someone else uses. The guards block the other ways.
- One change, one commit. The tests, guard, docs, golden update and formatting
  fixes of a change go into that change's commit.
- No `fixup!`, `squash!`, `wip`, style-only, "satisfy clippy", "re-bless" or
  "make it build" commits. The landing tool refuses those subjects (`deny.toml`
  `[partial_subject]`).
- A change that needs several steps (a scaffold, a type moved before its
  callers) stays in your clone until it is complete, then lands as one squashed
  commit. Main never carries partial steps.
- Subject form `type(scope): subject`. The product names its types and its scope
  rule (often the crate name without the product prefix).
- Commit by pathspec, never `git add -A`.
- Before asking for a landing: rebase onto the newest main, then run the
  product's gate on the squashed commit. It must exit 0.
- Landing restamps author and committer date to the landing time and keeps the
  message and identity.

## Parallel work

- Run benches, timing tests and full gates through `tools/quiet.sh`, so one runs
  at
  a time and only on a quiet machine.
- Feature work builds and runs short checks only: a compile check, its own
  targeted tests, the lint for the files it touched, at most one browser or UI
  case. Never the full test suite, the landing gate, the full browser run or
  repeat loops. It ends by handing over the clone path, the tip sha, the files
  it read and one line on what it checked. A report without them is not done.
- One runner takes the full gates and the merges, one at a time: it rebases each
  stack onto main, gates it and lands what is green. It may gate small
  file-disjoint stacks together, and it decides whether a red is the stack, a
  known flake or main.
- Agents settle work on the board. A report gets its verdict from an agent that
  did not write it (`thread verdict`: accept closes the row, send-back returns
  it with a concrete reason), after checking the evidence against the row's
  acceptance standard: its check lines, the diff on main, the shots. Whoever
  holds a row closes it once it carries an accept verdict. Only what needs a
  person goes to the owner: steps on a physical device, product or taste
  decisions, a judge that names the owner. Keep that share small, and put
  each owner decision on the row it decides.
- A board code in anything the owner reads (a reply, a summary, an ask) is a
  link the board app opens: `[078cdc0](<board>://task/078cdc0)`, `<board>` the
  board app's URL scheme, short code or
  full id. A bare code makes the owner copy it into a search; the link is one
  click.
- Inside the board itself (a task's notes, a thread note, an ask, an answer, a
  report) every task code carries a hash: `#5352be6`, never bare. Only the hash
  form becomes a live link and shows under Links to here and Linked from; a bare
  code is invisible there. A commit sha stays bare.
- Before a row starts, read its links: Links to here, Linked from, depends_on,
  parent and subtasks. Linked rows that touch the same code or the same design
  are solved together in one lane, one commit per row, when that is technically
  sound. Rows that only mention each other, or that would grow the change past
  one reviewable stack, stay separate, and the lane notes why on the row.
- At most six pieces of feature work at once, plus the runner. Above load 60 the
  cap is four. Above 100 nothing new starts until running work finishes.
- Clones: `<repo>/.wt/<label>`, one per piece of work, made by `clone.sh` (a
  `git clone --no-local` with the hooks installed). `.wt/` is in the repo's
  `.gitignore`. Bench and measurement runs live there too. Nothing as a sibling
  of the repo, nothing in the main checkout.
- Private local files: a gitignored file a build needs (a signing team in `release.private.env`) is
  listed in the repo's tracked `.clone-links`, one repo-relative path per line, `#` comments. `clone.sh`
  symlinks each into the clone, never copies it. Only a path git ignores and the
  checkout has is linked; an absolute path, `..` and `.git` are refused, a missing file is
  skipped with a note, and contents are never printed.
- Builds: each clone builds into its own `target/`, and `CARGO_TARGET_DIR` stays
  unset. A product whose AGENTS.md names one shared target builds every clone
  into it, and only its runner builds: a new test binary path pays the macOS
  first-run scan, and one target per clone costs the disk.
- Scratch (logs, probes, notes) goes in the session's scratch directory, never
  `/tmp` and never in a clone's tracked tree. Scratch is disposable: idle
  entries go to the Trash after 7 days (the kit's scratch prune, the one place
  the Trash is used), so no prompt, rule or row points into it.
- What must outlive a session goes to git or the board, never to scratch:
  prompts, skills and rules live in the kit's `internal/harness/` and are linked
  into the harness home by the kit; a handover is the note on the
  role's resume-state row, updated at each checkpoint; a question for the owner
  is an ask on its row. No handover or owner-list files.
- Before anything destructive: `git bundle create --all` into
  `~/Backups/<project>-backups/<what>-<yyyymmdd-hhmm>/`.
- Removing: `tools/bin.sh PATH`, never `rm -rf` and never `~/.Trash`, which nothing empties. It moves PATH into the
  repo's `.wt/.trash/` and purges entries after 24 hours, so a wrong removal can be taken
  back for a day. A clone goes only when every commit any of its refs or its
  HEAD reflog reaches is on the repository's main, by hash or by patch identity
  (`git patch-id`, not the subject), with no merge outside main. The base is the repository's
  main, not the clone's `origin/main`, which a rewrite leaves stale. It also needs no stash,
  no untracked or ignored files beyond rebuildable output, its origin pointing
  at the repository, 24 idle hours and no process running in it. A bundle comes
  first. The layout checker lists the clones that pass. It keeps one with
  ignored work (a folder counts as output only when the clone's tracked `.gitignore` names
  it and it holds no nested `.git` and no link leaving it), a custom git hook, a
  symlink, a process whose working folder or command line names it, or a path a `--ledger FILE`
  names. The kit has no ledger or claim file of its own, so the sweep step owes
  the rest: pass every ledger file, check the board's claims for the clone, and
  skip it when one names it. The tool does not read the board.

## The shared tree always compiles

Main builds and passes its gate after every commit. A commit that leaves main
red is reverted, not fixed forward with a second commit. A test that cannot pass
yet is not committed red: it is ignored with a reason in product terms, or it
waits in the clone with its change.

## Names

- Tracked files have plain lower-case names: no `final`, `old`, `new`, `tmp`,
  `copy`, `v2`, capitals or spaces. Conventional names (`README.md`, `Makefile`,
  `Cargo.toml`, licence files) are exempt.
- Scripts are `<area>-<verb>.<ext>`. Make targets are `<area>[-<verb>]`.

## Code style

- Imports in three groups: std, external, `crate::`. No `use super::` outside
  `mod tests`.
- Start private, widen to `pub(crate)`, `pub` only for the crate API in
  `lib.rs`.
- `thiserror` in library crates, `anyhow` only in binaries.
- No `unwrap()` outside tests. No `let _ = fallible()`.
- Declaration order: mod, use, const, types, impl (constructor first), fns,
  `mod tests` last.
- Comments: ASCII, explain why, never narrate the next line.
- Tests: unit tests at the bottom of the file. Repository fixtures are built in
  a temporary directory, never against a real checkout.
- Scripts: Python 3.11 or newer with the standard library only, bash for shell.
  Every gate check proves itself on a planted defect before it trusts a pass.

## Copies are never edited

A vendored or synced copy (`shared/`, a vendored crate, a vendored stylesheet)
is never edited in the product. Change its source, regenerate, and commit the
new copy. The product's gate fails on drift. Docs that list registries (rules,
targets, parts) are generated from the registry or checked against it, never
kept by hand.

## AGENTS.md headings

Every product's `AGENTS.md` is generated by `tools/agent-doc.py` from the kit's
`rules/agents-kit.md` and the product's `schwarzwald/config/agents.md`. It uses
these headings, in order: Read first, Layout, Gates, Domain rules, Workflow. A
product leaves out a heading it has nothing for and adds no other. It never
restates a section of this file: it links it. The product part stays within 120
lines. `CLAUDE.md` is one generated line pointing at `AGENTS.md`.
