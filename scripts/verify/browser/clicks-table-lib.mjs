// The click inventory table: one entry per clickable shape, a pressing case or a reason.
// Kept as plain JSON after `export default` so browser-all-check.py can read it too.
export default [
 {
  "family": "diff",
  "key": "a /",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /blob/*",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /commit/<id>",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /compare?base&head",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /compare?base&head&mode",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /log/<id>",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /log/HEAD",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /log/HEAD?q",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /refs",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /stats",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /tree/<id>",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /worktree",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /worktree/blob/*",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /worktree?scope",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "diff",
  "key": "a /commit/<id>#fN",
  "reason": "in-page jump to a file section or a path in the rail, no request is made"
 },
 {
  "family": "diff",
  "key": "a /commit/<id>#p/*",
  "reason": "in-page jump to a file section or a path in the rail, no request is made"
 },
 {
  "family": "diff",
  "key": "a /worktree#fN",
  "reason": "in-page jump to a file section or a path in the rail, no request is made"
 },
 {
  "family": "diff",
  "key": "a /worktree#p/*",
  "reason": "in-page jump to a file section or a path in the rail, no request is made"
 },
 {
  "family": "diff",
  "key": "a /worktree?scope#fN",
  "reason": "in-page jump to a file section or a path in the rail, no request is made"
 },
 {
  "family": "diff",
  "key": "a /worktree?scope#p/*",
  "reason": "in-page jump to a file section or a path in the rail, no request is made"
 },
 {
  "family": "diff",
  "key": "a /worktree/diff/* [data-load-diff]",
  "case": "huge-diff",
  "selector": "[data-load-diff]"
 },
 {
  "family": "diff",
  "key": "a /worktree/diff/*?scope [data-load-diff]",
  "case": "huge-diff",
  "selector": "[data-load-diff]"
 },
 {
  "family": "diff",
  "key": "button [data-checkpoint]",
  "case": "checkpoint-since-tab",
  "selector": "[data-checkpoint]"
 },
 {
  "family": "diff",
  "key": "button [data-mark-all]",
  "case": "click-swap",
  "selector": "[data-mark-all]"
 },
 {
  "family": "diff",
  "key": "button [data-open-all]",
  "case": "diff-open-all",
  "selector": "[data-open-all]"
 },
 {
  "family": "diff",
  "key": "button.actbtn",
  "case": "settings",
  "selector": ".actbtn.top"
 },
 {
  "family": "diff",
  "key": "input[type=checkbox].dt-hide-box",
  "case": "diff-find",
  "selector": ".dt-hide-box"
 },
 {
  "family": "diff",
  "key": "input[type=checkbox].viewed",
  "case": "viewed-migrate-saved",
  "selector": "input.viewed"
 },
 {
  "family": "diff",
  "key": "button",
  "reason": "not pressed by any case yet"
 },
 {
  "family": "diff",
  "key": "button [data-base]",
  "case": "basket-send-all",
  "selector": "#basketbtn"
 },
 {
  "family": "diff",
  "key": "button.branch",
  "case": "menus-one-way",
  "selector": "#refbtn"
 },
 {
  "family": "diff",
  "key": "button.dt-next",
  "case": "click-controls",
  "selector": ".dt-next"
 },
 {
  "family": "diff",
  "key": "button.dt-prev",
  "case": "click-controls",
  "selector": ".dt-prev"
 },
 {
  "family": "diff",
  "key": "button.ghost",
  "reason": "not pressed by any case yet"
 },
 {
  "family": "diff",
  "key": "button.reponame",
  "case": "repo-switch",
  "selector": "#repobtn"
 },
 {
  "family": "diff",
  "key": "button.theme",
  "case": "header-theme",
  "selector": "#theme"
 },
 {
  "family": "diff",
  "key": "input[type=checkbox]",
  "reason": "not pressed by any case yet"
 },
 {
  "family": "diff",
  "key": "input[type=search]",
  "case": "diff-find",
  "selector": "input[type=search]"
 },
 {
  "family": "diff",
  "key": "input[type=text]",
  "reason": "not pressed by any case yet"
 },
 {
  "family": "diff",
  "key": "select.segsel",
  "reason": "not pressed by any case yet"
 },
 {
  "family": "diff",
  "key": "summary",
  "case": "click-controls",
  "selector": "details.card.files > summary"
 }
];
