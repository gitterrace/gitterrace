// The "Agent sessions" row of a commit page. It asks /api/v1/commits/<id>/sessions and shows
// what comes back as text only: a prompt snippet is the user's words, never markup. The row stays
// hidden when nothing is linked or the answer fails.
(function () {
  var box = document.getElementById("gt-sessions");
  if (!box) return;
  var meta = document.querySelector('meta[name="gt-base"]');
  var base = meta ? meta.content : "";
  var HOW = {
    exact: "matches the commit",
    partial: "matches part of the commit",
    time_only: "edited these files meanwhile",
  };
  var RESUME = /^claude --resume [0-9a-fA-F-]{36}$/;

  function el(tag, text, cls) {
    var n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text !== undefined) n.textContent = text;
    return n;
  }

  function span(s) {
    var a = s.start ? new Date(s.start * 1000).toLocaleString() : "";
    var b = s.end ? new Date(s.end * 1000).toLocaleString() : "";
    return a && b && a !== b ? a + " to " + b : a || b;
  }

  function row(s) {
    var li = el("li");
    li.appendChild(el("b", s.agent));
    li.appendChild(document.createTextNode(" session "));
    li.appendChild(el("code", String(s.id).slice(0, 8)));
    li.appendChild(document.createTextNode(" " + (HOW[s.confidence] || s.confidence)));
    var facts = [span(s), s.prompts + (s.prompts === 1 ? " prompt" : " prompts")];
    if (s.commit_lines) facts.push(s.matched_lines + " of " + s.commit_lines + " added lines");
    li.appendChild(el("span", " \u00b7 " + facts.filter(Boolean).join(" \u00b7 "), "muted"));
    if (s.first_prompt) li.appendChild(el("div", s.first_prompt, "muted"));
    if (RESUME.test(s.resume)) {
      li.appendChild(el("code", s.resume));
      var b = el("button", "Copy", "actbtn sm");
      b.type = "button";
      b.dataset.copy = s.resume;
      b.dataset.copyLabel = "resume command";
      li.appendChild(document.createTextNode(" "));
      li.appendChild(b);
    }
    return li;
  }

  var url = base + "/api/v1/commits/" + encodeURIComponent(box.dataset.commit) + "/sessions";
  fetch(url, { credentials: "same-origin", headers: { Accept: "application/json" } })
    .then(function (r) { return r.ok ? r.json() : null; })
    .then(function (d) {
      if (!d || !d.sessions || !d.sessions.length) return;
      box.appendChild(el("li", "Local agent sessions that may have produced this commit"));
      d.sessions.forEach(function (s) { box.appendChild(row(s)); });
      box.hidden = false;
    })
    .catch(function () {});
})();
