# Security policy

## Reporting a vulnerability

Do not open a public issue. Report it through
[private vulnerability reporting](https://github.com/gitterrace/gitterrace/security/advisories/new),
with what you found and where, steps to reproduce, the impact and a proof of
concept if you have one.

You get an acknowledgement within a few days. The aim is a fix or mitigation
within 90 days, sooner for anything easy to exploit. If you hear nothing,
follow up.

## Scope

gitterrace serves a git repository as web pages on your machine and never
changes its files or history. Treat everything it shows as untrusted input from
whoever wrote the repository.

## In scope

| Area | A finding is |
| --- | --- |
| [Local server and guard](#the-local-server-and-its-guard) | A page from another site or local port reaching gitterrace |
| [Public mode](#public-mode) | Any read beyond its promises, any other method, an answer to a Host outside `server.hosts` |
| [Adding and removing a repository](#adding-and-removing-a-repository) | Reaching the endpoints from a page, another user or a public server |
| [Static export](#static-export) | A leaked working tree file or host path, or a write outside the folder |
| [Rendered content](#rendering-repository-content) | Script running from repository content |
| [The `.git` folder](#the-git-folder) | Reading data outside the served tree through alternates, past what git shows |
| [Actions](#actions) | Running an unconfigured program, injecting an option or shell syntax, triggering one from another page |
| [Send to](#send-to) | A value that escapes its parameter, or a template reaching a dangerous scheme |
| [The MCP server](#the-mcp-server) | Reading outside the served repository |
| [The cache](#the-cache) | Any other write, or a symlink that redirects one |

### The local server and its guard

- It binds to `127.0.0.1` by default.
- It refuses a Host that is not loopback or in `server.hosts`, and refuses
  cross-site requests.
- It sends a strict content security policy: scripts from its own origin plus
  hashed theme snippets, inline styles only for mermaid, and no style attribute
  in its own markup.

In scope: a page from another site or local port reaching gitterrace.

### Public mode

`--public` (or `server.is_public`) is the only way to serve beyond loopback.
Its promises are in [running it online](docs/online.md).

In scope: any read beyond them, any other method, or an answer to a Host
outside `server.hosts`.

### Adding and removing a repository

- `POST` and `DELETE /_repos` answer only loopback binds, refuse a browser
  `Origin` or `Sec-Fetch-Site`, need a per-process token, and accept only a
  served name or a repository's canonical top folder.
- The token is in a `0600` file in a `0700` folder (on Windows, protected by
  your profile folder's permissions).
- Before sending a path, `git terrace` checks the listener:
  `GET /_repos?nonce=N` must answer the value derived from the token and the
  nonce with SHA-256 under a key made for that purpose, so the token never
  leaves the server. A listener that cannot answer is never sent a path.

In scope: reaching these endpoints from a page, another user or a public
server.

### Static export

It writes plain files only below its output folder, refuses to write through a
symlink and leaves out non-inert media.

In scope: a leaked working tree file or host path, or a write outside the
folder.

### Rendering repository content

Markdown, code, diffs and SVG are sanitized.

In scope: script running from repository content.

### The `.git` folder

- A served repository's `.git/config`, `.gitattributes` and
  `objects/info/alternates` are trusted: gitterrace reads and follows them as
  git does.
- A repository cloned as a shared or referenced clone of an untrusted source,
  or one whose `.git` folder was tampered with, is untrusted input.
- The worktree view runs the filter drivers `.gitattributes` assigns, and
  public mode turns that view off.
- A commit-graph is read only from the repository's own objects.

In scope: reading data from a repository outside the served tree through
alternates, past what git itself would show.

### Actions

Actions run programs from `actions.toml` in your config folder, never from a
repository, only on a loopback server that is not public, with a per-process
token. Repository values fill whole arguments with no shell.

In scope: running an unconfigured program, injecting an option or shell syntax,
or triggering an action from another page.

### Send to

Each value is percent-encoded into your URL template.

In scope: a value that escapes its parameter, or a template reaching a
dangerous scheme (`javascript:`, `data:`, `file:`).

### The MCP server

Read-only, over stdio.

In scope: reading outside the served repository.

### The cache

In a repository gitterrace writes only `.git/gitterrace/` (the index, and
checkpoints, viewed marks and review notes), plus one line in
`.git/info/exclude` when you export into the worktree, each by temp file and a
rename that refuses a symlink.

In scope: any other write, or a symlink that redirects one.

## Out of scope

- serving a private repository publicly without a login in front. Public mode
  is read-only, not private ([running it online](docs/online.md)).
- programs you configured in `actions.toml`, doing what you told them to
- vulnerabilities in dependencies, which belong upstream (tell us if gitterrace
  is affected)
- scanner output without a realistic path to exploitation

## Supported versions

Only the latest release gets security fixes.

## Credit

Reporters are credited in the release notes unless they prefer to stay
anonymous. Say which in your report.
