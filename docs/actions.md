# Send to and actions

Select something, press `.` or click `⋯`. The menu always has **Copy permalink**
and **Copy as markdown**. The rest comes from `actions.toml` in your config
folder (never in a repository), in two kinds: **Send to** for handing a
selection to another app, **actions** for running a program of yours.

## Send to

A `[[send]]` target is a URL template. A small window opens with the title and
notes filled in. Press Send and the browser opens the destination's own add
screen, where you confirm. gitterrace starts no process and makes no request.

<!-- BEGIN GENERATED: example-send -->
```toml
version = 1

[[send]]
id      = "github-issue"
label   = "New issue"
url     = "https://github.com/{var.repo}/issues/new?title={title}&body={notes}"
lookup  = "https://github.com/{var.repo}/search?q={sha}&type=commits"
vars    = { repo = "owner/name" }
```

<!-- END GENERATED: example-send -->

Page values are always percent-encoded and can never reach the scheme or the
host: the text before the first placeholder must hold the scheme and end the
host. The schemes allowed and refused are listed under Reference. With no
`[[send]]` entry, the window offers Copy as markdown.

### What a note carries

A mark snaps to whole words and sends its source lines, also from rendered
Markdown. A mark in a table quotes the whole table. A short mark brings one
line on each side. The title is the first line you type, else the file name and
the first words of the mark.

The last line of every note, and of Copy as markdown, is for machines:

<!-- BEGIN GENERATED: source-line -->
```text
source: <repo>@<sha>:<path>#L<a>-L<b>
```

<!-- END GENERATED: source-line -->

`<sha>` is the full commit id. A commit has no `:<path>` part, a whole file no
`#L` part, and a single line is still `#L<a>-L<a>`. In the path `%` is written
`%25` and `#` is written `%23`, so the only `#` on the line starts the range.
The sha is the first `@` followed by hex and then `:` or the line end, so a
repository name holding `@` still parses.

### The starter file

`git terrace init` writes these entries to `actions.toml`, unless one exists.
Switch on the ones you use (`enabled = true`) and fill in their `vars`.

<!-- BEGIN GENERATED: starter -->
| Entry | Kind | On | What it does | `vars` |
| --- | --- | --- | --- | --- |
| `tendir` | send | no | Opens tendir's new-task sheet, filled in |  |
| `mail` | send | yes | A mail draft in your mail app |  |
| `github-issue` | send | no | A new issue on github.com | `repo` |
| `github-discussion` | send | no | A new discussion on github.com | `repo`, `category` |
| `gitlab-issue` | send | no | A new issue on gitlab.com | `project` |
| `gitlab-issue-self-hosted` | send | no | A new issue on a self-hosted... | `base`, `project` |
| `gitlab-merge-request` | send | no | A new merge request on gitlab.com... | `project`, `branch` |
| `forgejo-issue` | send | no | A new issue on a self-hosted forge | `base`, `repo` |
| `copy` | action | no | Copies the selection as markdown on any system |  |
| `edit` | action | no | Opens the file at the selected line in your editor |  |
| `tendir-add` | action | no | Adds a task with the tendir command line tool |  |
| `claude` | action | no | Hands the selection to Claude Code in a new terminal, in the... |  |
| `codex` | action | no | Hands the selection to Codex CLI in a new terminal, in the repository |  |
| `kiro` | action | no | Hands the selection to Kiro CLI in a new terminal, in the repository |  |
| `gemini` | action | no | Hands the selection to Gemini CLI in a new terminal, in the... |  |
| `webhook` | action | no | Posts the payload as JSON to a webhook of yours | `url` |
| `search` | action | no | Searches the web for the selection's title (`open` on macOS, use... |  |
| `obsidian-daily` | action | no | Appends the selection to today's Obsidian daily... | `folder` |

A cell ending in `...` is cut short. The whole text of every entry is in the
file `git terrace init` writes:
[defaults/actions.toml](../crates/gitterrace-actions/defaults/actions.toml).

<!-- END GENERATED: starter -->

### Reference

<!-- BEGIN GENERATED: send -->

| Placeholder | Value |
| --- | --- |
| `{title}` | The note's first line, or the selection's name. |
| `{notes}` | The rest of the note, the quoted selection and the permalink. |
| `{permalink}` | The permalink, in `links.style`. |
| `{path}` | The repository-relative path, or empty. |
| `{lines}` | The line range, like `L3-L7`, or empty. |
| `{sha}` | The full commit id. |
| `{repo}` | The repository name. |
| `{var.<name>}` | A value from `[send.vars]`, inserted verbatim, so it may hold the base URL. |

A scheme is allowed unless it is refused. `http:` is allowed only for a loopback
host. Refused schemes: `javascript:`, `data:`, `file:`, `vbscript:`, `blob:`,
`about:`, `chrome:`, `view-source:`.

### `[[send]]`

One Send to target: a `url` template.

| Key | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `id` | string | yes |  | `[a-z0-9-]`, 1 to 32 characters, unique among sends. |
| `label` | string | yes |  | Text in the Send window, 1 to 80 characters. |
| `url` | string | yes |  | The URL template. The scheme and host are literal. Placeholders (below) fill the path, query or fragment, each percent-encoded. |
| `lookup` | string | no |  | A URL template that searches the destination for a commit. The commit page links to it as "Find this commit in ...". Nothing is fetched. Same scheme rules as `url`. Only `{sha}` (full id), `{short}` (first 7 characters) and `{var.<name>}` are allowed. |
| `enabled` | boolean | no | `true` | `false` checks the block but does not offer it. The starter file ships the ones that need your settings this way. |
| `vars` | table of strings | no | `{}` | `[send.vars]`: settings, inserted verbatim as `{var.<name>}`, one line each, at most 4 KiB. |

<!-- END GENERATED: send -->

## Actions

An action runs a program of yours with no shell. Placeholders such as `{title}`
fill whole arguments, and stdin carries the payload as JSON or the markdown
alone. Use one for a write with no add screen, a script or a webhook.

<!-- BEGIN GENERATED: example-webhook -->
```toml
[[action]]
id      = "webhook"
label   = "Post to webhook"
kinds   = ["line", "commit"]
command = [
  "curl", "-fsS", "-m", "8",
  "-H", "Content-Type: application/json",
  "--data-binary", "@-",
  "{var.url}",
]
stdin   = "json"
vars    = { url = "https://example.test/hook" }
```

<!-- END GENERATED: example-webhook -->

`:url` encodes a value for a URL, so a title with `&` or `#` stays one query
value. This one searches the web for the selection's title (`open` on macOS,
`xdg-open` on Linux):

<!-- BEGIN GENERATED: example-search -->
```toml
[[action]]
id      = "search"
label   = "Search the web"
kinds   = ["line", "commit"]
command = ["open", "https://duckduckgo.com/?q={title:url}"]
```

<!-- END GENERATED: example-search -->

### Hand a finding to an agent

The starter file has one entry per coding agent, listed below. Each runs
[`agent.sh`](actions/agent.sh), which opens a new terminal in the repository
and starts the agent with the note as its first prompt, source line included.
The agent starts interactive, so you see what it does before it does it.

<!-- BEGIN GENERATED: agents -->
The entries are `claude` (**Ask Claude Code**), `codex` (**Ask Codex**), `kiro`
(**Ask Kiro**), `gemini` (**Ask Gemini**).

<!-- END GENERATED: agents -->

1. Copy `agent.sh` to `~/.config/gitterrace/` and make it executable.
2. In `actions.toml`, set `enabled = true` on the agent you use.
3. Mark lines, press `.` and pick the agent's entry from the list above.

For any other agent, pass its command instead of the name. It gets the
note as its last argument.

<!-- BEGIN GENERATED: example-agent-other -->
```toml
[[action]]
id      = "aider"
label   = "Ask aider"
kinds   = ["line"]
command = ["~/.config/gitterrace/agent.sh", "aider --message"]
```

<!-- END GENERATED: example-agent-other -->

### Windows

The sample `.sh` scripts need a POSIX shell. Call a Windows tool directly, as
in `command = ["clip.exe"]` with `stdin = "markdown"`.

<!-- BEGIN GENERATED: windows -->
- `actions.toml` is read from `%APPDATA%\gitterrace`, with no owner or mode
  check. Background processes a script starts are not reaped when the action
  completes normally.
- `command[0]` must be an `.exe`, `.cmd`, `.bat` or `.com`.
- A timeout ends the process tree with `taskkill /T`, then `taskkill /F`.

<!-- END GENERATED: windows -->

### Scripts shared by actions

Declare a command once as a `[[script]]` and point actions at it, each with its
own settings. Any of the [sample scripts](#scripts) can be one.

<!-- BEGIN GENERATED: example-script -->
```toml
[[script]]
id      = "obsidian"
command = ["~/.config/gitterrace/obsidian.sh"]

[[action]]
id      = "obsidian-daily"
label   = "Obsidian daily note"
kinds   = ["line", "commit"]
script  = "obsidian"
vars    = { folder = "Daily" }
```

<!-- END GENERATED: example-script -->

## Placeholders

Each element of `command` stays exactly one argument: a title of `$(rm -rf ~)`
or `--help` arrives as that literal text. `{{` and `}}` are literal braces.
`command[0]` is never a placeholder.

<!-- BEGIN GENERATED: placeholders -->
| Placeholder | From the repository | Value |
| --- | --- | --- |
| `{title}` | yes | The title. |
| `{markdown}` | yes | The markdown text. |
| `{text}` | yes | The selected text, or empty. |
| `{path}` | yes | The repository-relative path, or empty. |
| `{line_start}` | no | First line, or empty. |
| `{line_end}` | no | Last line, or empty. |
| `{sha}` | no | The full commit id. |
| `{url}` | no | The permalink. |
| `{repo}` | yes | The repository name. |
| `{root}` | yes | The repository root. |
| `{kind}` | no | The kind. |
| `{var.<name>}` | no | A value from `[action.vars]`. An undefined name is a load error. |

| Modifier | Effect |
| --- | --- |
| `{name:url}` | Percent-encodes the value for a URL query value: letters, digits and `-._~` stay, every other byte (`&`, `=`, `?`, `#`, `/`, `+`, space, newline, non-ASCII) becomes `%XX`, so the value cannot leave its parameter. The caps count the encoded length. |

<!-- END GENERATED: placeholders -->

Checked when the file loads:

- An unknown placeholder, var or modifier is an error naming the element.
- `shell = true` takes no placeholders. Read the `GITTERRACE_*` environment
  instead.
- A value from the repository may start with `-` and be read as an option. That
  includes `{repo}` and `{root}`: a directory name may itself start with `-`. Only
  `{var.NAME}`, fixed by you in `actions.toml`, is exempt. A value from the repository
  may open an element only after a literal `--`, right after a literal option it
  is the argument of (`"--notes", "{markdown}"`), or behind a literal prefix
  (`"--notes={markdown}"`). In the option case, a value that does start with `-`
  refuses the run.

<!-- BEGIN GENERATED: load-limits -->
A value with a zero byte (NUL), a value over 64 KiB, or arguments over 256 KiB
together refuse the run with a toast. Nothing is cut short. Send large text on
stdin.

<!-- END GENERATED: load-limits -->

<!-- BEGIN GENERATED: action-keys -->
### `[[script]]`

A command line written once, for several actions.

| Key | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `id` | string | yes |  | `[a-z0-9-]`, 1 to 32 characters, unique. A script cannot name another script. |
| `command` | array or string | yes |  | The argv, run with no shell. `argv[0]` is literal, resolved once at load. Other elements may hold placeholders (below), each filled in as exactly one argument. One string when `shell = true`, which takes no placeholders. |
| `stdin` | string | no | `json` | What the program reads: `json` (the payload), `markdown` (the `markdown` field alone) or `none`. |
| `cwd` | string | no | `home` | `home`, `repo` (the repository root) or an absolute folder. |
| `timeout` | string | no | `10s` | Like `10s` or `500ms`, at most `120s`. |
| `shell` | boolean | no | `false` | Run `command` as `sh -c "<string>"`. A placeholder in it is a load error. Read the environment instead. |

### `[[action]]`

One menu entry. It runs either its own `command` or a `script`.

| Key | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `id` | string | yes |  | `[a-z0-9-]`, 1 to 32 characters, unique. |
| `label` | string | yes |  | Menu text, 1 to 80 characters. |
| `enabled` | boolean | no | `true` | `false` checks the block but does not offer it, and its program may be missing. The starter file ships the examples this way. |
| `kinds` | array of strings | yes |  | Where the action is offered, from the kinds below. An unknown kind is an error. |
| `command` | array or string | no |  | As in a script. Set exactly one of `command` and `script`. |
| `script` | string | no |  | The `id` of a `[[script]]`. `shell` is not allowed beside it. |
| `cwd` | string | no | `home` | As in a script. Overrides the script's. |
| `timeout` | string | no | `10s` | As in a script. Overrides the script's. |
| `output` | string | no | `toast` | `toast` shows the first output line, `ignore` shows failures only. |
| `stdin` | string | no | `json` | As in a script. Overrides the script's. |
| `shell` | boolean | no | `false` | As in a script. |
| `key` | string | no |  | One letter or digit: a shortcut inside the menu, and on the page press `a` then the key (`a n`). Not a menu key (`p`, `m`, `s`, `r`) or a page key (`g`, `t`, `y`, `b`, `j`, `k`), and unique among actions. Either is a load error. |
| `env` | array of strings | no | `[]` | Variables passed through from gitterrace's environment. `GITTERRACE_*` names are refused. |
| `vars` | table of strings | no | `{}` | `[action.vars]`: fixed settings, lowercase names `[a-z0-9_]{1,32}`, at most 32, each value at most 4 KiB. They reach the script as `GITTERRACE_VAR_<NAME>`, as `payload.vars` and as `{var.<name>}` in `command`. |

<!-- END GENERATED: action-keys -->

Kinds:

<!-- BEGIN GENERATED: kinds -->
`line` (a line or a range of lines in a file), `file` (a whole file), `commit`
(a commit), `hunk` (one hunk of a diff), `blame` (one line of a blame view),
`search-hit` (a code or commit search hit), `insight` (a row of an insights
page, such as a hotspot), `page` (the page being shown), `review` (the review
basket).

<!-- END GENERATED: kinds -->

## Payload (version 1)

Absent fields are never `null`. A removed or retyped field bumps the version.

<!-- BEGIN GENERATED: payload -->
| Field | Type | Always there | Description |
| --- | --- | --- | --- |
| `v` | integer | yes | Payload version, `1`. |
| `action` | string | yes | The action's `id`. |
| `kind` | string | yes | What was selected, one of the kinds below. |
| `repo` | object | yes | `name`, `root` (absolute path) and `id` (stable repository id, absent for a repository without commits). |
| `rev` | string | yes | The revision the page was showing, as named in the URL. |
| `sha` | string | yes | The full commit id `rev` resolves to. |
| `path` | string | no | Repository-relative path, when the selection is in a file. |
| `lines` | object | no | `start` and `end`, 1-based and inclusive. |
| `text` | string | no | The selected text, read from git. Capped at 64 KiB or 400 lines. |
| `text_truncated` | boolean | no | Set with `text`: true when a cap cut it. |
| `query` | string | no | The search query, for a search hit. |
| `permalink` | string | yes | `gitterrace://<repo-id>/<sha>/<path>#L<a>-L<b>`, or the `/go` URL with `links.style = "go"`. Survives clones and renames. |
| `title` | string | yes | A short label such as `guard.rs:44-60 @ 4f0c2e9`. |
| `commit` | object | no | `subject`, `author` and `date` (RFC 3339) of `sha`. |
| `markdown` | string | yes | The same text the Copy as markdown built-in produces. |
| `vars` | object | yes | The action's `[action.vars]`, possibly empty. Set from `actions.toml` only. |
| `findings` | array | no | Kind `review`: one entry per finding, with `n`, `status`, `note` and `permalink`. |

<!-- END GENERATED: payload -->

Environment (same values, plus `GITTERRACE_VAR_<NAME>`):

<!-- BEGIN GENERATED: env -->
`GITTERRACE_PAYLOAD_VERSION`, `GITTERRACE_ACTION`, `GITTERRACE_KIND`,
`GITTERRACE_REPO`, `GITTERRACE_ROOT`, `GITTERRACE_SHA`, `GITTERRACE_TITLE`,
`GITTERRACE_URL`, `GITTERRACE_PATH`, `GITTERRACE_LINE_START`,
`GITTERRACE_LINE_END`, `GITTERRACE_FINDINGS`.

<!-- END GENERATED: env -->

## Security

<!-- BEGIN GENERATED: limits -->
- The file must be a regular file outside every served repository. On Unix it
  and its folder must also be owned by you and not writable by group or others.
  Windows checks neither and relies on the profile folder's ACLs, as the
  [security model](security.md#accepted-risks) explains. Actions are off on a
  public server, on a non-loopback bind and with `--no-actions`, and never
  offered to MCP.
- Every field is untrusted repository text. In a script, quote it and never
  `eval` it.
- No shell between gitterrace and the program: a placeholder is one argument,
  never parsed. Scrubbed environment, timeout, at most 4 runs at once, 30 a
  minute.
- A `timeout` is at most 120 s. That ceiling is fixed and no setting raises it.
  Each stream of output keeps its first `limits.action_output_kb` (default 64
  KiB) and drops the rest.

<!-- END GENERATED: limits -->

## Scripts

<!-- BEGIN GENERATED: scripts -->
| Script | Does | Needs |
| --- | --- | --- |
| [`agent.sh`](actions/agent.sh) | Hand the selection to a coding agent in a new terminal. | (all OSes): the agent on PATH: claude, codex, kiro-cli, gemini or any command that takes a prompt last. A terminal: Terminal on macOS, $TERMINAL or xterm on Linux. |
| [`clipboard.sh`](actions/clipboard.sh) | Copy the selection as markdown, on any OS. | (first present wins): macOS: pbcopy (built in); Linux Wayland: wl-copy (wl-clipboard); Linux X11: xclip or xsel; WSL: clip.exe (built in); Windows: a POSIX sh is needed. On native Windows use command = ["clip.exe"] instead |
| [`editor.sh`](actions/editor.sh) | Open a file at a line in the editor, on any OS. | (all OSes): an editor. Picks $VISUAL, then $EDITOR, then the first of code, zed, zeditor found, then vi. Line jump is known for code, vim/nvim/vi, nano, emacs, subl, zed/zeditor and hx. Any other editor opens the file without a line. |
| [`obsidian.sh`](actions/obsidian.sh) | Append the selection to today's Obsidian daily note. | (all OSes): jq (brew install jq, apt install jq). date and mkdir are POSIX. |

<!-- END GENERATED: scripts -->
