// The one menu, picker and dialog builder, then the lazy script loader and the page wiring.
// Vanilla JS, no dependencies.
// The one way to build a menu, picker or dialog (gtUi). Loads before nav.js. Every overlay in the
// app is made here: gtOverlay (the record of the open one, its roles, Escape, Tab and focus
// return),
// gtUi.overlay (a picker's box), gtUi.dialog (a modal window), gtUi.menu (items with a label, a
// kbd hint, a handler, group heads, roles and arrow/letter keys) and gtUi.picker (a filter over a
// list), plus the server calls the page scripts share (post, note, run). A new entry, hint or
// role is added here once; scripts/lint/overlay-one-way-check.py
// refuses a box or a menu role built anywhere else.
(function () {
  "use strict";
  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }
  var baseMeta = document.querySelector('meta[name="gt-base"]');
  var B = baseMeta ? baseMeta.content : "";
  // What a refused write (403) means to a person: the server only takes writes from a browser
  // opened by `git terrace launch`, and a restart of the server ends that. Every writer shows
  // this instead of a bare status, so a refusal is never silent. Other statuses return `fallback`.
  var NOT_OWNER = "Not saved: this tab is not the owner of the server (it was restarted, or "
    + "opened without a launch link). Use \"Sign in to this repo\" at the top of the page, or "
    + "run `git terrace launch`.";
  function explain(status, fallback) {
    if (Number(status) !== 403) return fallback;
    if (window.gtOwner) window.gtOwner.show();
    return NOT_OWNER;
  }
  // A JSON write to an owner-only route: the parsed reply, or a rejection on a non-2xx status.
  function post(url, body) {
    return fetch(B + url, {
      method: "POST", cache: "no-store", headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    }).then(function (r) {
      if (!r.ok) throw new Error(String(r.status));
      return r.json();
    });
  }
  // The note line of the checkpoint bar, shared by the scripts that write there.
  function note(text) {
    var n = document.querySelector("[data-cpbar] .cpnote");
    if (n) n.textContent = text;
  }
  // Runs an action on the server: always resolves to the reply `{ok, first_line, exit}`, a failed
  // HTTP status without a JSON body included. Rejects only when the server cannot be reached.
  function run(payload) {
    return fetch("/_actions/run", {
      method: "POST", credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload)
    }).then(function (r) {
      return r.json().catch(function () { return { ok: false, first_line: "HTTP " + r.status }; });
    });
  }
  // The one record of the open overlay, shared by every script (this file loads first).
  // `top` enters the top layer: a <dialog> around `box` opens modal, a bare box as a popover.
  // Tab wraps inside a dialog (the browser would leave for its own chrome) and closes a menu,
  // as WAI-ARIA menus do. Escape closes. Focus goes back to the opener (`o.from`, else what had
  // focus) unless a light-dismiss click moved it.
  var pressed = null;
  document.addEventListener("pointerdown", function (e) {
    pressed = e.target && e.target.closest ? e.target.closest("button, a[href], [tabindex]") : null;
  }, true);
  var ov = window.gtOverlay = {
    name: null, top: null, from: null, onClose: null, shut: null,
    open: function (name, top, box, o) {
      ov.close();
      o = o || {};
      // The click that light-dismissed this anchor's popover does not reopen it.
      var shut = ov.shut;
      ov.shut = null;
      if (shut && o.anchor && shut.anchor === o.anchor && Date.now() - shut.t < 400) return false;
      var modal = top.tagName === "DIALOG";
      // A <dialog> is its own role; the box inside it is plain.
      if (o.menu) box.setAttribute("role", "menu");
      else if (!modal) box.setAttribute("role", "dialog");
      if (!top.hasAttribute("aria-labelledby")) top.setAttribute("aria-label", o.label);
      if (!box.hasAttribute("tabindex")) box.tabIndex = -1;
      box.addEventListener("keydown", function (e) {
        if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); ov.close(); return; }
        if (e.key !== "Tab") return;
        e.preventDefault();
        if (o.menu) { ov.close(); return; }
        var tabbable = "a[href],button,input,textarea,select,[tabindex]:not([tabindex='-1'])";
        var f = Array.prototype.filter.call(box.querySelectorAll(tabbable), function (x) {
          return !x.disabled && x.offsetParent !== null;
        });
        if (!f.length) { box.focus(); return; }
        var i = f.indexOf(document.activeElement);
        var last = f.length - 1;
        f[e.shiftKey ? (i <= 0 ? last : i - 1) : (i < 0 || i === last ? 0 : i + 1)].focus();
      });
      // WebKit does not focus a button on click, so activeElement is the body: fall back to the
      // control last pressed, or Escape would leave focus nowhere.
      var at = document.activeElement;
      ov.from = o.from || (at && at !== document.body ? at : pressed || at);
      ov.onClose = o.onClose || null;
      ov.name = name; ov.top = top;
      document.body.appendChild(top);
      if (modal) {
        top.addEventListener("cancel", function (e) { e.preventDefault(); ov.close(); });
        // The dialog fills the window: a press on it, not on its box, is on the backdrop.
        top.addEventListener("mousedown", function (e) { if (e.target === top) ov.close(); });
        top.showModal();
      } else {
        top.popover = "auto";
        top.addEventListener("toggle", function (e) {
          if (e.newState !== "closed" || ov.top !== top) return;
          ov.shut = { anchor: o.anchor, t: Date.now() };
          ov.close();
        });
        top.showPopover();
      }
      box.focus();
      return true;
    },
    // Puts a position:fixed box beside `anchor`, using the box's measured size. An anchor that is
    // scrolled out of view is ignored: the box goes top-center, under a pinned header or at 12vh
    // like the centered overlays. It flips above the anchor when it would overflow below, and is
    // clamped inside the viewport. It re-places on resize and on scroll (rather than closing on
    // scroll) so a box stays glued to a visible trigger and long lists keep their place; a
    // ResizeObserver covers content that arrives late.
    place: function (box, anchor) {
      var M = 8;
      function go() {
        if (!box.isConnected) return;
        var vw = document.documentElement.clientWidth, vh = window.innerHeight;
        var w = box.offsetWidth, h = box.offsetHeight;
        var r = anchor && anchor.isConnected ? anchor.getBoundingClientRect() : null;
        var seen = r && r.width + r.height > 0 && r.bottom > 0 && r.top < vh;
        seen = seen && r.right > 0 && r.left < vw;
        var left, top;
        if (seen) {
          left = r.left;
          top = r.bottom + 6;
          if (top + h > vh - M && r.top - 6 - h >= M) top = r.top - 6 - h;
        } else {
          var hd = document.querySelector("header.top");
          var pinned = hd && /^(sticky|fixed)$/.test(getComputedStyle(hd).position);
          left = (vw - w) / 2;
          top = pinned ? hd.getBoundingClientRect().bottom + 8 : vh * 0.12;
        }
        box.style.left = Math.max(M, Math.min(left, vw - w - M)) + "px";
        box.style.top = Math.max(M, Math.min(top, vh - h - M)) + "px";
      }
      go();
      window.addEventListener("resize", go);
      window.addEventListener("scroll", go, { passive: true });
      var ro = window.ResizeObserver ? new ResizeObserver(go) : null;
      if (ro) ro.observe(box);
      ov.unplace = function () {
        window.removeEventListener("resize", go);
        window.removeEventListener("scroll", go);
        if (ro) ro.disconnect();
        ov.unplace = null;
      };
    },
    unplace: null,
    close: function () {
      var top = ov.top;
      if (!top) return;
      if (ov.unplace) ov.unplace();
      var from = ov.from, done = ov.onClose;
      ov.name = ov.top = ov.from = ov.onClose = null;
      top.remove();
      if (done) done();
      var at = document.activeElement;
      var lost = !at || at === document.body;
      if (lost && from && from.focus && document.contains(from)) from.focus();
    },
    // The "g" chord: nav.js arms it, and actions.js (capture phase, runs first) leaves the
    // armed second key to nav.js, so both read one timer.
    chord: false, chordTimer: null,
    armChord: function () {
      ov.chord = true;
      clearTimeout(ov.chordTimer);
      ov.chordTimer = setTimeout(function () { ov.chord = false; }, 1200);
    },
    takeChord: function () {
      var c = ov.chord;
      ov.chord = false;
      clearTimeout(ov.chordTimer);
      return c;
    }
  };


  // ---- boxes ----------------------------------------------------------------
  // Anchored to a toggle button (`btn`, whose aria-expanded follows it): a popover. Otherwise a
  // modal dialog.
  function overlay(cls, label, btn) {
    var box = el("div", "ov " + cls), top = box;
    if (!btn) { top = el("dialog", "ov-back"); top.appendChild(box); }
    var done = btn ? function () { btn.setAttribute("aria-expanded", "false"); } : null;
    if (!ov.open(cls, top, box, { label: label, anchor: btn, onClose: done })) return null;
    if (btn) btn.setAttribute("aria-expanded", "true");
    return box;
  }
  // A modal window with a named head: `o` is
  // {name, cls, back, label, title, id, tag, anchor, onClose}.
  // `id` names the head and is required as a literal, so the chrome id scan sees it.
  // The window is a <dialog> labelled by its h2; `open()` shows it and returns false when a
  // light-dismiss swallowed the click.
  function dialog(o) {
    var dlg = el("dialog", "ov-back" + (o.back ? " " + o.back : ""));
    var box = el(o.tag || "div", "ov " + o.cls);
    var h = el("h2", o.cls + "-head", o.title);
    h.id = o.id;
    dlg.setAttribute("aria-labelledby", h.id);
    dlg.appendChild(box);
    box.appendChild(h);
    return {
      dlg: dlg, box: box, head: h,
      open: function () {
        return ov.open(o.name || o.cls, dlg, box,
          { label: o.label || o.title, anchor: o.anchor, onClose: o.onClose });
      }
    };
  }

  // ---- menu -----------------------------------------------------------------
  // `o` is {name, cls, label, anchor, from, onClose, items}. An item is one of
  //   {label, key, fn, cls, off, tip}  an entry: `key` shows as a kbd and works while the menu
  //                                    is open; `off` marks it aria-disabled (fn still runs, so
  //                                    the caller can say why)
  //   {head: "Copy"}                   a group head
  //   {sep: true}                      a rule
  //   {note: "text", cls}              a line that is no entry
  //   {node: li}                       a ready item (a link)
  // Returns {box, items} or null when the open was swallowed.
  function menu(o) {
    var box = el("div", "ov anchored " + (o.cls || ""));
    var list = el("ul", "ov-list");
    list.setAttribute("role", "presentation");
    box.appendChild(list);
    var entries = [], fns = [], keys = {};
    var sel = 0;
    function focus(i) {
      sel = Math.max(0, Math.min(entries.length - 1, i));
      entries.forEach(function (x, j) { x.classList.toggle("on", j === sel); });
      entries[sel].focus();
    }
    o.items.forEach(function (it) {
      if (it.head != null) {
        var h = el("li", "grp", it.head);
        h.setAttribute("role", "presentation");
        list.appendChild(h);
      } else if (it.sep) {
        var s = el("li", "sep");
        s.setAttribute("role", "separator");
        list.appendChild(s);
      } else if (it.note != null) {
        var n = el("li", it.cls || "", it.note);
        n.setAttribute("role", "presentation");
        list.appendChild(n);
      } else if (it.node) {
        list.appendChild(it.node);
      } else {
        var li = el("li", it.cls || "");
        li.setAttribute("role", "menuitem");
        li.tabIndex = -1;
        li.appendChild(el("span", "name", it.label));
        if (it.key) li.appendChild(el("kbd", "", it.key));
        if (it.off) {
          li.classList.add("off");
          li.setAttribute("aria-disabled", "true");
          if (it.tip) li.setAttribute("data-tip", it.tip);
        }
        li.addEventListener("click", function (e) { it.fn(e, li); });
        li.addEventListener("mousemove", function () { focus(entries.indexOf(li)); });
        list.appendChild(li);
        if (it.key && !(it.key in keys)) keys[it.key] = entries.length;
        entries.push(li);
        fns.push(it.fn);
      }
    });
    // The key press itself is handed to the item, so a user action sees a trusted event.
    box.addEventListener("keydown", function (e) {
      e.stopPropagation();
      if (e.key === "Escape" || e.key === "Tab") return;
      if (e.key === "ArrowDown") focus(sel + 1);
      else if (e.key === "ArrowUp") focus(sel - 1);
      else if (e.key === "Enter" || e.key === " ") fns[sel](e, entries[sel]);
      else if (e.key in keys) { focus(keys[e.key]); fns[keys[e.key]](e, entries[keys[e.key]]); }
      else return;
      e.preventDefault();
    });
    var opened = ov.open(o.name || "menu", box, box,
      { menu: true, label: o.label, from: o.from, anchor: o.anchor, onClose: o.onClose });
    if (!opened) return null;
    if (o.anchor !== undefined) ov.place(box, o.anchor);
    focus(0);
    return { box: box, items: entries };
  }

  // ---- picker ---------------------------------------------------------------
  // A filter field over a list inside `box`: arrows or ctrl-n/p move, Enter chooses.
  function picker(box, placeholder, getItems, render, choose, hint, none) {
    var input = el("input", "ov-input");
    input.placeholder = placeholder;
    input.setAttribute("aria-label", placeholder);
    input.autocomplete = "off";
    input.spellcheck = false;
    var list = el("ul", "ov-list");
    list.setAttribute("role", "listbox");
    list.setAttribute("aria-label", placeholder);
    var foot = el("div", "ov-foot", hint || "");
    box.appendChild(input);
    box.appendChild(list);
    box.appendChild(foot);
    var shown = [], sel = 0;
    function paint() {
      list.textContent = "";
      shown.forEach(function (it, i) {
        var li = el("li", i === sel ? "on" : "");
        li.setAttribute("role", "option");
        li.setAttribute("aria-selected", i === sel ? "true" : "false");
        render(li, it, input.value);
        li.addEventListener("mousedown", function (e) { e.preventDefault(); choose(it); });
        li.addEventListener("mousemove", function () { if (sel !== i) { sel = i; mark(); } });
        list.appendChild(li);
      });
      if (!shown.length) {
        var none_ = el("li", "none", none || "No matches");
        none_.setAttribute("role", "presentation");
        list.appendChild(none_);
      }
    }
    function mark() {
      var kids = list.children;
      for (var i = 0; i < kids.length; i++) {
        kids[i].classList.toggle("on", i === sel);
        if (kids[i].getAttribute("role") === "option") {
          kids[i].setAttribute("aria-selected", i === sel ? "true" : "false");
        }
      }
      var cur = kids[sel];
      if (cur && cur.scrollIntoView) cur.scrollIntoView({ block: "nearest" });
    }
    function refresh() {
      shown = getItems(input.value.trim().toLowerCase());
      sel = 0;
      paint();
    }
    input.addEventListener("input", refresh);
    input.addEventListener("keydown", function (e) {
      if (e.key === "ArrowDown" || (e.ctrlKey && e.key === "n")) {
        sel = Math.min(sel + 1, shown.length - 1);
        mark();
        e.preventDefault();
      } else if (e.key === "ArrowUp" || (e.ctrlKey && e.key === "p")) {
        sel = Math.max(sel - 1, 0);
        mark();
        e.preventDefault();
      }
      else if (e.key === "Enter") { if (shown[sel]) choose(shown[sel], e); e.preventDefault(); }
    });
    input.focus();
    return { refresh: refresh, input: input };
  }

  window.gtUi = {
    el: el, overlay: overlay, dialog: dialog, menu: menu, picker: picker,
    post: post, note: note, run: run, explain: explain,
  };
})();


// Scripts behind a gesture load on first use. gtLazy(name, done) adds <name>.js once, beside
// this script, and calls done when it has run. The server renders the triggers.
(function () {
  "use strict";
  var HERE = document.currentScript ? document.currentScript.src : location.href;
  // This script's own ?v=, so a file it adds is the same build's, cached as long.
  var V = new URL(HERE).search;
  var body = document.body;
  var STATIC = body.dataset.static !== undefined;
  // False until every deferred script has run (see gtLazy). This file must be deferred, so it
  // runs before DOMContentLoaded. Loaded any later (async, injected) the event is already
  // gone, so a finished document counts as parsed instead of waiting forever.
  var parsed = document.readyState === "complete";
  document.addEventListener("DOMContentLoaded", function () { parsed = true; });
  var CSS = {
    send: "send.css", card: "card.css", checkpoints: "checkpoints.css", basket: "basket.css"
  };
  var state = {};
  window.gtLazy = function (name, done) {
    var s = state[name];
    if (!s) {
      s = state[name] = { ready: false, wait: [] };
      // Wait for the stylesheet too, or the window opens unstyled.
      var left = CSS[name] ? 2 : 1;
      var one = function () {
        if (--left > 0) return;
        s.ready = true;
        // Checks wait for this: keys sent before the script ran are lost (data-<name>-ready).
        var key = name.replace(/-(\w)/g, function (m, c) { return c.toUpperCase(); });
        document.documentElement.dataset[key + "Ready"] = "1";
        s.wait.splice(0).forEach(function (f) { f(); });
      };
      if (CSS[name]) {
        var l = document.createElement("link");
        l.rel = "stylesheet";
        l.href = new URL(CSS[name] + V, HERE).href;
        l.onload = l.onerror = one;
        document.head.appendChild(l);
      }
      var t = document.createElement("script");
      t.src = new URL(name + ".js" + V, HERE).href;
      t.onload = one;
      // An added script runs as soon as it arrives, which on a cached reload can be before
      // nav.js, deferred after this file, has set window.gtNav. Add it once every deferred
      // script has run: they all run before DOMContentLoaded.
      if (parsed) document.head.appendChild(t);
      else document.addEventListener("DOMContentLoaded", function () {
        document.head.appendChild(t);
      });
    }
    if (!done) return;
    if (s.ready) done(); else s.wait.push(done);
  };
  function meta(n) { return document.querySelector('meta[name="' + n + '"]'); }
  var off = meta("gt-off");
  var OFF = off ? off.content.split(" ") : [];
  var act = meta("gitterrace-actions");
  var chords = false;
  try {
    chords = !!act && JSON.parse(act.dataset.menu || "[]").some(function (a) { return a.key; });
  } catch (e) { chords = false; }
  function typing(t) {
    return t && (/^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName) || t.isContentEditable);
  }
  function free(e) {
    var ov = window.gtOverlay;
    if (e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return false;
    return !(ov && (ov.name || ov.chord)) && !(window.gtKeysOff && window.gtKeysOff());
  }

  // Outline and filter help: only where the page has one.
  if (document.querySelector("[data-outline], [data-filter-help]")) window.gtLazy("outline");

  // The file card and the hot badges: only where the page names a fragment.
  if (document.querySelector("[data-card]")) window.gtLazy("card");

  // The review basket: its button is server rendered, so the panel and the count load with it.
  if (document.getElementById("basketbtn")) window.gtLazy("basket");

  // Folded diff files: only where the page has one, or once a live refresh brings one.
  function withDiffs() {
    if (document.querySelector("[data-load-diff]")) window.gtLazy("diffs");
    if (!document.querySelector("section.file[data-path]")) return;
    window.gtLazy("diffs-viewed");
    if (document.querySelector("[data-difftools]")) window.gtLazy("diffs-find");
    if (document.querySelector("[data-rail]")) window.gtLazy("diffs-rail");
    if (document.querySelector("[data-cpbar]")) window.gtLazy("checkpoints");
  }
  withDiffs();
  document.addEventListener("gt:live-refreshed", withDiffs);

  // Pickers: "b", a click on a switcher, a live repository change or ?open=refs.
  var pickers = false;
  function withPickers(done) { pickers = true; window.gtLazy("pickers", done); }
  document.addEventListener("keydown", function (e) {
    var shortcutsOff = window.gtKeysOff && window.gtKeysOff();
    if (shortcutsOff) return;
    // nav.js handles "b" once the pickers are here.
    if (pickers || e.key !== "b" || !free(e)) return;
    e.preventDefault();
    withPickers(function () { window.gtPickers.openRefs(); });
  });
  ["refbtn", "repobtn"].forEach(function (id) {
    var b = document.getElementById(id);
    if (!b) return;
    b.addEventListener("click", function first() {
      b.removeEventListener("click", first);
      if (!pickers) withPickers(function () { b.click(); });
    });
  });
  document.addEventListener("gt:repos-changed", function () { if (!pickers) withPickers(); });
  if (/[?&]open=refs/.test(location.search)) withPickers();

  // Action menu: none in an export, which has no server.
  if (STATIC) return;
  // The actions note is rendered by the server and refreshed on show and focus. No timer: WebKit
  // caps connections per host.
  var noteEl = document.getElementById("actnote");
  function pollNote() {
    if (!noteEl || document.hidden || OFF.indexOf("actions") >= 0) return;
    fetch("/_actions/status", { cache: "no-store" })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (j) {
        if (!j) return;
        var line = noteEl.firstElementChild;
        if (!j.note) { noteEl.hidden = true; return; }
        if (line.textContent !== j.note) line.textContent = j.note;
        noteEl.hidden = false;
      })
      .catch(function () {});
  }
  pollNote();
  document.addEventListener("visibilitychange", pollNote);
  window.addEventListener("focus", pollNote);

  var actions = false;
  function withActions(done) { actions = true; window.gtLazy("actions", done); }
  // A chord runs a user action, which needs a real key press: load at once.
  if (chords) withActions();
  // ".": keys typed while loading (". s") are held, then replayed in order.
  var held = null;
  document.addEventListener("keydown", function (e) {
    var shortcutsOff = window.gtKeysOff && window.gtKeysOff();
    if (shortcutsOff) return;
    if (held) { e.preventDefault(); e.stopImmediatePropagation(); held.push(e.key); return; }
    if (actions || e.key !== "." || !free(e)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    held = [e.key];
    withActions(function () {
      var keys = held;
      held = null;
      keys.forEach(function (key) {
        var ev = new KeyboardEvent("keydown", { key: key, bubbles: true, cancelable: true });
        (document.activeElement || document.body).dispatchEvent(ev);
      });
    });
  }, true);
  ["actpage", "actcommit"].forEach(function (id) {
    var b = document.getElementById(id);
    if (!b) return;
    b.addEventListener("click", function first() {
      b.removeEventListener("click", first);
      if (!actions) withActions(function () { b.click(); });
    });
  });
  // Floating triggers come from the menu's script: load it on the first sign of one.
  var HOVER = ".diff .hh, table.blame tr[id^=L], tr[data-act]";
  document.addEventListener("mouseover", function (e) {
    var h = !actions && e.target.closest && e.target.closest(HOVER);
    if (!h) return;
    withActions(function () { h.dispatchEvent(new MouseEvent("mouseover", { bubbles: true })); });
  });
  document.addEventListener("selectionchange", function () {
    var s = window.getSelection();
    if (!actions && s && !s.isCollapsed) {
      withActions(function () { document.dispatchEvent(new Event("selectionchange")); });
    }
  });
  function lines() { return /^#L\d/.test(location.hash); }
  if (lines() || document.querySelector(".src .l.sel, table.code tr.sel")) withActions();
  window.addEventListener("hashchange", function () { if (!actions && lines()) withActions(); });
})();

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
        var unit = wait === "1" ? "second" : "seconds";
        paint("A code was just sent. Use it, or ask again in " + wait + " " + unit + ".",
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
