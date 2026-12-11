// The read-only notice. A browser opened at the plain address holds no owner cookie, so every
// write is refused. This says so on the page, in place, and offers the one-step way in: ask the
// server for a sign-in code, read it in the terminal where the server runs, type it here. The
// code never travels to the page, so nothing a page, another site or another user of the machine
// can see opens a write. `git terrace launch` stays the other way in.
(function () {
  "use strict";
  var meta = document.querySelector('meta[name="gt-base"]');
  var B = meta ? meta.content : "";
  var bar = null;

  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }
  function send(path, body) {
    return fetch(B + path, {
      method: "POST", cache: "no-store", credentials: "same-origin",
      headers: { "Content-Type": "application/json" }, body: JSON.stringify(body || {})
    });
  }
  function button(text, on) {
    var b = el("button", null, text);
    b.type = "button";
    b.addEventListener("click", on);
    return b;
  }

  // The notice in its three states: asking, typing the code, and a refusal worth reading.
  function paint(say, controls) {
    bar.textContent = "";
    var s = el("span", "gt-signin-say", say);
    s.setAttribute("role", "status");
    bar.appendChild(s);
    controls.forEach(function (c) { bar.appendChild(c); });
  }
  function ask() {
    paint("Read-only: this tab cannot save notes, checkpoints or settings. "
      + "Sign in to this repo to change that, or run `git terrace launch`.",
      [button("Sign in to this repo", request)]);
  }
  function request() {
    send("/_owner/pair").then(function (r) {
      if (r.status === 202) return code();
      if (r.status === 429) {
        var wait = r.headers.get("Retry-After") || "a few";
        paint("A code was just sent. Use it, or ask again in " + wait + " seconds.",
          [button("Enter the code", code)]);
        return;
      }
      if (r.status === 409) {
        paint("This server runs without a terminal (as a service), so it prints no sign-in code. "
          + "Run `git terrace launch` to open a tab that can save.", []);
        return;
      }
      paint("Sign-in is not available here (HTTP " + r.status + "). Run `git terrace launch`.", []);
    }, function () { paint("The server cannot be reached.", [button("Try again", ask)]); });
  }
  function code(note) {
    var input = el("input");
    input.type = "text";
    input.setAttribute("aria-label", "Sign-in code");
    input.autocomplete = "off";
    input.spellcheck = false;
    input.maxLength = 20;
    function submit() {
      send("/_owner/pair/redeem", { code: input.value }).then(function (r) {
        if (r.status === 204) { location.reload(); return; }
        if (r.status === 403) { code("Wrong, used or expired code. Ask for a new one."); return; }
        code("Sign-in failed (HTTP " + r.status + ").");
      }, function () { code("The server cannot be reached."); });
    }
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") submit(); });
    paint(note || "A code was printed in the terminal where gitterrace runs. Type it here.",
      [input, button("Sign in", submit), button("Ask again", request)]);
    input.focus();
  }

  function show() {
    if (bar) return;
    bar = el("div", "gt-signin");
    bar.setAttribute("role", "region");
    bar.setAttribute("aria-label", "Read-only");
    document.body.insertBefore(bar, document.body.firstChild);
    ask();
  }
  window.gtOwner = { show: show };

  fetch(B + "/_owner", { cache: "no-store", credentials: "same-origin" }).then(function (r) {
    return r.ok ? r.json() : null;
  }).then(function (j) { if (j && j.owner === false) show(); }, function () {});
})();
