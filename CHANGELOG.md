# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

<!-- BEGIN GENERATED: unreleased -->
## [Unreleased]

### Added

- Put the site on the kit frame (header, footer, search, csp)
- lint: fail when release.yml drifts from the dist config
- release: compare the published binary with the runner's build
- site: adopt the kit bar with the docs list under the Docs link
- site: keep the landing page still when a view tab is clicked

### Changed

- web: the sign-in code format in its own module
- web: move overlay placement and the actions note poll out of app.js
- xtask: write the doc blocks from one table
- xtask: share one budget guard between bytes and requests
- Drop unused work::ENABLED
- index: keep the store fixes inside the conventions test
- Move three inline test modules out of line
- service: merge the start and stop command builders

### Fixed

- Name the footer test's values and raise the other-page budget for the kit
  scripts
- Use the kit's tracked-only file-length lint and sync the kit to 75a4d19
- Wrap the browser checks to the line cap and regenerate the changelog
- site: wrap the install lines on a phone instead of clipping them
- release: let a retag's hosted CI see the candidate tag
- release: keep a release run's RETAG out of the gate self-test
- web: add a lazy script only after the deferred scripts have run
- Answer browser-linux-run.sh --help before the lock and docker
- release: date a release by the day it is tagged, not the day its bump was
  committed
- web: make the file rail's "more files" a control that adds the rest
- git: report an unreadable object as a read fault, not a missing revision
- verify: clone over the git protocol for the Linux containers
- bench: refuse a busy machine in make bench, on Linux too
- web: guard gtLazy against app.js running after DOMContentLoaded
- web: diffs rail adds rows by section id and keeps the rename label
- site: count the legal pages against the docs budget
- web: a read-only tab says so and signs in with a code from the terminal
- web: draw the sign-in code uniformly, 60 bits from a fixed alphabet
- web: print the sign-in code after the pairing lock is released
- web: a server without a terminal prints no sign-in code
- web: clippy-clean the sign-in class tests
- web: a shipped binary ignores the sign-in test switch, the redeem route caps
  the code
- web: fold the sign-in script into app.js and list its routes as non-pages
- web: hold an #fN target when the page shrinks, not only when it grows
- web: ask the server-wide owner routes at the server root, not under /r/NAME
- web: put an #fN target back when the toolbar height is measured
- release: accept a released heading date corrected through release-dates
- web: put the sign-in bar after the skip link and map the owner routes
- web: let go of the #fN anchor once a live refresh holds the reader's place
- release: make release-identity compare against the runner's build
- site: keep the kit bar inside 320 px and read the viewport in the rail check
- ci: set third-party apt sources aside before the index refresh
- index: keep a cache set that still reads whole when a rebuild is asked for
- index: refuse a write after the lock wait when a newer build owns the cache
- index: bound the line-count cache so it cannot outgrow its own read limit
- scripts: keep git pagers out of the land and sweep scripts
- scripts: bundle and trash landed clones, never purge
- dev: copy the land-pass record home before the clone is swept
- lint: fail commits-check when ruff is missing for a touched .py file
- web: save the Actions form from a missing actions.toml
- lint: type the new lint helpers and wait on the find status
- lint: run the conventions test in commits-check for Rust changes
- scripts: make the bundle-or-keep step in sweep-run an if
- site: drop the 72 px find input stopgap under 360 px
- site: narrow each page's policy meta to the scripts it carries
- site: write the host header policy from the pages the site has
- make: scope harness-links to this repo and its clones

<!-- END GENERATED: unreleased -->

## [0.2.4] - 2026-12-09

### Added

- git: tell a .git made again from one a git command changed
- api: say when the API's repository handle went stale
- web: switch the agent session hints off with agent_trailers_enabled
- web: switch the Hot chip and file card off with insight_badges_enabled
- web: switch the review basket and its marks off with review_basket_enabled
- web: switch checkpoints and server-kept viewed marks off with
  checkpoints_enabled
- web: switch the review plan off with review_plan_enabled
- web: switch the diff toolbar and file rail off with diff_tools_enabled
- web: switch the commit and compare scope switch off with
  diff_scope_switch_enabled
- web: switch the Working tree chip off with worktree_chip_enabled
- api: switch the gitterrace:// resources off with mcp_resources_enabled
- dev: prune Actions caches only through a script that keeps the newest per
  prefix
- verify: act-check runs the browser checks in the Linux Playwright container
- release: hold a release on counted work, not on a timed bench
- config: add [agents] enabled and roots, off by default
- agents: add the crate with a bounded JSONL reader and redaction
- agents: read a Claude Code transcript into session metadata
- index: keep the transcript sessions in a checksummed sidecar
- index: link sessions to a commit by the lines it added
- api: serve the sessions of a commit over HTTP and MCP
- web: show the agent sessions of a commit on its page

### Changed

- config: move the repository overrides out of schema.rs
- web: build every menu, picker and dialog in one module inside app.js
- api: declare endpoint and tool access in a required typed field
- verify: move the no-runner job reader of push-check into push-lib
- xtask: write and check generated output with the kit's common::out

### Fixed

- web: reopen the repository and cache when .git is made again
- bench: take the index child's peak from its own report
- release: refuse a push of a crates/ change that land-check has not passed
- release: let a push through red hosted CI when its range proves the failing
  test fixed
- lint: run the shell linters at the versions CI pins
- bench: hold the /events client on a blocking socket
- deps: move gix to 0.91 and notify to 9 with the other cargo bumps
- index: rebuild caches now that large merges pair renames like git
- verify: refuse a main push without a Linux browser pass record
- web: return focus to the pressed control when a click leaves none
- browser: probe caffeinate only when webkit needs it and bound the probe
- site: name each table column in every cell on a narrow screen
- git: keep a repo id only once one was found
- scripts: a land-pass covers the tree, not only the commit sha
- deps: move off the yanked serde 1.0.229
- index: keep the last build steps when a refresh reads nothing

### Performance

- index: the index child reports its own peak in /api/progress
- git: keep the worktree view between requests while files are watched

### Changed behavior

- on a merge with more renames than the index's limit, an edited rename that
  keeps its file name now counts as a rename, as in git log -M, instead of a
  delete plus an add; the cache rebuilds once on upgrade.

## [0.2.3] - 2026-12-08

### Added

- release: list gitterrace in the MCP registry with one bundle per target
- site: serve markdown twins, llms.txt, JSON-LD and a dated sitemap
- lint: fail commits that hand-edit a GENERATED block in commits-check
- release: refuse a push while hosted CI on main is red or running
- web: show dropped checkpoints and skipped copies after taking one
- release: let the fix for a red main push with a logged run-id override
- web: switch a diff between this commit, the default branch and the working
  tree
- web: open diffs in full and count what folds in the bar
- web: mark the lines of open basket findings in the file view
- api: diff two checkpoints and pick a base by age
- api: resolve a gitterrace permalink over MCP and offer gitterrace:// resources
- site: break the landing pitch over a step and turn through real views
- site: put the views in the window bar and the hand-off on one row
- site: crop the reel to one thing a view, balance the hero and size the phone
- site: crop the reel to one thing a view, balance the hero and size the phone
- release: refuse a release whose benchmarks regress beyond the noise band
- web: show agent session trailers on the commit page
- config: render changed-behavior trailers in the changelog
- api: add the work_state tool and the continue_work prompt
- review: group the review plan into chapters with risk signals
- test: fail a browser case on an unexpected same-origin 4xx or 5xx
- web: sticky file rail beside commit and working tree diffs
- web: mark findings in blame and diff and follow edited lines
- verify: classify browser cases into behavior and pixel tiers
- web: open the review basket from the settings page
- release: let the gate waive the two bench steps with a logged reason

### Changed

- Keep one checkpoint label limit and drop repeated key checks
- actions: give selection kinds one shared string codec
- types: share one worktree scope enum across git, api and web
- scripts: read workflow jobs and make recipes from one lib
- bench: one bench cache path, one bench-lib import, drop a dead helper
- web: scan marked rows once and drop the DiffAt enum
- web: derive the picker's current checkpoint and drop the old-scan oracle
- web: pass the scope switcher a commit and base, not a page enum
- api: one cache-writable guard and one anchor to API shape
- actions: drop the unused Display and FromStr on Kind
- index: drop the checkpoint_add wrapper and the test-only checkpoint_files
- web: one DOM row cap and chapters computed once in the review panel
- web: drop the coupling section's min_support key, which no page link sets
- types: one repo id rule and link scheme for git, actions and api
- index: derive Default for KnowledgeRisk and RiskPerson
- index: one whole-history test for the owner passes, and plain chapter drafts
- index: one keep_best for the coupling cuts
- index: checkpoints strip copies through bare, and two tests that repeat a
  class test go
- index: one little-endian u32 and u64 reader for the segment, checkpoint and
  findings files
- index: share the write lock and the refuse wording across the user files
- index: move the checkpoint cap and trim into their own module
- git: fold the capped rename walk back into tree_changes
- api: build the plan tests' file row from the chapters fixture

### Fixed

- demo: mask home paths from old history before the leak check
- bench: keep speed-check logs in a private temp directory
- lint: pin pyright to python 3.11 so tomllib resolves on any python3
- lint: run the docs, python, changelog and ast-grep gates in commits-check
- launch: keep the ticket out of the opener argument when the handoff fails
- cache: refuse hard-linked files before appending private data
- index: keep review basket entries when a saved frame is damaged
- api: refuse a review note over the byte limit instead of cutting it
- web: count the review note in bytes and block a note over the limit
- index: refuse checkpoint frames the reader cannot read
- git: bound and report the commits walked since a checkpoint
- api: carry checkpoint baseline state into review plans
- web: read viewed marks through the page's own route
- web: apply viewed saves in the order the reader made them
- site: show one large screenshot on the landing page
- ci: install the aarch64 libc headers for the reproducible build
- bench: refuse a collapsed memory sample as a comparison baseline
- git: refuse hard-linked append targets on Windows
- index: bound checksum work when recovering a damaged review basket
- open: say owner access was not established when the launch handoff fails
- web: list every file the checkpoint comparison counts unchanged
- api: carry history_unreadable into review plans
- web: keep a newer viewed unmark from a late migration across tabs
- index: report checkpoints dropped for headers and copies skipped at restore
- git: bound the tree walk of a checkpoint comparison
- web: report dropped checkpoints and skipped copies after mark all viewed
- bench: give the idle CPU control three tries on a shared runner
- index: refuse to rewrite a viewed file that does not decode
- actions: refuse a leading dash from repo and root placeholders
- web: hold the warming guard over the related-root walk
- web: settle a lowered slot cap as busy slots return
- api: take API job slots through the shared Slots type
- index: keep a last frame with a bumped length through a basket rewrite
- web: keep raw-file memory reservations until canceled reads finish
- web: keep the Send to draft when copying fails
- actions: name a renamed repo by its served key in every source line
- release: name every failed run in the red CI override
- lint: keep commits-check alive on a commit that adds a binary file
- web: keep the review panel to its riskiest fifty files
- browser: bind repo-switch on a free port and fail one case, not the run
- web: space the Hot badge from the file name and make the truncation red cases
  bite
- web: mark each lazy script as run so checks stop racing its load
- test: wait for the lazy find script before the diff find case presses f
- browser: measure diff head pins from the sticky diff toolbar
- browser: lone-rows reads an author link beside a date as facts
- web: keep a crumb on the line of the slash before it
- web: let the page head row wrap so its actions never pass the window
- web: graph labels split a long unbroken name at the gutter edge, not clip it
- web: give buttons their measured half-pixel top pad back
- browser: inset-balance waits for the Send popup to finish fading in
- web: underline links in running text and muted blocks
- web: give the blame author link a 24px target
- test: stop each server and wait for its exit before a case removes its folders
- test: plant the text-spacing override through the CSSOM, not a style tag
- test: look for the commit actions trigger in the ids row where the page puts
  it
- test: wait for the other tab's mark to be drawn before the unmark click
- bench: gate timed phases on foreign CPU, not only load average
- test: wait for the lazy outline script before the filter help case closes it
- test: name the nodes behind a diff find layout shift
- web: reserve fixed boxes for the viewed toggle and the find status
- test: reach each button by Tab from the stop before it, not by Shift+Tab
- web: keep a diff file anchor in place while the files above it load
- web: let the find field shrink so the narrow diff toolbar keeps its
  placeholder
- web: keep a clicked rail row current until the reader scrolls
- graph: break tip labels at slashes and underscores, never inside a word
- web: fit the blame gutter column with its 24px author target
- web: stop the font swap from moving the page and guard it in the diff find
  case
- bench: keep --preflight to the indexer check on a busy machine
- web: render the basket button with its accessible name
- web: give every font role a stand-in that matches the web font on Linux too
- web: size the filter help by its bar so a classic scrollbar cannot push it off
  the edge
- web: measure the site bar case against the body box so a classic scrollbar is
  not off center
- site: preload the body face so the bar does not change width between pages
- web: center label ink in small controls when the stand-in face is shown
- web: fit the page head and its outline menu in a narrow column
- browser: a stand-in face with no local font counts as unresolved, not a throw
- browser: a rejection in one browser still runs the others
- web: a card asked on a cold index starts the build and the case sees the cold
  index
- web: center select text under both font roundings
- bench: set the per-process quiet budget just above a working desk's idle floor
- verify: wait for the checkpoint script before clicking its buttons
- web: let the bold title stand-in use the regular serif
- web: hold the phone header at two lines on every page
- verify: load the checkpoint page only after the server holds the edit
- verify: wait for the basket script before using its button and keys
- web: a viewed tab re-reads the server marks when another tab migrates
- verify: measure the phone bar with the working-tree chip shown
- web: keep the working-tree chip out of the phone bar's flow
- web: give the body face whole-pixel ascent and descent
- browser: wait for a section under the reader before the live-read check
  samples it
- web: put the file rail folder on its own line
- web: keep component links in muted blocks from underlining at rest
- bench: count xtask as inert for a bench record
- export: give the README doc tabs a real href in a static copy
- web: give Add to review its own key in the action menu
- web: keep the phone bar's height whatever arrives late or settles late
- web: keep the repo prefix on code search links
- web: settle a repository made again under a running server
- lint: compare the release section with make changelog, not raw git-cliff
- release: skip the identity self-test for a binary that is not a Mach-O
- bench: read a child that exits mid-poll as gone, not a crash
- deps: move pin-project-lite off the yanked 0.2.17
- web: keep the Find in diff field inside its label
- deps: move calamine to 0.39 and catch any preview parser's panic
- index: keep every checkpoint before a damaged tail and move the damage aside
- web: keep the viewed-mark queue from waiting on itself
- index: report the copies a checkpoint left out when saving the same state
- api: resolve MCP permalinks and resources per clone of one repository
- release: read a hosted run with no runner yet as pending
- web: name the branch the scope switch compares with
- web: size a waiting raw request's share from the settings in force
- web: call the checked out branch current, not default
- api: say when the work_state checkpoint comparison is incomplete
- api: never answer 304 for /work_state
- export: keep README images in a multi-repository copy
- web: draw the overview sparkline's latest dot round
- bench: time cold pages only after the warm-up's page memo expired
- lint: run the changelog and commit-date checks in commits-check
- bench: compare a release against its same-harness control
- bench: forgive foreign CPU both binaries met in one window
- release: let bench-match accept an inert-only ancestor record
- bench: judge foreign CPU by the A/B and accept release-build records
- deps: take serde_json 1.0.157 for two parser advisories
- release: install cargo-auditable and cargo-cyclonedx in the release workflow
- release: ship the third-party notices with the include key dist reads

### Performance

- web: select a review basket batch without reloading the basket
- web: derive unchanged checkpoint files from the one comparison
- git: skip the working tree scan when no finding names a file
- api: keep no diff text for the work_state file lists
- export: scan each page for links in one linear pass

### Changed behavior

- A first visit that misses the web fonts keeps a matched stand-in for that page
- a bookmarked /insights/coupling?min_support=N now ignores the key and uses the
  default of 3
- an actions.toml action with key = "r" now fails to load, because r is reserved
  for Add to review; give that action another key
- a bare gitterrace://<id> overview URI is now refused when several clones share
  that id; name the clone in the URI

## [0.2.2] - 2026-11-26

### Added

- site: highlight the landing snippets and lay the gallery in even pairs
- web: send a large review basket in a chosen part
- api: flag a worktree file list the scan cut short

### Changed

- index: reuse the API coupling types

### Fixed

- release: show gitterrace at its release in the demo
- web: keep viewed marks until the server confirms the move
- index: write the cache with owner-only permissions
- web: bound inflate work of archive previews
- api: gate the review basket on the worktree switch
- web: handle rejected promises in the browser scripts
- web: derive the challenge answer, session and cookie name from independent
  keys
- open: keep the launch ticket out of process arguments
- index: bound and validate checkpoint logs before reading them
- index: apply the checkpoint cap to the first snapshot
- git: compare a checkpoint with the HEAD it recorded
- web: keep author and time whole on long rows
- mcp: point a truncated review plan at the full changed-file list
- actions: start every child through one process-wide lock
- site: drop the phone shot from the landing gallery
- open: build the launch page URL as a real file URL

### Performance

- index: build the per-rank person table once per request

## [0.2.1] - 2026-11-25

### Added

- site: refuse a docs page that does not open with its title and a lead
- site: deploy-check runs the site guards on the built site
- site: derive security.txt Expires from the newest release
- api: serve the languages and ownership insights over HTTP and MCP
- scripts: take size-report's total and languages from gitterrace
- web: show the running version at the foot of the actions menu
- web: keep the view when switching repository
- web: fit insights charts to the selected range
- api: serve every insight over MCP from the registry's one list
- cli: print any insight as JSON through the registry's handler
- cli: run the server as a systemd or launchd service
- site: say what the tool is for in the tagline
- site: lead the landing page with install, trust and the hand-off
- harness: run the browser checks in Firefox
- review: checkpoints of uncommitted work and viewed marks
- actions: derive an owner session value and cookie name from the secret
- cli: open the browser through a one-time launch link
- review: a review basket of findings, listed with where their code is now
- web: add a diff toolbar with find, viewed progress and hide viewed
- api: serve the card of one file or directory
- api: rank the changed files of a review by risk
- web: show a card for a file or folder on the blob, tree and history pages
- web: style the not-found and error pages and say why a repository failed
- web: give the commit page two header rows and a readable message
- insights: explore which files change together
- web: checkpoint button, since tab and server-kept viewed marks
- web: add findings to the review basket and send them all
- web: review order panel on the working tree and compare pages
- insights: show which knowledge rests on people who left
- web: build the shortcut sheet and the docs Keys table from one list

### Changed

- api: one ParamDoc for endpoint, tool and prompt parameters
- api: apply request defaults once in ApiState and share diff totals
- api: one helper each for refused, JSON and joined tool results
- config: one macro table for the feature enum, keys and file values
- config: settings fields carry the value Control, not a second Input enum
- actions: one home lookup and expand_tilde in types, one kind_name
- actions: share the yes default, label check, id rule, flat line and line
  fragment
- export: one link scanner for the followed links and the rewrite
- open: one HTTP exchange for the probes and the add request, one is_wsl
- bin: repos_of and server_addr, export arm passes its fields
- web: one build entry, one bind prelude, one ignore_for
- web: one poll loop for the actions and config reloaders
- web: one JSON body and no-store helper for the write routes
- web: Slots and DirtyMemo types for the shared semaphores and dirty answer
- web: one add path for the repository table, Served base and href
- web: Empty, Seg, CommitRow and PageHead render from their own template
- web: Chrome::from_cfg and Default so the bare bar states only what differs
- web: one option table for the insights links and query pairs
- web: insights pages share scope, head and section helpers
- web: commit type matrix counts its cells once
- web: compare shares its unreadable state and signed numbers
- web: highlight merges spans and looks syntax tokens up in one place
- web: settings replies build their error in one place
- web: stats tabs are a plain list, one file stat row builder
- web: diff file sections bind the generated check once
- web: wrap the page head tab row template
- xtask: the wordmark check uses the theme's contrast
- xtask: one footer_of for the site tests
- xtask: one write path and one fill for generated output
- xtask: one flag list and one positionals for the command docs
- scripts: one parse_args, toolchain_pin and fail for the run scripts
- scripts: one commitFiles and static imports for the browser libs
- web: keep the non-language extensions in one split string
- web: keep id and keyword lists as split strings
- search: share the haystack writer and the regex size limit
- charts: share the plot geometry and the 1-2-5 step walk
- search: clip the query with floor_char_boundary
- web: static scripts read the base and build elements through gtNav
- web: log and commit types share one pager template
- bench: keep the cold sample count in one place
- web: reuse the base and el helper from nav.js in actions, send and settings
- git: one newest-first rev walk helper
- git: one commit summary and subject builder
- git: one counts struct for the numstat memo
- git: share the blob read, the plain path check and the nudge loop entry
- git: one no-follow create shared with the index
- index: one canonical topological sort shared with git
- index: one warn helper holds the stderr exemption
- index: the disk source folds its aggregates through the shared folds
- index: drop the segment merge module nothing ships
- index: one sums accumulation for the column item and the overflow checked adds
- index: one identity-pair mapping step for the oracle and the fresh walk
- web: one repo_router, not a wrapper over its tasks variant
- web: frequency section without a redundant block
- web: fold the action menu builder into its only caller
- web: inline the far page's one-use message builder
- web: inline the single-use list filter helper
- index: drop the oracle's clock-injecting reference_time twin
- git: drop the changed_paths forwarder
- xtask: one helper prints findings and exits
- xtask: fold the wrap_line forwarder into fill
- scripts: drop the docker check's unset port and jobs knobs
- scripts: reuse empty_commit in the land-check self-test and drop a redundant
  grep
- web: share the extension sniff, subjects read, scoped guard, local_state and
  sha anchor
- web: build the warm-up router once and trim one-use plumbing
- web: share the settings file read, the browser refusal and JSON replies
- web: render media markup from templates
- api: drop test hooks, one default diff cap, no blob line vec
- git: one list of public refs, one worker count, no dead reads
- xtask: drop unwrap in prose file walk
- scripts: read size-report's languages from the insights command
- browser: serve the built site from one helper
- browser: share the per-browser loop, the luminance and the stats page list
- dev: one usage branch in the run scripts' argument parser
- web: move the screen fixes to screens.css and wrap the new lines
- xtask: split the docs generator into one module per page

### Fixed

- site: every docs page opens with its title and a lead
- web: wait for the repo id before comparing whole stats pages
- lint: the deps check's tomllib import passes pyright under an older python3
- web: keep the Find box above the Viewed count in either load order
- verify: coverage-check reads lines hit by a race as unstable
- verify: coverage-check names the unstable lines it forgave
- web: align the Viewed toggle in a fixed slot and put Find and the count on one
  row
- web: give a Markdown file the same pinned page head as every file
- web: hold a reader at the top of a live page at scroll 0
- web: offer search on the settings page
- web: do not throttle an index build for the load its own workers make
- web: keep a corrupt registry file instead of resetting it
- git: refuse a committed-only rev with a stray character after its steps
- web: keep only checkbox inputs in rendered markdown
- scripts: write the preview log under target, not a fixed /tmp path
- dev: find busy clones through /proc where lsof is missing
- dev: sweep after a plan landing too
- dev: keep a fresh work clone the sweep would take for landed
- index: refuse tables built over a failed read, look people up without indexing
- build: point the harness link check at the shared kit's current path
- browser: serve the working tree's assets through --from-disk
- browser: wait on conditions instead of fixed sleeps
- browser: keep the wait helpers inside the line and type gates
- index: bound every stored count by the bytes left before sizing a buffer
- sweep: trash landed clones and keep any younger than 30 minutes
- web: honour the shortcut switch in every printable-key handler
- web: require an owner cookie for writes and serve no token in pages
- git: count every worktree tab from the rows its table lists
- web: put the file list before the sidebar and make phone targets 44px
- web: tighten the page head, order headings and share the header brand
- web: touch targets, focus rings inside scrollers and sizes on the tokens
- web: the page key handlers for b, dot and slash read the shortcuts switch
- web: close the page head 16px below the tagline again
- site: refuse a partial raw shot set before replacing the screenshots
- deps: keep the unmaintained advisory scope on the whole graph
- web: refuse inline styles except on pages that render a mermaid diagram

### Performance

- web: serve every stylesheet minified
- web: bundle the shared stylesheets into two requests
- web: preload only the faces used above the fold
- web: load the markdown rules only on pages that render markdown
- site: drop two stylesheet rules no page matches
- web: read the index once for a filtered log page
- web: skip the patterns reads when the period counts no commit
- index: borrow message text in the search scan and encode an item once
- index: move message items into the merged column instead of cloning
- export: move the marked page into the footer step instead of cloning it
- git: drop repeated stats and scans from the watch, nudge and move paths
- index: dedupe per commit in linear time and stop leaking tip errors
- config: build the key table once per parse and validate
- xtask: read the cargo metadata once per run
- git: keep byte budget free for the items near the head of the stream
- web: cut one element per file from diff headers and file rows
- index: hold one chunk of the tree per knowledge risk read

## [0.2.0] - 2026-11-21

### Added

- index: CPU seconds and worker busy share per index step
- web: a repository reports queued, indexing, warming, ready or failed
- web: POST /_repos answers 202 at once and opens the repository after
- release: gate every tag on hosted CI and push it atomically with main
- web: one warm-up registry, run in full before a repository is ready
- web: warm the hotspot periods and gate first pages on linux too
- web: answer a page the warm-up is rendering within 2 seconds
- index: resize the index workers of a running build from the server
- index: drop the stored chain file, cache format 2
- web: fold generated files in the working tree diff
- web: budget the index workers by machine load
- web: extend the languages chain from a saved state
- actions: add starter entries for coding agent CLIs
- web: split the working tree page into Staged, Unstaged and All
- web: answer an added repository at once and open it in the background
- compare: three-dot range, fork link on branch logs and --ref flag
- api: compare and worktree_diff tools and a review_change prompt
- web: jump between diff files with ] and [, count folded generated files
- xtask: mark generated docs and check the openapi types
- web: mark diff files viewed with a progress count and a changed-since badge
- web: find in the whole diff on the server, folded files included
- web: a color-blind diff palette as display.diff_palette
- web: diff wrap, tab width and code font size as display settings
- web: show a font's family, styles and glyph count with a sample
- xtask: refuse a built page over its kind's byte budget

### Changed

- index: drop the unwired accelerator
- index: drop the test-only single rank read
- git: decode a read blob in one place
- index: fold the commit-size module into period
- bench: store result runs one line per metric
- lint: fold ci-check into gate-check
- lint: move the design-pointer rule into ast-grep
- lint: one table for the regex text lints
- bench: call the bench libs by module, drop the alias blocks
- xtask: one csp_hash for the site CSP and its check
- index: use rustc-hash for the statistic maps
- types: keep the small API shapes in one module
- api: one macro for the MCP argument structs
- Drop one-line docs that restate a private name and an unused constant
- index: forward the plain source methods through one macro
- verify: discover browser checks from the lib exports
- bench: read the corpus through one parser
- verify: one commitAll helper for the browser fixtures
- xtask: lay the block tag table out in rows
- web: share el and the toast and copy helpers between scripts
- web: fold the line delta and section jumps into their users
- web: build the filter's bucket range terms in one pass
- xtask: generate the theme, logos and tagline check in Rust
- index: fold author-day and path-author rows in one place
- index: drop the single-caller report helpers
- open: fold error tests into the open tests
- actions: build the three config errors the same way
- verify: one sweep helper for the browser, scheme and width loops
- verify: report browser verdicts through one reporter method
- xtask: one heading slug, one extension test and one attribute scan for the
  site
- index: share one Sums type between the feed and segment aggregates
- web: build both event streams with one function
- index: build rename edges in one place

### Fixed

- site: check the live CSP against every page it covers
- web: load the hover tip script on the repositories home
- index: create cache temp files as new inodes
- web: skip a clone whose .git holds no HEAD yet
- export: check the license blob size before reading it
- worktree: cap staged paths and hold the raw budget for worktree files
- worktree: open worktree files beneath the folder and bound the read
- web: run API reads and the home under the page job slots
- web: bound a workbook's grid before calamine builds it
- web: say per tab what an empty working tree tab means
- web: keep one index worker for a build on a saturated machine
- worktree: put the scope tabs in the page head
- worktree: count a staged rename as one listed file
- api: one log page default for HTTP and MCP
- testkit: oracle ready waits for the warm-up to finish
- scripts: act-check sets the runner user in its image, not in act's container
  options
- api: gate the rebuild flag hook to unix, where its only test runs
- land-check: the landing gate runs the scoped Windows clippy too
- verify: lint the Windows target without a linker and keep act's full log
- site: wrap the wordmark data inside the line width
- verify: the golden proof dump passes its test names after --
- release: keep the Unreleased block above a new release section

### Performance

- index: diff merge commits first in the index work queue
- land-check: run the oracle on its own only when its crate's suite did not
- land-check: run the tree conventions once per landing
- site: write the wordmark outline as relative path data
- site: minify the stylesheet the site serves
- web: size the punch card cells in the stylesheet, not on each rect

## [0.1.1] - 2026-11-19

### Added

- export: a footer like the header, and a not-found page
- web: a binary file names its format, size and a download link
- web: a folder page offers a code search scoped to that folder
- web: render Jupyter notebooks on the blob page
- diff: fold generated files in diffs and search
- web: open a changed file from the working tree in the blob view
- web: show how far the branch is ahead of or behind its upstream
- web: render CSV and TSV blobs as a table
- web: list the entries of zip, jar, tar and tar.gz blobs
- web: render the first sheet of xlsx and ods blobs as a table

### Fixed

- export: drop a font preload whole, however it is wrapped
- index: make the cache folder again when it is gone before a write
- web: diff and code rows keep the code size, so the gutter band is even
- export: leave links the export cannot serve as text
- export: the repository switcher works between exported repositories
- web: light the followed symbol, not the one below it
- web: land the about card flush at the top of the window
- web: line up the working tree's file links in one column
- alloc: turn transparent huge pages off on Linux
- index: run a segment merge after the update releases its lock
- web: meet target size, link and avatar contrast rules
- ci: shellcheck composite action run blocks
- deps: ignore the chrono unmaintained advisory
- index: never make a deleted .git again for the cache
- web: a repository taken off while its router builds keeps nothing running
- web: stop index writes of a repository taken off
- web: one index child per repository at a time, so a removal stops them all

### Performance

- web: page the blame view in rows of 2000
- git: bound the past versions one blame reads
- git: keep 8-byte id prefixes in the public reachable set
- api: read the web pages' derived tables for insights
- alloc: enable thread caches inside index workers only
- web: bound the blame warm-up by time so an idle server releases
- web: keep memoized pages deflated
- alloc: keep small objects in one-page slabs on aarch64 Linux
- web: build the index in a child process
- git: walk only the blamed file's history before a blame
- git: skip the blame horizon walk when the versions fit
- git: walk the blame horizon beside the counting pass
- export: stage pages without a sync per file

## [0.1.0] - 2026-11-14

### Added

- Browse a local repository offline: code, commits, the commit graph, blame,
  branches, tags, worktrees and stashes, served on `127.0.0.1`.
- Insights from an incremental cache in `.git/gitterrace/`: pulse, hotspots,
  ownership, patterns, languages, compare and file history, with one filter.
- Search code and commits, a file finder, keyboard shortcuts and permalinks
  that survive clones and renames (`gitterrace://` and `/go`).
- Markdown with alerts, highlighting for about 200 languages and mermaid.
- Light and dark themes that follow the system, with live updates while the
  working tree changes.
- Several repositories on one port under `/r/NAME`, joined by running
  `git terrace` again in another repository.
- A JSON API (`/api/v1`) and a read-only MCP server for agents.
- `git terrace export`: a static copy of the site, which follows the public
  rule.
- User actions in `actions.toml`: run a program on a selection or send it to a
  tracker, notes app or mail draft. Off until configured.
- A public mode for hosting, a Docker image, and installers for Linux, macOS
  and Windows (shell, PowerShell, Homebrew).
