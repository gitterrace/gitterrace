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
 },
 {
  "family": "browse",
  "key": "a /",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /?rev",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /blame/*",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /blame/*#LN",
  "reason": "in-page jump to a line or heading, no request is made"
 },
 {
  "family": "browse",
  "key": "a /blob/*",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /blob/*#doc",
  "reason": "in-page jump to a line or heading, no request is made"
 },
 {
  "family": "browse",
  "key": "a /commit/<id>",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /commit/<id>#p/*",
  "reason": "in-page jump to a file section or a path in the rail, no request is made"
 },
 {
  "family": "browse",
  "key": "a /history/doc.md",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /history/small.txt",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /log/<id>",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /log/<id>?q",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /log/HEAD",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /log/HEAD?lanes&view",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /log/HEAD?q",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /log/HEAD?view",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /refs",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /refs?rev",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /search?glob&rev",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /stats",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /stats/hotspots?q",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /stats/hotspots?q [data-name]",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /stats?rev",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /tree/*",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /tree/<id>",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /tree/HEAD",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a /worktree",
  "reason": "plain navigation, every link is followed by the crawler test"
 },
 {
  "family": "browse",
  "key": "a external",
  "reason": "leaves the app, there is nothing of ours to press"
 },
 {
  "family": "browse",
  "key": "button",
  "reason": "not pressed by any case yet"
 },
 {
  "family": "browse",
  "key": "button [data-base]",
  "case": "basket-send-all",
  "selector": "#basketbtn"
 },
 {
  "family": "browse",
  "key": "button.actbtn",
  "case": "settings",
  "selector": ".actbtn.top"
 },
 {
  "family": "browse",
  "key": "button.branch",
  "case": "menus-one-way",
  "selector": "#refbtn"
 },
 {
  "family": "browse",
  "key": "button.copy",
  "reason": "not pressed by any case yet"
 },
 {
  "family": "browse",
  "key": "button.ghost",
  "reason": "not pressed by any case yet"
 },
 {
  "family": "browse",
  "key": "button.reponame",
  "case": "repo-switch",
  "selector": "#repobtn"
 },
 {
  "family": "browse",
  "key": "button.theme",
  "case": "header-theme",
  "selector": "#theme"
 },
 {
  "family": "browse",
  "key": "input[type=radio]",
  "reason": "not pressed by any case yet"
 },
 {
  "family": "browse",
  "key": "input[type=search]",
  "case": "keyboard-walk",
  "selector": "#q"
 },
 {
  "family": "browse",
  "key": "input[type=text]",
  "case": "log-filter",
  "selector": "#logq"
 },
 {
  "family": "browse",
  "key": "select.segsel",
  "reason": "not pressed by any case yet"
 },
 {
  "family": "browse",
  "key": "summary.helpbtn",
  "case": "log-filter-help",
  "selector": ".filter-help > .helpbtn"
 }
];
