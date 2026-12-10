// The file rail beside a diff: marks the file in view and the files marked viewed. The links are
// plain #fN anchors the server wrote, so without this script the rail still jumps. The rail has
// one row per file, and the scan below reads file sections only, never diff lines.
// app.js loads this only on a page with a rail.
(function () {
  "use strict";
  var current = null;
  var io = null;
  function rows() {
    return Array.prototype.slice.call(document.querySelectorAll("[data-rail] li[data-f]"));
  }
  function mark(id) {
    if (id === current) return;
    current = id;
    rows().forEach(function (li) {
      if (li.dataset.f === id) {
        li.setAttribute("aria-current", "true");
        // Keep the marked row inside the rail's own scroll, never the page's.
        var rail = li.closest("[data-rail]");
        if (rail && (li.offsetTop < rail.scrollTop ||
            li.offsetTop + li.offsetHeight > rail.scrollTop + rail.clientHeight)) {
          rail.scrollTop = li.offsetTop - rail.clientHeight / 2;
        }
      } else {
        li.removeAttribute("aria-current");
      }
    });
  }
  // The sections near the top of the window: the first one still in view is the current file.
  var seen = {};
  // A clicked row stays current until the reader scrolls by hand: a short page cannot bring the
  // target to the top, so the observer alone would name an earlier file and undo the click.
  var pinned = null;
  ["wheel", "touchstart", "keydown"].forEach(function (t) {
    window.addEventListener(t, function () { pinned = null; }, { passive: true });
  });
  function observe() {
    if (io) io.disconnect();
    seen = {};
    if (!("IntersectionObserver" in window)) return;
    io = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) { seen[e.target.id] = e.isIntersecting; });
      var first = Array.prototype.slice.call(document.querySelectorAll("section.file[id]"))
        .filter(function (s) { return seen[s.id]; })[0];
      if (pinned) mark(pinned);
      else if (first) mark(first.id);
    }, { rootMargin: "0px 0px -60% 0px" });
    document.querySelectorAll("section.file[id]").forEach(function (s) { io.observe(s); });
  }
  // A click names the file at once: the observer catches up once the page has scrolled.
  document.addEventListener("click", function (e) {
    var a = e.target.closest && e.target.closest("[data-rail] a");
    if (a && !a.hasAttribute("data-rail-more")) {
      pinned = a.getAttribute("href").slice(1);
      mark(pinned);
    }
  });
  // The rail lists a capped number of files. The control after them adds the next batch from
  // the file sections, so every file is reachable from the rail. Without this script it stays
  // a link to the first file left out.
  // A rename reads `old -> new` in the section's header link. The rail names the file as it is
  // now and keeps the whole label as the title, as file_rail.rs does.
  function rowFor(sec) {
    var link = sec.querySelector("header a");
    var label = link ? link.textContent : sec.getAttribute("data-path") || "";
    var path = label.split(" -> ").pop();
    var cut = path.lastIndexOf("/");
    var li = document.createElement("li");
    li.setAttribute("data-f", sec.id);
    var a = document.createElement("a");
    a.href = "#" + sec.id;
    a.title = label;
    var b = document.createElement("b");
    b.textContent = path.slice(cut + 1);
    var dir = document.createElement("span");
    dir.className = "dir";
    dir.textContent = cut < 0 ? "" : path.slice(0, cut + 1);
    a.appendChild(b);
    a.appendChild(dir);
    li.appendChild(a);
    var counts = sec.querySelector("header .counts");
    if (counts) li.appendChild(counts.cloneNode(true));
    return li;
  }
  function showMore(ctl) {
    var list = ctl.closest("[data-rail]").querySelector("ul");
    var batch = parseInt(ctl.getAttribute("data-batch"), 10) || 50;
    // Sections without a row yet, by id: the rail's order is not assumed to match the page's.
    var listed = {};
    list.querySelectorAll("li[data-f]").forEach(function (li) { listed[li.dataset.f] = true; });
    var todo = Array.prototype.slice.call(document.querySelectorAll("section.file[id]"))
      .filter(function (s) { return !listed[s.id]; });
    var first = null;
    todo.slice(0, batch).forEach(function (s) {
      var li = rowFor(s);
      first = first || li;
      list.appendChild(li);
    });
    var left = todo.length - batch;
    if (left > 0) {
      ctl.textContent = "and " + left + " more files";
      ctl.setAttribute("href", "#" + todo[batch].id);
    } else {
      ctl.parentNode.remove();
    }
    if (first) first.querySelector("a").focus();
    start();
  }
  document.addEventListener("click", function (e) {
    var ctl = e.target.closest && e.target.closest("[data-rail-more]");
    if (!ctl || e.defaultPrevented || e.button || e.metaKey || e.ctrlKey) return;
    e.preventDefault();
    showMore(ctl);
  });
  // Viewed state is read from the sections diffs-viewed.js marks, so the two never disagree.
  function viewed() {
    var done = {};
    document.querySelectorAll("section.file[data-viewed]").forEach(function (s) {
      done[s.id] = true;
    });
    rows().forEach(function (li) {
      if (done[li.dataset.f]) li.setAttribute("data-seen", "");
      else li.removeAttribute("data-seen");
    });
  }
  var watch = null;
  function start() {
    observe();
    viewed();
    if (watch) watch.disconnect();
    if (!window.MutationObserver) return;
    watch = new MutationObserver(viewed);
    watch.observe(document.body, { attributes: true, attributeFilter: ["data-viewed"],
      subtree: true });
  }
  start();
  document.addEventListener("gt:live-refreshed", start);
})();
