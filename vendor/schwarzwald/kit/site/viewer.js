// The image viewer, inlined by hash on a page with a .shots row (site/csp.txt). It runs after
// outline.js and reuses its on, all, make and part. A click on a screenshot in a .shots row opens it over the page, fitted to the
// window. Arrows, the keys and a swipe step through the row; Escape or a click outside closes.
part(() => {
  const rows = all(".shots");
  if (!rows.length) return;
  const btn = (cls, label, text) =>
    make("button", text, { type: "button", className: cls, ariaLabel: label });
  const prev = btn("prev", "Previous image", "\u2039"), next = btn("next", "Next image", "\u203a");
  const close = btn("close", "Close", "\u00d7");
  const img = make("img"), cap = make("p", "", { className: "cap" });
  const box = make("div", "", { className: "viewer", hidden: true, role: "dialog", ariaModal: "true", ariaLabel: "Image viewer" });
  box.append(img, cap, prev, next, close);
  document.body.appendChild(box);
  let set = [], at = 0, from = null, x0 = null;
  const show = (i) => {
    at = (i + set.length) % set.length;
    img.src = set[at].currentSrc || set[at].src;
    img.alt = set[at].alt;
    cap.textContent = set.length > 1 ? `${set[at].alt} (${at + 1} of ${set.length})` : set[at].alt;
  };
  const open = (el, row) => {
    set = all("img", row);
    from = document.activeElement;
    box.hidden = false;
    prev.hidden = next.hidden = set.length < 2;
    show(set.indexOf(el));
    close.focus();
  };
  const shut = () => {
    box.hidden = true;
    img.removeAttribute("src");
    if (from && from.focus) from.focus();
  };
  rows.forEach((row) => {
    all("img", row).forEach((el) => {
      if (!el.closest("button")) { el.tabIndex = 0; el.setAttribute("role", "button"); }
      on(el, "keydown", (e) => {
        if (e.key === "Enter" || e.key === " ") { e.preventDefault(); open(el, row); }
      });
    });
    on(row, "click", (e) => {
      if (e.target.tagName === "IMG") open(e.target, row);
    });
  });
  on(prev, "click", () => show(at - 1));
  on(next, "click", () => show(at + 1));
  on(close, "click", shut);
  on(box, "click", (e) => { if (e.target === box) shut(); });
  on(box, "touchstart", (e) => { x0 = e.changedTouches[0].clientX; }, { passive: true });
  on(box, "touchend", (e) => {
    const dx = e.changedTouches[0].clientX - x0;
    if (x0 !== null && Math.abs(dx) > 40 && set.length > 1) show(at + (dx < 0 ? 1 : -1));
    x0 = null;
  });
  on(document, "keydown", (e) => {
    if (box.hidden) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); shut(); }
    else if (e.key === "ArrowLeft" && set.length > 1) show(at - 1);
    else if (e.key === "ArrowRight" && set.length > 1) show(at + 1);
    else if (e.key === "Tab") {
      const ring = [prev, next, close].filter((b) => !b.hidden);
      const i = ring.indexOf(document.activeElement);
      e.preventDefault();
      ring[(i + (e.shiftKey ? -1 : 1) + ring.length) % ring.length].focus();
    }
  });
});
