// Runs the five browser regression suites against the tairitsu bundles in
// plugin/wasm with exactly the assertions used for the Dioxus bundles.
// Every suite runs even after an earlier one failed; the exit code is non-zero
// when any suite fails. Relative bundle paths elsewhere resolve against this
// directory, so the variables are set to absolute paths here.
import path from 'node:path';
import {spawnSync} from 'node:child_process';

// The suites are TypeScript: every child needs the same type-stripping flags
// this process was started with. Node cannot infer them across execPath.
const NODE_FLAGS = ['--experimental-strip-types', '--disable-warning=ExperimentalWarning'];
const suites = ['battle-actions.ts', 'storage-inventory.ts', 'player-actions.ts', 'admin-actions.ts', 'admin-effects.ts'];
const wasm = path.resolve(import.meta.dirname, '../../plugin/wasm');
const env: NodeJS.ProcessEnv = {...process.env, GAME_WASM_DIRECTORY: wasm, ADMIN_WASM_DIRECTORY: wasm};
let failed = 0;
for (const suite of suites) {
  console.log(`\n=== ${suite} (tairitsu: ${wasm}) ===`);
  const args = [...NODE_FLAGS, path.join(import.meta.dirname, suite)];
  if (spawnSync(process.execPath, args, {stdio: 'inherit', env}).status !== 0) failed++;
}
console.log(`\n${suites.length - failed}/${suites.length} suites passed against plugin/wasm`);
process.exitCode = failed ? 1 : 0;
