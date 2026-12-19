# Game and admin browser regressions

These tests load the compiled game and admin WASM in Chromium. An isolated local HTTP server
provides API fixtures; no forum account or production data is used. PHP and real
database behavior are also covered by the optional live integration below.

The suites are TypeScript sources (`.ts`) run directly by Node's type stripping; the
repository forbids hand-written `.mjs` and allows `.js` only as a build product. Build
both tairitsu components and their CSS into `plugin/wasm` before running:

```sh
python scripts/publish/build_tairitsu_poc.py --skip-vendor
python scripts/publish/build_tairitsu_admin.py --skip-vendor
cd scripts/browser
npm ci --ignore-scripts
npx playwright install chromium
npm test
```

Use `npm run test:battle`, `npm run test:inventory`, `npm run test:player`,
`npm run test:admin`, or `npm run test:effects` to run one suite. Node.js 22.6 or
newer is required for `--experimental-strip-types` (the npm scripts set the flag
through `NODE_OPTIONS`). On Linux, use `npx playwright install --with-deps chromium`
to install browser system libraries as well.

The battle suite covers touch and keyboard item details, PP selection, pending
request guards, lost-response retries with the same request ID, revision
conflicts, expired login, battles ended in another tab, inventory timeouts,
and delayed party loading.
It also checks selecting duplicate-species Boss configurations after level sorting,
including configuration index zero and preserving the chosen Boss across a retry.
Hybrid maps keep both ordinary adventure and explicit Boss choices available.
The inventory suite covers item search and warehouse filtering, sorting, and
selection across larger collections.
The player suite covers duplicate purchases and initialization, pet selection,
rename failures, healing state, account load retries, delayed balance updates,
and changing item targets during loading without duplicate item use. It also checks
equipment selection across Pokemon, retrying equipment and skill reads, duplicate
skill mutations, and pet-list updates that outlive navigation or arrive out of order.
It checks keyboard navigation, badge visibility during delayed reads, notification
expiration after navigation, and completing equipment changes after leaving the page.
Equipment stacks already in use remain visible and cannot displace another item.
The admin suite checks saving maps, skills, and evolution rules, duplicate-create
guards, retaining rejected drafts for retry, and delayed user-data responses.
It verifies that changing users cannot show or save another user's items, that
closing a user clears pending confirmation dialogs, and that older metadata
responses cannot overwrite newer saved values.
Granting items also keeps the selected item and quantity after a rejected request,
blocks duplicate submissions, and waits for the updated inventory before unlocking.
Configuration tests reject saves before a successful initial read, retry failed
reads and writes without losing settings, and block edits and repeated clicks while saving.
The effects suite covers WASM startup, effect creation and editing, list refresh
and deletion, failed effect and skill saves retaining the form for retry, skill
effect bindings surviving subsequent edits and a full browser reload, failed
effect-list loading preserving an existing skill binding, explicit unbinding,
and the server rejecting deletion of a referenced effect.

No suite expects unexpected API requests or uncaught browser errors. Screenshots
and Playwright traces are written to the ignored `artifacts/` directory. Set
`PLAYWRIGHT_BROWSERS_PATH` if Chromium is installed in a custom location,
`GAME_WASM_DIRECTORY` to test a different game bundle, or
`ADMIN_WASM_DIRECTORY` to test a different admin bundle. Relative paths in those
variables resolve against the working directory, which is `scripts/browser` for
the npm scripts. The fixtures contain test data only; they never connect to a
live forum.

## tairitsu bundles (wasm)

The suites are bundle-agnostic. `bundle.ts` serves static files from `plugin/wasm`
under `/source/plugin/pokemon/` and renders the page the real plugin serves
(`plugin/game.inc.php` / `plugin/admin.inc.php`: the formhash fetch wrapper, then
`boot.js` / `admin-boot.js`, then the module that calls `window.__tairitsuBoot()`
into `<div id="app" data-booting>`). Point the directory variables at another
build to run the very same assertions against it:

```sh
cd scripts/browser
npm run test:tairitsu                                       # all five suites
NODE_OPTIONS="--experimental-strip-types --disable-warning=ExperimentalWarning" \
  GAME_WASM_DIRECTORY=../../plugin/wasm node battle-actions.ts
NODE_OPTIONS="--experimental-strip-types --disable-warning=ExperimentalWarning" \
  ADMIN_WASM_DIRECTORY=../../plugin/wasm node admin-actions.ts
```

Each suite waits up to 90 seconds for `#app` to lose `data-booting` after its
first navigation and after every reload; a failed boot is reported with the
error rendered into `#app`. Differences between the bundles show up as ordinary
assertion failures. `npm run smoke:tairitsu` is a boot-only check of the same
bundle on chromium, firefox and webkit.

## Live PHP and MariaDB integration

`live-player.ts` sends every API request from the real game WASM to PHP CGI and
MariaDB. It checks purchasing medicine, finding it in the backpack, and using it
on an eligible Pokemon, then starting a battle, using a skill and reloading it.
Assertions also read the database to verify money, inventory, HP, PP, revisions, and
request receipts. Cosmetic images are placeholders; API responses are never mocked.

Use a disposable local MariaDB server and a database user allowed to create and
drop test databases. PHP CLI and CGI both need `mysqli`. From the repository root:

```sh
NODE_OPTIONS="--experimental-strip-types --disable-warning=ExperimentalWarning" \
  TSDM_DB_HOST=127.0.0.1 TSDM_DB_PORT=3306 TSDM_DB_USER=root \
  TSDM_DB_PASSWORD=test-password node scripts/browser/live-player.ts
```

Set `TSDM_PHP_CLI`, `TSDM_PHP_CGI`, or `TSDM_PHP_INI` when PHP executables or their
configuration are outside the default paths. The runner creates a random
`tsdm_test_browser_*` database, checks its ownership marker before inspection or
deletion, and removes that database in `finally`, including after a failed test.
It supplies only the Discuz login boundary and minimal forum tables, so it does
not test the forum's actual login or deployment routing. The production formhash
wrapper is used, and PHP receives the header sent by the browser.

This suite is separate from `npm test`, which does not require MariaDB. Its request
transcript, screenshots, and trace are saved under `artifacts/live-player/`.
