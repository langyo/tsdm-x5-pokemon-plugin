// Runs the five browser regression suites against the tairitsu bundles in
// plugin/wasm with exactly the assertions used for the Dioxus bundles.
// Every suite runs even after an earlier one failed; the exit code is non-zero
// when any suite fails. Relative bundle paths elsewhere resolve against this
// directory, so the variables are set to absolute paths here.
const path = require('node:path');
const {spawnSync} = require('node:child_process');

const suites = ['battle-actions.cjs', 'storage-inventory.cjs', 'player-actions.cjs', 'admin-actions.cjs', 'admin-effects.cjs'];
const wasm = path.resolve(__dirname, '../../plugin/wasm');
const env = {...process.env, GAME_WASM_DIRECTORY: wasm, ADMIN_WASM_DIRECTORY: wasm};
let failed = 0;
for (const suite of suites) {
  console.log(`\n=== ${suite} (tairitsu: ${wasm}) ===`);
  if (spawnSync(process.execPath, [path.join(__dirname, suite)], {stdio: 'inherit', env}).status !== 0) failed++;
}
console.log(`\n${suites.length - failed}/${suites.length} suites passed against plugin/wasm`);
process.exitCode = failed ? 1 : 0;
