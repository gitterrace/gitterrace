// One hover for the whole page: any element with data-tip="..." shows it after the pointer
// rests 300 ms, at once when Tab moves focus onto it, and drops it on leave, mouse-down, scroll
// and Esc. Focus a script puts back (a menu or dialog closing returns it to its opener) shows
// nothing, or every closed overlay would leave its opener's tip on screen.
(function () {
  var DELAY = 300;
  var GAP = 8;
  var tip = null;
  var current = null;
  var timer = 0;
  var mx = null;
  var tabbed = false;

  function box() {
    if (tip) return tip;
    tip = document.createElement("div");
    tip.className = "tip";
    tip.id = "gt-tip";
    tip.setAttribute("role", "tooltip");
    // In the top layer, so a tip inside an open dialog or menu is drawn above it.
    if (tip.showPopover) tip.popover = "manual";
    document.body.appendChild(tip);
    return tip;
  }

  function target(node) {
    return node && node.closest ? node.closest("[data-tip]") : null;
  }

  function place(el) {
    var t = box();
    var r = el.getBoundingClientRect();
    var vw = document.documentElement.clientWidth;
    var vh = document.documentElement.clientHeight;
    var w = t.offsetWidth;
    var h = t.offsetHeight;
    // A wide element (a heading) anchors at the pointer, a small one at its centre.
    var cx = mx !== null && r.width > 240 && mx >= r.left && mx <= r.right ? mx : r.left + r.width / 2;
    var left = Math.max(GAP, Math.min(cx - w / 2, vw - w - GAP));
    var top = r.top - h - GAP;
    if (top < GAP) top = r.bottom + GAP;
    top = Math.max(GAP, Math.min(top, vh - h - GAP));
    t.style.left = left + "px";
    t.style.top = top + "px";
  }

  function show(el) {
    var text = el.getAttribute("data-tip");
    if (!text) return;
    var t = box();
    t.textContent = text;
    current = el;
    el.setAttribute("aria-describedby", "gt-tip");
    // Shown again each time, so it stacks above a dialog opened after it.
    if (t.showPopover) { if (t.matches(":popover-open")) t.hidePopover(); t.showPopover(); }
    place(el);
    t.classList.add("on");
  }

  function hide() {
    clearTimeout(timer);
    timer = 0;
    if (current) current.removeAttribute("aria-describedby");
    current = null;
    if (tip) tip.classList.remove("on");
  }

  function arm(el) {
    if (el === current) return;
    hide();
    timer = setTimeout(function () { show(el); }, DELAY);
    pending = el;
  }
  var pending = null;

  document.addEventListener("mouseover", function (e) {
    mx = e.clientX;
    var el = target(e.target);
    if (!el) return;
    if (el === current || el === pending && timer) return;
    arm(el);
  });
  document.addEventListener("mouseout", function (e) {
    var el = target(e.target);
    if (!el) return;
    var to = target(e.relatedTarget);
    if (to === el) return;
    hide();
    pending = null;
  });
  document.addEventListener("focusin", function (e) {
    var el = target(e.target);
    if (!el || !tabbed) return;
    mx = null;
    hide();
    show(el);
  });
  document.addEventListener("focusout", function () { hide(); pending = null; });
  document.addEventListener("mousedown", function () { tabbed = false; hide(); pending = null; }, true);
  document.addEventListener("scroll", function () { hide(); pending = null; }, true);
  // Capture phase, so the flag is set before any handler moves focus for this key.
  document.addEventListener("keydown", function (e) {
    tabbed = e.key === "Tab";
    if (e.key === "Escape") { hide(); pending = null; }
  }, true);
})();

// One copy path for every script, so every copy shows the same confirmation: the button that
// asked flips to a check for a moment, and a toast names what landed on the clipboard. A copy
// that fails says so; a silent clipboard is the bug this exists to prevent.
(function () {
  var FLASH_MS = 1200;
  function toast(msg, sticky) {
    var old = document.querySelector(".toast");
    if (old) old.remove();
    var t = document.createElement("div");
    t.className = "toast";
    t.setAttribute("role", "status");
    t.textContent = msg;
    document.body.appendChild(t);
    setTimeout(function () { t.classList.add("out"); }, sticky ? 4000 : 1400);
    setTimeout(function () { t.remove(); }, sticky ? 4400 : 1800);
  }
  function flash(btn) {
    if (!btn || !btn.classList) return;
    clearTimeout(btn._gtCopied);
    btn.classList.add("copied");
    btn._gtCopied = setTimeout(function () { btn.classList.remove("copied"); }, FLASH_MS);
  }
  function fallback(text) {
    var ta = document.createElement("textarea");
    ta.value = text;
    ta.setAttribute("readonly", "");
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    var ok = false;
    try { ok = document.execCommand("copy"); } catch (e) { ok = false; }
    ta.remove();
    return ok;
  }
  // copy(text, label, button): label is the toast ("Permalink copied"), button the element to
  // flash; it defaults to the focused button, which is the one clicked or keyed.
  function copy(text, label, btn) {
    var target = btn || (document.activeElement && document.activeElement.closest &&
      document.activeElement.closest("button,[role=menuitem]"));
    var done = function () { flash(target); toast(label || "Copied"); return true; };
    var fail = function () { toast("Copy failed"); return false; };
    if (navigator.clipboard && window.isSecureContext !== false) {
      return navigator.clipboard.writeText(text).then(done, function () {
        return fallback(text) ? done() : fail();
      });
    }
    return Promise.resolve(fallback(text) ? done() : fail());
  }
  window.gtCopy = copy;

  // Pinned heads: a head is stuck while it sits below the top of its box's content, which only
  // happens when sticky moved it. The CSS draws the line under a pinned page head from it.
  var heads = document.querySelectorAll(
    ".dochead,section.file>header,main>.ph.pin,.entries tr.th:first-child th");
  // A pinned page head's height, so anchors and the symbol rail land below it.
  var pin = document.querySelector("main>.ph.pin");
  function stuck() {
    if (pin) {
      var h = pin.getBoundingClientRect().height;
      document.documentElement.style.setProperty("--ph-pin-h", h + "px");
    }
    heads.forEach(function (h) {
      if (getComputedStyle(h).position !== "sticky") { h.removeAttribute("data-stuck"); return; }
      var box = h.closest(".card,section.file") || h.parentElement;
      var natural = box.getBoundingClientRect().top + box.clientTop +
        parseFloat(getComputedStyle(box).paddingTop);
      h.toggleAttribute("data-stuck", h.getBoundingClientRect().top > natural + 0.5);
    });
  }
  if (heads.length) {
    var queued = false;
    var later = function () {
      if (queued) return;
      queued = true;
      requestAnimationFrame(function () { queued = false; stuck(); });
    };
    window.addEventListener("scroll", later, { passive: true });
    window.addEventListener("resize", later);
    stuck();
  }
  // A chart of links is one tab stop: the arrow keys move between its marks, Home and End jump
  // to the ends, Enter follows the focused mark and Tab leaves the chart.
  document.addEventListener("keydown", function (e) {
    var svg = e.target.closest && e.target.closest("svg[data-marks]");
    var step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!svg || (!step && e.key !== "Home" && e.key !== "End")) return;
    var marks = Array.prototype.slice.call(svg.querySelectorAll("a[href]"));
    if (!marks.length) return;
    var at = marks.indexOf(e.target);
    var last = marks.length - 1, next;
    if (e.key === "Home") next = 0;
    else if (e.key === "End" || (at < 0 && step < 0)) next = last;
    else next = at < 0 ? 0 : Math.max(0, Math.min(last, at + step));
    marks[next].focus();
    e.preventDefault();
  });
  window.gtToast = toast;
  // Image diffs: CSS shows the checked view. The choice is kept per browser; on a phone,
  // where the sides stack anyway, the overlay is the default.
  var mediaViews = document.querySelectorAll("[data-media-view]");
  if (mediaViews.length) {
    var KEY = "gitterrace-media-view", saved = null;
    try { saved = localStorage.getItem(KEY); } catch (e) {}
    var first = saved || (matchMedia("(max-width:600px)").matches ? "overlay" : "sides");
    mediaViews.forEach(function (box) {
      var r = box.querySelector('input[value="' + first + '"]');
      if (r) r.checked = true;
      box.addEventListener("change", function (e) {
        if (e.target.type !== "radio") return;
        try { localStorage.setItem(KEY, e.target.value); } catch (x) {}
      });
      var cut = box.querySelector("[data-media-cut]");
      if (cut) {
        cut.addEventListener("input", function () {
          box.style.setProperty("--cut", cut.value + "%");
        });
      }
    });
  }
})();

// Puts a position:fixed box beside `anchor`, using the box's measured size. An anchor that is
// scrolled out of view is ignored: the box goes top-center, under a pinned header or at 12vh
// like the centered overlays. It flips above the anchor when it would overflow below, and is
// clamped inside the viewport. It re-places on resize and on scroll (rather than closing on
// scroll) so a box stays glued to a visible trigger and long lists keep their place; a
// ResizeObserver covers content that arrives late. Returns the function that stops all that.
window.gtPlace = function (box, anchor) {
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
  return function () {
    window.removeEventListener("resize", go);
    window.removeEventListener("scroll", go);
    if (ro) ro.disconnect();
  };
};
