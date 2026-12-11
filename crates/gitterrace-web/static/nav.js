// Keyboard shortcuts, file finder, line selection and copy buttons.
// Vanilla JS, no dependencies. Everything degrades to plain links without it.
(function () {
  "use strict";
  var body = document.body;
  var rev = body.dataset.rev || "HEAD";
  var commit = body.dataset.commit || "";
  var revEnc = encodeURIComponent(rev);
  // Repository prefix ("" or "/r/NAME"); every in-app URL starts with it.
  var meta = document.querySelector('meta[name="gt-base"]');
  var B = meta ? meta.content : "";
  function local(p) { return B && p.indexOf(B + "/") === 0 ? p.slice(B.length) : p; }
  // Features the config switched off (`gt-off`): no key, entry or fetch leads to them.
  var offMeta = document.querySelector('meta[name="gt-off"]'), OFF = offMeta ? offMeta.content.split(" ") : [];
  function isOff(f) { return OFF.indexOf(f) >= 0; }
  var STATIC = document.body.dataset.static !== undefined; // an export: no server, no /api
  // The overlay, menu and picker builders live in app.js (loaded first).
  var ui = window.gtUi, ov = window.gtOverlay, el = ui.el;
  // The one place JS writes a date: the relative text, with the full date as the hover tip.
  // `w` is a When from the API: {text, datetime, tip}.
  function whenEl(w, cls) {
    var e = el(w.datetime ? "time" : "span", cls, w.text);
    if (w.datetime) {
      e.setAttribute("datetime", w.datetime);
      e.setAttribute("data-tip", w.tip);
      e.tabIndex = 0;
    }
    return e;
  }
  function typing(t) {
    // A radio takes no text: page keys still work on a view switch.
    if (t && t.type === "radio") return false;
    return t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable);
  }
  // Single-key shortcuts can be turned off (WCAG 2.1.4). The choice lives in localStorage like
  // the theme; "?" stays so the sheet, and the switch in it, is always reachable.
  var KEYS_STORE = "gitterrace-keys";
  function keysOff() {
    try { return localStorage.getItem(KEYS_STORE) === "off"; } catch (e) { return false; }
  }
  function setKeysOff(off) {
    try {
      if (off) localStorage.setItem(KEYS_STORE, "off"); else localStorage.removeItem(KEYS_STORE);
    } catch (e) {}
  }
  window.gtKeysOff = keysOff;
  window.gtTyping = typing;

  // Search is a button. Opening it takes the whole bar. Escape, or focus leaving it empty,
  // folds it again. Returns false when there is no search box, so "/" falls through.
  var bar = document.querySelector(".topbar");
  var q = document.getElementById("q");
  function openSearch() {
    if (!q) return false;
    if (bar) bar.classList.add("searching");
    q.focus();
    q.select();
    return true;
  }
  function foldSearch() { if (bar) bar.classList.remove("searching"); }
  var sbtn = document.getElementById("searchbtn");
  if (sbtn) sbtn.addEventListener("click", openSearch);
  if (q) {
    q.addEventListener("keydown", function (e) { if (e.key === "Escape") { q.blur(); foldSearch(); } });
    q.addEventListener("blur", function () { if (!q.value) foldSearch(); });
  }

  // What pickers.js builds on; the function declarations below are hoisted.
  window.gtNav = {
    B: B, STATIC: STATIC, ov: ov, el: el, whenEl: whenEl, inRepo: local, isOff: isOff
  };

  // Subsequence match with a score favoring file-name hits, word starts and short paths.
  function score(q, path) {
    var p = path.toLowerCase(), qi = 0, s = 0, last = -2, base = p.lastIndexOf("/") + 1;
    for (var i = 0; i < p.length && qi < q.length; i++) {
      if (p[i] === q[qi]) {
        s += 1;
        if (i === last + 1) s += 3;
        var prev = i ? p[i - 1] : "/";
        if (prev === "/" || prev === "_" || prev === "-" || prev === ".") s += 4;
        if (i >= base) s += 2;
        last = i;
        qi++;
      }
    }
    if (qi < q.length) return -1;
    if (p.indexOf(q, base) >= 0) s += 15;
    return s - path.length * 0.05;
  }

  // ---- file finder --------------------------------------------------------
  var files = null, filesPending = null;
  function loadFiles() {
    if (files) return Promise.resolve(files);
    if (!filesPending) {
      filesPending = STATIC ? Promise.resolve([]) : fetch(B + "/api/files/" + revEnc).then(function (r) { return r.json(); }).then(function (l) { files = l; return l; });
    }
    return filesPending;
  }
  function openFinder() {
    var box = ui.overlay("finder", "Go to file");
    var p = ui.picker(box, "Go to file", function (q) {
      if (!files) return [];
      if (!q) return files.slice(0, 50).map(function (f) { return { f: f, pos: [] }; });
      var parts = q.split(/\s+/).filter(Boolean), out = [];
      for (var i = 0; i < files.length && out.length < 5000; i++) {
        var sc = 0;
        for (var k = 0; k < parts.length && sc >= 0; k++) {
          var s = score(parts[k], files[i]);
          sc = s < 0 ? -1 : sc + s;
        }
        if (sc >= 0) out.push({ f: files[i], s: sc });
      }
      out.sort(function (a, b) { return b.s - a.s; });
      return out.slice(0, 50);
    }, function (li, it, q) {
      var i = it.f.lastIndexOf("/");
      li.appendChild(el("span", /\.(png|jpe?g|gif|webp|avif|bmp|ico|svg)$/i.test(it.f) ? "ico img" : "ico file", ""));
      li.appendChild(el("span", "name", it.f.slice(i + 1)));
      if (i >= 0) li.appendChild(el("span", "dir", it.f.slice(0, i)));
    }, function (it, e) {
      var url = B + "/blob/" + revEnc + "/" + it.f.split("/").map(encodeURIComponent).join("/");
      if (e && (e.metaKey || e.ctrlKey)) window.open(url, "_blank"); else location.href = url;
    }, "Enter to open, Esc to close");
    var status = el("div", "ov-status", "Loading files...");
    box.insertBefore(status, box.children[1]);
    loadFiles().then(function () { status.remove(); p.refresh(); }, function () { status.textContent = "Could not load the file list"; });
  }


  // ---- shortcut sheet -----------------------------------------------------
  // The sheet reads keys.json, the one list the docs' Keys table is built from too. It loads
  // when the sheet first opens, from beside this script.
  var HERE = document.currentScript ? document.currentScript.src : location.href;
  var keyList = null;
  function loadKeyList() {
    if (keyList) return Promise.resolve(keyList);
    return fetch(new URL("keys.json" + new URL(HERE).search, HERE).href).then(function (r) { return r.json(); })
      .then(function (l) { keyList = l; return l; });
  }
  // Action chords: "a" then the key the user gave an action in actions.toml.
  function actionChords() {
    var m = document.querySelector('meta[name="gitterrace-actions"]'), list = [];
    try { list = m ? JSON.parse(m.dataset.menu || "[]") : []; } catch (e) { list = []; }
    return list.filter(function (a) { return a.key; }).map(function (a) { return ["a " + a.key, a.label]; });
  }
  function openHelp() {
    var box = ui.overlay("help", "Keyboard shortcuts"), dl = el("dl", "keys");
    if (!box) return;
    var sw = el("label", "keys-switch"), cb = el("input");
    cb.type = "checkbox";
    cb.id = "keys-off";
    cb.checked = keysOff();
    cb.addEventListener("change", function () { setKeysOff(cb.checked); });
    sw.append(cb, el("span", "", "Turn off single-key shortcuts (? still opens this sheet)"));
    box.append(el("h2", "", "Keyboard shortcuts"), sw, dl);
    // A chord is one unit: keys close together, joined by a muted "then" ("j / k" reads "or").
    loadKeyList().then(function (list) {
      list.filter(function (x) { return !x.feature || !isOff(x.feature); }).map(function (x) { return [x.keys, x.help]; }).concat(actionChords()).forEach(function (s) {
        var alt = s[0].indexOf(" / ") > 0, dt = dl.appendChild(el("dt"));
        s[0].split(alt ? " / " : " ").forEach(function (k, i) {
          if (i > 0) dt.appendChild(el("span", "muted", alt ? "or" : "then"));
          dt.appendChild(el("kbd", "", k));
        });
        dl.appendChild(el("dd", "", s[1]));
      });
    }, function () { dl.appendChild(el("dd", "", "Could not load the shortcut list")); });
  }

  // ---- permalink ----------------------------------------------------------
  function permalink() {
    if (!commit) { toast("No commit for this page"); return; }
    var parts = local(location.pathname).split("/");
    if (["tree", "blob", "blame", "log", "raw"].indexOf(parts[1]) >= 0 && parts.length > 2) parts[2] = commit;
    var path = B + parts.join("/");
    history.replaceState(null, "", path + location.search + location.hash);
    window.gtCopy(location.href, "Permalink copied");
  }

  // ---- list navigation ----------------------------------------------------
  var cursor = -1;
  function rows() { return Array.prototype.slice.call(document.querySelectorAll("ul.log > li, .hits > header, .hits tr.hit")); }
  function move(d) {
    var r = rows();
    if (!r.length) return;
    cursor = Math.max(0, Math.min(r.length - 1, cursor + d));
    r.forEach(function (x, i) { x.classList.toggle("cur", i === cursor); });
    r[cursor].scrollIntoView({ block: "center" });
  }
  function openCurrent() {
    var r = rows();
    var a = r[cursor] && r[cursor].querySelector("a");
    if (a) location.href = a.href;
  }

  // "]" and "[" focus the next or previous diff file: after the focused one, else from the top
  // of the window.
  // With a review order panel the files come in its order (riskiest first), the files it does
  // not score after them in page order.
  function fileHeads() {
    var hs = Array.prototype.slice.call(document.querySelectorAll("section.file > header"));
    var order = Array.prototype.map.call(document.querySelectorAll("[data-rplan-path]"),
      function (li) { return li.dataset.rplanPath; });
    if (!order.length) return hs;
    function rank(h) {
      var i = order.indexOf(h.parentNode.dataset.path);
      return i < 0 ? order.length : i;
    }
    return hs.map(function (h, n) { return [rank(h), n, h]; }).sort(function (a, b) {
      return a[0] - b[0] || a[1] - b[1];
    }).map(function (x) { return x[2]; });
  }
  function jumpFile(d) {
    var hs = fileHeads(), ordered = hs.length > 1 && document.querySelector("[data-rplan-path]");
    var at = document.activeElement.closest && document.activeElement.closest("section.file");
    var i = at ? hs.indexOf(at.firstElementChild) : -1;
    if (i < 0 && ordered) {
      i = d > 0 ? -1 : hs.length;
    } else if (i < 0) {
      i = d > 0 ? hs.length : -1;
      for (var n = 0; n < hs.length; n++) {
        var t = hs[n].getBoundingClientRect().top;
        if (d > 0 ? t > 1 : t >= -1) { i = d > 0 ? n - 1 : n; break; }
      }
    }
    var to = hs[Math.max(0, Math.min(hs.length - 1, i + d))];
    if (to) { to.focus(); to.scrollIntoView({ block: "start" }); }
  }

  // ---- keys ---------------------------------------------------------------
  // Single page keys: g, t, /, y, b, ?, j, k, Enter. RESERVED_KEYS in the actions config
  // refuses the letters among them as action keys; a test pins the two lists together.
  var goto = { c: B + "/", i: B + "/stats", b: B + "/refs", l: B + "/log/" + revEnc, s: B + "/search" };
  // A page with no repository (settings) searches the repository its form names.
  if (q && q.form) goto.s = new URL(q.form.action, location.href).pathname;
  if (isOff("insights")) delete goto.i;
  if (isOff("search")) delete goto.s;
  document.addEventListener("keydown", function (e) {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === "Escape") { if (ov.name) ov.close(); else if (typing(e.target)) e.target.blur(); return; }
    // actions.js handles its "a" chord in the capture phase and marks the key handled; the
    // action menu is its own overlay.
    if (typing(e.target) || ov.name || e.defaultPrevented) return;
    var k = e.key;
    if (keysOff() && k !== "?") return;
    if (ov.takeChord()) {
      // The second key belongs to the chord even with no target, so "g a" never arms "a".
      e.preventDefault();
      if (goto[k]) location.href = goto[k];
      return;
    }
    if (k === "g") { ov.armChord(); }
    else if (k === "t") { openFinder(); e.preventDefault(); }
    else if (k === "/") { if (openSearch()) e.preventDefault(); }
    else if (k === "y") { permalink(); }
    else if (k === "b") { if (window.gtPickers) window.gtPickers.openRefs(); e.preventDefault(); }
    else if (k === "?") { openHelp(); e.preventDefault(); }
    else if (k === "]") jumpFile(1);
    else if (k === "[") jumpFile(-1);
    else if (k === "j") move(1);
    else if (k === "k") move(-1);
    else if (k === "Enter" && cursor >= 0) openCurrent();
  });

  // ---- line selection on blob and blame pages -------------------------------
  var code = document.querySelector(".card .src");
  function paintLines() {
    var m = /^#L(\d+)(?:-L?(\d+))?$/.exec(location.hash);
    var prev = document.querySelectorAll(".src .sel");
    for (var i = 0; i < prev.length; i++) prev[i].classList.remove("sel");
    if (!m) return;
    var a = +m[1], b = m[2] ? +m[2] : a;
    if (b < a) { var t = a; a = b; b = t; }
    for (var n = a; n <= b && n - a < 5000; n++) {
      var row = document.getElementById("L" + n);
      if (row) row.classList.add("sel");
    }
  }
  if (code && code.querySelector("[id^=L]")) {
    var anchor = null;
    code.addEventListener("click", function (e) {
      var a = e.target.closest && e.target.closest(".l");
      if (!a || e.clientX - a.getBoundingClientRect().left > 8 * parseFloat(getComputedStyle(a).fontSize)) return;
      var n = +a.id.slice(1);
      e.preventDefault();
      var h;
      if (e.shiftKey && anchor) h = "#L" + Math.min(anchor, n) + "-L" + Math.max(anchor, n);
      else { anchor = n; h = "#L" + n; }
      history.replaceState(null, "", location.pathname + location.search + h);
      paintLines();
    });
    window.addEventListener("hashchange", paintLines);
    paintLines();
  }

  // ---- big files arrive with only the first screen highlighted ---------------
  var plain = document.querySelector(".src[data-hl]");
  if (plain) {
    var chunks = plain.querySelectorAll(".ch");
    var hlUrl = location.pathname.replace("/blob/", "/hl/");
    fetch(hlUrl).then(function (r) { return r.ok ? r.text() : null; }).then(function (html) {
      if (html === null || chunks.length < 3) return;
      var sel = plain.querySelectorAll(".sel");
      var ids = [];
      for (var i = 0; i < sel.length; i++) ids.push(sel[i].id);
      for (var j = chunks.length - 1; j >= 2; j--) chunks[j].remove();
      chunks[1].insertAdjacentHTML("afterend", html);
      for (var k = 0; k < ids.length; k++) { var el = document.getElementById(ids[k]); if (el) el.classList.add("sel"); }
    }).catch(function () {});
  }

  // ---- a long blame arrives a page at a time: the last row of each page names the next. It
  // loads when it scrolls near, or at once while a #L anchor points past the loaded lines.
  function wantedLine() {
    var m = /^#L(\d+)/.exec(location.hash);
    return m && !document.getElementById("L" + m[1]) ? +m[1] : 0;
  }
  function loadBlame(row) {
    if (row.dataset.busy) return;
    row.dataset.busy = "1";
    if (blameObs) blameObs.unobserve(row);
    var got = function (r) { if (!r.ok) throw r; return r.text(); };
    fetch(row.dataset.more).then(got).then(function (h) {
      row.insertAdjacentHTML("afterend", h);
      row.remove();
      paintLines();
      var next = document.querySelector("tr[data-more]");
      if (next && blameObs && !wantedLine()) blameObs.observe(next);
      else if (next) loadBlame(next);
    }, function () {
      delete row.dataset.busy;
      if (blameObs) blameObs.observe(row);
    });
  }
  var blameObs = window.IntersectionObserver ? new IntersectionObserver(function (es) {
    es.forEach(function (x) { if (x.isIntersecting) loadBlame(x.target); });
  }, { rootMargin: "2000px 0px" }) : null;
  var blameMore = document.querySelector("tr[data-more]");
  if (blameMore) {
    if (wantedLine() || !blameObs) loadBlame(blameMore);
    else blameObs.observe(blameMore);
    window.addEventListener("hashchange", function () {
      var row = document.querySelector("tr[data-more]");
      if (row && wantedLine()) loadBlame(row);
    });
  }

  // ---- copy buttons ---------------------------------------------------------
  Array.prototype.forEach.call(document.querySelectorAll("[data-copyable]"), function (card) {
    var b = el("button", "copy float sm", "Copy");
    b.type = "button";
    b.setAttribute("data-tip", "Copy file contents");
    b.addEventListener("click", function () {
      var cells = card.querySelectorAll(".src .l, td.c");
      window.gtCopy(Array.prototype.map.call(cells, function (c) { return c.textContent; }).join("\n") + "\n", "Copied file", b);
    });
    card.style.position = "relative";
    card.appendChild(b);
  });
  // Not on diagrams: mermaid reads the block's text, so a button inside it becomes a node.
  Array.prototype.forEach.call(document.querySelectorAll(".markdown-body pre:not(.mermaid)"), function (pre) {
    var b = el("button", "copy float sm", "Copy");
    b.type = "button";
    // The button sits inside the pre, so its own label would ride along in textContent.
    b.addEventListener("click", function () {
      var c = pre.cloneNode(true);
      Array.prototype.forEach.call(c.querySelectorAll(".copy"), function (x) { x.remove(); });
      window.gtCopy(c.textContent, "Copied", b);
    });
    pre.style.position = "relative";
    pre.appendChild(b);
  });
  document.addEventListener("click", function (e) {
    var t = e.target.closest && e.target.closest("[data-copy],[data-copy-url]");
    if (!t) return;
    if (t.dataset.copy) {
      var what = t.dataset.copyLabel || "sha";
      window.gtCopy(t.dataset.copy, "Copied " + what, t);
    } else {
      var parts = local(location.pathname).split("/");
      if (commit && parts.length > 2) parts[2] = commit;
      // links.style = "gitterrace": the same file as gitterrace://<id>/<sha>/<path>#L..
      var rm = document.querySelector('meta[name="gt-repo"]');
      if (rm && rm.dataset.link === "gitterrace" && rm.dataset.id && commit && parts[1] === "blob") {
        var hash = /^#L\d+(-L\d+)?$/.test(location.hash) ? location.hash : "";
        window.gtCopy("gitterrace://" + rm.dataset.id + "/" + commit + "/" + parts.slice(3).join("/") + hash, "Permalink copied", t);
        return;
      }
      window.gtCopy(location.origin + B + parts.join("/") + location.search + location.hash, "Permalink copied", t);
    }
  });

  // ---- last commit column -----------------------------------------------------
  var table = document.querySelector("table.entries[data-last]");
  // A static export has no API: leave the column empty rather than fetch a 404.
  if (table && document.body.dataset.static === undefined) {
    fetch(table.dataset.last.replace(/\/$/, "")).then(function (r) { return r.json(); }).then(function (list) {
      var by = {};
      list.forEach(function (c) { by[c.name] = c; });
      Array.prototype.forEach.call(table.querySelectorAll("td.lc"), function (td) {
        var c = by[td.dataset.name];
        if (!c) return;
        var a = el("a", "subj", c.subject);
        a.title = c.subject;
        a.href = B + "/commit/" + c.id;
        td.appendChild(a);
        // The age gets its own right-aligned column, so the
        // message can use all the width between name and age.
        var age = el("td", "ago");
        age.appendChild(whenEl(c.when));
        td.parentNode.insertBefore(age, td.nextSibling);
      });
      table.classList.add("has-last");
    }).catch(function () {});
  }

  // ---- screenshot hooks: ?open=finder|help -------------------------------
  var want = /[?&]open=(finder|help)/.exec(location.search);
  if (want) {
    if (want[1] === "finder") { openFinder(); var qm = /[?&]fq=([^&]*)/.exec(location.search); if (qm) setTimeout(function () { var i = document.querySelector(".ov-input"); if (i) { i.value = decodeURIComponent(qm[1]); i.dispatchEvent(new Event("input")); } }, 300); }
    else openHelp();
  }
})();

(function () {
  var root = document.documentElement;
  var btn = document.getElementById("theme");
  var order = ["system", "light", "dark"];
  function current() {
    return root.dataset.theme || "system";
  }
  function label() {
    if (btn) btn.setAttribute("data-tip", "Theme: " + current() + " (click to change)");
  }
  if (btn) {
    label();
    btn.addEventListener("click", function () {
      var next = order[(order.indexOf(current()) + 1) % 3];
      if (next === "system") delete root.dataset.theme;
      else root.dataset.theme = next;
      try {
        if (next === "system") localStorage.removeItem("gitterrace-theme");
        else localStorage.setItem("gitterrace-theme", next);
      } catch (e) {}
      label();
    });
  }
  // One rule for every segmented control: when its choices do not fit one row beside the
  // caption, the native select takes their place.
  var segBoxes = Array.prototype.slice.call(document.querySelectorAll("[data-seg-select]"));
  function fitSegs() {
    segBoxes.forEach(function (box) {
      box.classList.remove("narrow");
      // The row of choices, not its box: an inline box at full width lets the row spill.
      var segs = box.querySelector(".segs");
      var limit = Math.min(
        document.documentElement.clientWidth, box.parentElement.getBoundingClientRect().right);
      var over = box.scrollWidth > box.clientWidth + 1 || segs.scrollWidth > segs.clientWidth + 1;
      var out = segs.getBoundingClientRect().right > limit + 1;
      if (over || out) box.classList.add("narrow");
    });
  }
  segBoxes.forEach(function (box) {
    var sel = box.querySelector("select");
    sel.hidden = false;
    sel.addEventListener("change", function () {
      var btn = box.querySelector('button[data-show="' + sel.value + '"]');
      var radio = box.querySelector('input[value="' + sel.value + '"]');
      if (radio) {
        radio.checked = true;
        radio.dispatchEvent(new Event("change", { bubbles: true }));
      }
      else if (btn) btn.click();
      else location.href = sel.value;
    });
    box.addEventListener("change", function (e) {
      if (e.target.type === "radio") sel.value = e.target.value;
    });
    // A button switch can change from elsewhere (a keyboard shortcut): keep the select in step.
    box.querySelectorAll("button[data-show]").forEach(function (b) {
      b.addEventListener("click", function () { sel.value = b.getAttribute("data-show"); });
    });
    // A switch that stays on the page (data-seg-own on an ancestor) is marked here, the one
    // place a segmented control's state is written; its page listens for the click.
    var own = box.closest("[data-seg-own]");
    if (own) box.querySelectorAll("button[data-show]").forEach(function (b, _, all) {
      b.addEventListener("click", function () {
        all.forEach(function (o) {
          o.classList.toggle("on", o === b);
          o.setAttribute("aria-pressed", o === b ? "true" : "false");
        });
      });
    });
  });
  fitSegs();
  addEventListener("resize", fitSegs);
  // A tab row too wide for the screen scrolls sideways on one line: fade its edge and bring the
  // open tab into view.
  var tabRows = Array.prototype.slice.call(document.querySelectorAll(".tabs"));
  function edge(row) {
    // Measured on the tabs themselves: WebKit's scrollWidth can run a few pixels past the end.
    var r = row.getBoundingClientRect();
    row.classList.toggle("over-l", row.firstElementChild.getBoundingClientRect().left < r.left - 1);
    var last = row.lastElementChild.getBoundingClientRect();
    row.classList.toggle("over-r", last.right > r.right + 1);
  }
  function fitTabs() {
    tabRows.forEach(function (row) {
      var on = row.querySelector('[aria-current="page"]');
      if (on) {
        var r = row.getBoundingClientRect(), o = on.getBoundingClientRect();
        // Past the open tab by a fade's width, but never past the row's end.
        if (o.right > r.right) row.scrollLeft += o.right - r.right + 32;
        else if (o.left < r.left) row.scrollLeft -= r.left - o.left + 32;
      }
      edge(row);
    });
  }
  tabRows.forEach(function (row) {
    row.addEventListener("scroll", function () { edge(row); }, { passive: true });
  });
  fitTabs();
  addEventListener("resize", fitTabs);
  // Web fonts change the widths once they arrive.
  if (document.fonts && document.fonts.ready) {
    void document.fonts.ready.then(function () { fitSegs(); fitTabs(); });
  }
  var boxes = document.querySelectorAll("[data-progress]");
  if (!boxes.length) return;
  var timer = setInterval(async function () {
    try {
      var p = await (await fetch(window.gtNav.B + "/api/progress")).json();
      var pct = p.total ? Math.floor((p.done / p.total) * 100) : p.ready ? 100 : 0;
      boxes.forEach(function (b) {
        var bar = b.querySelector("progress");
        // No value until the build reports a total: the bar keeps its indeterminate motion.
        if (bar && p.total) bar.value = pct;
        var t = b.querySelector(".pct");
        if (t && p.total) t.textContent = pct + "%";
        var s = b.querySelector(".badge.state");
        if (s && p.state) s.textContent = p.state;
      });
      if (p.ready) {
        clearInterval(timer);
        location.reload();
      }
    } catch (e) {}
  }, 1000);
})();

// The actions note is rendered by the server and refreshed on show and focus. No timer: WebKit
// caps connections per host. Nothing in an export, which has no server.
(function () {
  var noteEl = document.getElementById("actnote");
  if (!noteEl || document.body.dataset.static !== undefined) return;
  function pollNote() {
    var off = document.querySelector('meta[name="gt-off"]');
    if (document.hidden || (off && off.content.split(" ").indexOf("actions") >= 0)) return;
    fetch("/_actions/status", { cache: "no-store" })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (j) {
        if (!j) return;
        if (!j.note) { noteEl.hidden = true; return; }
        var line = noteEl.firstElementChild;
        if (line.textContent !== j.note) line.textContent = j.note;
        noteEl.hidden = false;
      })
      .catch(function () {});
  }
  pollNote();
  document.addEventListener("visibilitychange", pollNote);
  window.addEventListener("focus", pollNote);
})();
