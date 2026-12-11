// The frame's one script, inlined by hash (site/csp.txt). Without it lists are plain links and
// menus native details. Each feature runs in part(), so a throw in one leaves the others.
const on = (t, ...a) => t.addEventListener(...a);
const all = (s, r = document) => [...r.querySelectorAll(s)];
const make = (tag, text = "", props) =>
  Object.assign(document.createElement(tag), { textContent: text }, props);
const split = (q) => q.toLowerCase().split(/\s+/).filter(Boolean);

const part = (f) => { try { f(); } catch (e) { console.error(e); } };
const dec = (s) => { try { return decodeURIComponent(s); } catch { return s; } };

// Outline marker (last heading above 30% of the window) and menu closing.
part(() => {
  const links = all("[data-outline] a[href^='#']");
  const heads = [];
  links.forEach((a) => {
    const h = document.getElementById(dec(a.getAttribute("href").slice(1)));
    if (h && !heads.includes(h)) heads.push(h);
  });
  heads.sort((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top);
  const mark = (id) => links.forEach((a) => {
    const on = a.getAttribute("href") === "#" + id;
    a.classList.toggle("on", on);
    if (on) a.setAttribute("aria-current", "location");
    else a.removeAttribute("aria-current");
    const box = on && a.closest(".rail");
    if (box) {
      const r = a.getBoundingClientRect(), b = box.getBoundingClientRect();
      if (r.top < b.top || r.bottom > b.bottom) box.scrollTop += r.top - b.top - b.height / 2;
    }
  });
  const current = () => mark(
    (heads.filter((h) => h.getBoundingClientRect().top <= innerHeight * 0.3).pop() || heads[0]).id
  );
  if ("IntersectionObserver" in window && heads.length) {
    const io = new IntersectionObserver(current, { rootMargin: "0px 0px -70% 0px", threshold: [0, 1] });
    heads.forEach(io.observe, io);
    on(window, "scroll", current, { passive: true });
    current();
  }
});

part(() => {
  all("details.menu").forEach((d) => {
    on(d, "keydown", (e) => {
      if (e.key === "Escape" && d.open) {
        e.preventDefault();
        d.open = false;
        d.querySelector("summary").focus();
      }
    });
    on(d, "click", (e) => {
      if (e.target.closest && e.target.closest("a")) d.open = false;
    });
    on(document, "click", (e) => { if (!d.contains(e.target)) d.open = false; });
  });
});

// Copy: a button per code block, without the prompt (<i>).
part(() => {
  if (navigator.clipboard) all("main pre").forEach((pre) => {
    const b = make("button", "Copy", { type: "button", className: "copy" });
    b.setAttribute("aria-live", "polite");
    on(b, "click", () => {
      const c = pre.cloneNode(true);
      all("i, button", c).forEach((n) => n.remove());
      navigator.clipboard.writeText(c.textContent.replace(/\n$/, "")).then(() => {
        b.textContent = "Copied";
        setTimeout(() => { b.textContent = "Copy"; }, 2000);
      });
    });
    pre.appendChild(b);
  });
});

// Theme picker: button[data-pick] sets <html data-theme>; details.theme shows only now.
part(() => {
  const root = document.documentElement;
  const picks = all("button[data-pick]");
  const show = () => picks.forEach((b) => {
    b.setAttribute("aria-pressed", String(b.getAttribute("data-pick") === root.getAttribute("data-theme")));
  });
  picks.forEach((b) => on(b, "click", () => {
    const t = b.getAttribute("data-pick");
    root.setAttribute("data-theme", t);
    try { localStorage.setItem("site-theme", t); } catch { /* page only */ }
    show();
  }));
  show();
  all("details.theme").forEach((d) => { d.hidden = false; });
});

// Search: hits from index.json under the bar; "/" focuses, arrows move, Escape closes.
part(() => {
  const box = document.querySelector("search.find");
  if (box && window.fetch) {
    const form = box.querySelector("form"), input = form.querySelector("input");
    const pop = make("div", "", { className: "pop hits", hidden: true });
    box.appendChild(pop);
    let index = null;
    const load = () => index ? Promise.resolve(index)
      : fetch(new URL("index.json", form.action)).then((r) => r.json()).then((j) => (index = j));
    const score = (d, terms) => {
      const t = d.t.toLowerCase(), x = (d.x || "").toLowerCase();
      let s = 0, at = "";
      for (const w of terms) {
        let hit = 0;
        if (t.includes(w)) hit += 10;
        (d.h || []).forEach((h) => {
          if (h[1].toLowerCase().includes(w)) { hit += 4; if (!at) at = h[0]; }
        });
        if (x.includes(w)) hit += 1;
        if (!hit) return null;
        s += hit;
      }
      return { d, s, at };
    };
    const render = (q) => {
      const terms = split(q);
      pop.textContent = "";
      if (!terms.length) { pop.hidden = true; return; }
      const hits = index.map((d) => score(d, terms)).filter(Boolean)
        .sort((a, b) => b.s - a.s).slice(0, 8);
      const ol = make("ol");
      hits.forEach((h) => {
        const li = make("li"), a = make("a", h.d.t);
        a.href = h.d.u + (h.at ? "#" + h.at : "");
        if (h.d.g) a.appendChild(make("span", h.d.g));
        li.appendChild(a);
        ol.appendChild(li);
      });
      if (!hits.length) pop.appendChild(make("p", "No match"));
      pop.appendChild(ol);
      pop.hidden = false;
    };
    on(input, "input", () => load().then(() => render(input.value)));
    on(form, "submit", (e) => {
      const a = pop.querySelector("a");
      if (a) { e.preventDefault(); location.href = a.href; }
    });
    on(box, "keydown", (e) => {
      const links = all("a", pop), i = links.indexOf(document.activeElement);
      if (e.key === "Escape") { pop.hidden = true; input.focus(); }
      else if (links.length && /^Arrow(Down|Up)$/.test(e.key)) {
        e.preventDefault();
        const next = e.key === "ArrowDown" ? Math.min(i + 1, links.length - 1) : i - 1;
        (links[next] || input).focus();
      }
    });
    on(document, "keydown", (e) => {
      const tag = (e.target.tagName || "").toLowerCase();
      if (e.key === "/" && tag !== "input" && tag !== "textarea" && !e.target.isContentEditable) {
        e.preventDefault();
        input.focus();
      }
    });
    on(document, "click", (e) => { if (!box.contains(e.target)) pop.hidden = true; });
  }
});

// search/?q=words keeps the pages that hold every word.
part(() => {
  const groups = document.querySelector(".groups");
  let q = (location.search.match(/[?&]q=([^&]*)/) || [])[1];
  if (groups && q) {
    q = dec(q.replace(/\+/g, " "));
    const input = document.querySelector("search.find input");
    if (input) input.value = q;
    const terms = split(q);
    let any = false;
    all("section", groups).forEach((s) => {
      let shown = 0;
      all("li", s).forEach((li) => {
        const t = (li.getAttribute("data-x") || li.textContent).toLowerCase();
        const ok = terms.every((w) => t.includes(w));
        li.hidden = !ok;
        if (ok) shown++;
      });
      s.hidden = !shown;
      if (shown) any = true;
    });
    if (!any) groups.appendChild(make("p", "No match"));
  }
});
