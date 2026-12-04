// Bundle-agnostic page shells and static server shared by the browser regression
// suites, so the same assertions run against either WASM frontend:
//
//   plugin/wasm   Dioxus (wasm-bindgen "web" output, mounted into <div id="main">)
//   plugin/wasm2  tairitsu (WASM component + jco wrapper, booted by boot.js into
//                 <div id="app" data-booting>, see plugin/game_v2.inc.php and
//                 plugin/admin_v2.inc.php)
//
// The bundle is selected with GAME_WASM_DIRECTORY / ADMIN_WASM_DIRECTORY; a
// relative path resolves against the current working directory (scripts/browser
// when started through npm), as it always has.
const fs = require('node:fs');
const fsp = fs.promises;
const path = require('node:path');

const WASM_PREFIX = '/source/plugin/pokemon/wasm/';
const WASM2_PREFIX = '/source/plugin/pokemon/wasm2/';
// Both static roots always resolve from the repository so a tairitsu page can
// still load the shared game.css from plugin/wasm.
const STATIC_ROOTS = {
  [WASM_PREFIX]: path.resolve(__dirname, '../../plugin/wasm'),
  [WASM2_PREFIX]: path.resolve(__dirname, '../../plugin/wasm2'),
};
const BOOT_TIMEOUT_MS = 90000;
const FORMHASH = 'browserfixture';
const MIME = {
  '.wasm': 'application/wasm', '.js': 'text/javascript', '.mjs': 'text/javascript',
  '.css': 'text/css', '.json': 'application/json', '.html': 'text/html',
  '.svg': 'image/svg+xml', '.png': 'image/png',
};

function detect(envName, bootFile, manifestFile) {
  const defaultDirectory = path.resolve(__dirname, '../../plugin/wasm');
  const directory = path.resolve(process.env[envName] || defaultDirectory);
  const isFile = name => {
    try {
      return fs.statSync(path.join(directory, name)).isFile();
    } catch {
      return false;
    }
  };
  if (!fs.existsSync(directory)) throw new Error(`${envName} does not point to an existing directory: ${directory}`);
  // Only the tairitsu bundles ship a boot script next to their manifest.
  const kind = isFile(bootFile) && isFile(manifestFile) ? 'tairitsu' : 'dioxus';
  return {kind, directory, prefix: kind === 'tairitsu' ? WASM2_PREFIX : WASM_PREFIX};
}

function gameBundle() {
  return detect('GAME_WASM_DIRECTORY', 'boot.js', 'manifest.json');
}

function adminBundle() {
  return detect('ADMIN_WASM_DIRECTORY', 'admin-boot.js', 'admin-manifest.json');
}

// Static roots for serveStatic: the selected bundle's directory is served under
// its own prefix, which keeps GAME_WASM_DIRECTORY=/some/other/build working for
// the Dioxus bundles exactly as before.
const staticMounts = bundle => ({[bundle.prefix]: bundle.directory});

async function serveStatic(req, res, url, mounts = {}) {
  const prefix = Object.keys(STATIC_ROOTS).find(candidate => url.pathname.startsWith(candidate));
  if (!prefix) return false;
  const root = path.resolve(mounts[prefix] || STATIC_ROOTS[prefix]);
  const notFound = reason => {
    console.error(`[bundle.cjs] 404 ${url.pathname} (${reason})`);
    res.writeHead(404, {'Content-Type': 'text/plain; charset=utf-8'});
    res.end('not found');
  };
  let filename;
  try {
    filename = path.resolve(root, decodeURIComponent(url.pathname.slice(prefix.length)));
  } catch {
    filename = null; // malformed escape
  }
  // Traversal and anything outside the root are simply not served.
  if (!filename || !filename.startsWith(root + path.sep)) {
    notFound('outside root');
    return true;
  }
  let bytes;
  try {
    if (!(await fsp.stat(filename)).isFile()) throw new Error('not a file');
    bytes = await fsp.readFile(filename);
  } catch (error) {
    notFound(error.code || error.message);
    return true;
  }
  res.writeHead(200, {'Content-Type': MIME[path.extname(filename).toLowerCase()] || 'application/octet-stream'});
  res.end(bytes);
  return true;
}

// Resolves once the selected bundle is mounted. The Dioxus bundles render
// synchronously from their module script, so there is nothing to wait for; a
// tairitsu page is ready when boot.js drops data-booting from #app.
async function waitForApp(page, bundle) {
  if (bundle.kind !== 'tairitsu') return;
  await page.waitForSelector('#app:not([data-booting]), #app[data-boot-failed], #app[data-panic]', {timeout: BOOT_TIMEOUT_MS});
  const problem = await page.evaluate(() => {
    const app = document.getElementById('app');
    if (!app) return '#app is missing';
    if (app.hasAttribute('data-boot-failed')) return `boot failed: ${app.textContent.replace(/\s+/g, ' ').trim().slice(0, 600)}`;
    if (app.hasAttribute('data-panic')) return `panic: ${app.getAttribute('data-panic')}`;
    return null;
  });
  if (problem) throw new Error(`tairitsu app did not boot: ${problem}`);
}

// Same request convention as plugin/game_v2.inc.php and plugin/admin_v2.inc.php:
// same-origin fetches carry the formhash header.
const FORMHASH_SCRIPT = `<script>
(function() {
  var formhash = '${FORMHASH}';
  var _fetch = window.fetch;
  window.fetch = function(url, opts) {
    var target = new URL(url instanceof Request ? url.url : String(url), location.href);
    if (target.origin !== location.origin) return _fetch.apply(this, arguments);
    if (url instanceof Request) {
      var headers = new Headers(url.headers);
      headers.set('X-Pm-Formhash', formhash);
      return _fetch.call(this, new Request(url, {headers: headers}), opts);
    }
    var init = Object.assign({}, opts);
    var h = new Headers(init.headers || {});
    h.set('X-Pm-Formhash', formhash);
    init.headers = h;
    return _fetch.call(this, url, init);
  };
})();
</script>`;

// Boot tail shared by both tairitsu shells: boot.js registers window.__tairitsuBoot,
// which mounts the component into #app and removes data-booting. A failed boot is
// rendered into #app and flagged with data-boot-failed so waitForApp reports it.
function tairitsuBoot(prefix, bootFile, failBody) {
  return `<script src="${prefix}${bootFile}"></script>
<script type="module">
(function() {
  var app = document.getElementById('app');
  function fail(err) {
    var msg = String(err && err.stack ? err.stack : err).replace(/&/g, '&amp;').replace(/</g, '&lt;');
    if (!app) return;
    app.setAttribute('data-boot-failed', '');
    ${failBody}
    if (window.console) console.error('[tairitsu] boot failed', err);
  }
  if (typeof window.__tairitsuBoot !== 'function') { fail(new Error('${bootFile} did not execute')); return; }
  window.__tairitsuBoot().catch(fail);
})();
</script>`;
}

const escapeHtml = value => String(value).replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');

// Full page for the game frontend. Options: title, lang, viewportMeta, extraHead.
function gameShell(bundle, options = {}) {
  const {title = '', lang, viewportMeta = false, extraHead = ''} = options;
  if (bundle.kind === 'tairitsu') {
    return `<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">${title ? `<title>${title}</title>` : ''}
<link rel="stylesheet" href="${WASM_PREFIX}game.css">
<link rel="stylesheet" href="${bundle.prefix}hikari.css">${extraHead}
<div id="main"><div id="app" data-booting><div id="loading"><p style="font-size:18px;color:#333;margin-bottom:16px">正在加载宠物中心</p></div></div></div>
${FORMHASH_SCRIPT}
${tairitsuBoot(bundle.prefix, 'boot.js', `app.innerHTML = '<p style="color:#c00;font-size:16px">加载失败</p>' +
      '<p style="font-size:13px;color:#666;white-space:pre-wrap">' + msg + '</p>';`)}
</html>`;
  }
  return `<!doctype html><html${lang ? ` lang="${lang}"` : ''}><meta charset="utf-8">${viewportMeta ? '<meta name="viewport" content="width=device-width,initial-scale=1">' : ''}${title ? `<title>${title}</title>` : ''}
<link rel="stylesheet" href="${bundle.prefix}game.css">${extraHead}<div id="main"></div><script type="module">
import init, {WebHandle} from '${bundle.prefix}_game.js';
await init({module_or_path:'${bundle.prefix}_game_bg.wasm'}); await new WebHandle().start();
</script></html>`;
}

// Page data the admin shell reads from #app (data-pm-*), mirroring admin_v2.inc.php.
const ADMIN_PAGE_DATA = {
  'site-name': 'Pokemon admin browser fixture',
  'user-id': '1',
  'user-name': 'Fixture Admin',
  'user-group': '管理员',
  'avatar': 'plugin.php?id=pokemon:pokemon&endpoint=avatar&uid=1&size=small',
  'plugin-version': 'browser-test',
  'forum-url': 'https://example.invalid/',
  'game-url': 'plugin.php?id=pokemon:game',
  'legacy-url': 'plugin.php?id=pokemon:game&index=admin&ui=v1',
  'logout-url': 'member.php?action=logout&formhash=' + FORMHASH,
};

// Full page for the admin frontend. Options: title, lang, extraHead, pageData.
function adminShell(bundle, options = {}) {
  const {title = '', lang, extraHead = '', pageData = {}} = options;
  if (bundle.kind === 'tairitsu') {
    const attrs = Object.entries({...ADMIN_PAGE_DATA, ...pageData})
      .map(([key, value]) => ` data-pm-${key}="${escapeHtml(value)}"`).join('');
    return `<!DOCTYPE html><html lang="zh-CN" data-mode="light">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escapeHtml(title)}</title>
<script>
(function () {
  try {
    var mode = localStorage.getItem('pm-admin-mode');
    document.documentElement.setAttribute('data-mode', mode === 'dark' ? 'dark' : 'light');
  } catch (e) {}
})();
</script>
<link rel="stylesheet" href="${bundle.prefix}admin-hikari.css">
<link rel="stylesheet" href="${bundle.prefix}admin.css">
<link rel="stylesheet" href="${bundle.prefix}admin-dx.css">${extraHead}
</head>
<body>
<div id="app" data-booting${attrs}>
  <div id="loading"><div class="pm-boot-ring"></div><p>正在加载管理后台</p></div>
</div>
${FORMHASH_SCRIPT}
${tairitsuBoot(bundle.prefix, 'admin-boot.js', `app.removeAttribute('data-booting');
    app.innerHTML = '<div class="admin-boot-failed"><p class="admin-error">管理后台加载失败</p><pre>' + msg + '</pre></div>';`)}
</body>
</html>`;
  }
  return `<!doctype html><html${lang ? ` lang="${lang}"` : ''}><meta charset="utf-8">${title ? `<title>${title}</title>` : ''}
<link rel="stylesheet" href="${bundle.prefix}admin.css">
<script src="${bundle.prefix}lucide.min.js"></script>${extraHead}
<div id="main"></div><script type="module">
import init, { WebHandle } from '${bundle.prefix}_admin.js';
await init({module_or_path: '${bundle.prefix}_admin_bg.wasm'});
await new WebHandle().start();
</script></html>`;
}

module.exports = {gameBundle, adminBundle, staticMounts, serveStatic, waitForApp, gameShell, adminShell};
