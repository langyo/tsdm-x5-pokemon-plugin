#!/usr/bin/env python3
"""Build and package the TSDM Pokemon plugin into an X5-installable zip.

Usage:
    python scripts/publish/build.py [--version X.Y.Z] [--with-theme]
    python scripts/publish/build.py --verify <zip>

The produced zip contains a `pokemon/` directory at its root, matching the
`"directory": "pokemon/"` entry in discuz_plugin_pokemon.json. Users unzip it
and upload the folder to Discuz's `source/plugin/` directory, then enable the
plugin in the admin panel.
"""

import argparse
import json
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PLUGIN = ROOT / "plugin"
WASM = PLUGIN / "wasm"
DIST = ROOT / "dist"
STAGE = DIST / "staging"
PLUGIN_NAME = "pokemon"
THEME_NAME = "re_tsdm_newWing"
VERSION_FILE = ROOT / "VERSION"
MIGRATIONS_DIR = ROOT / "migrations" / "from-x3"
INIT_D_DIR = ROOT / "docker" / "init.d"

SEED_SQL_FILES = [
    "02-pokemon-schema.sql",
    "04-pokemon-config.sql",
    "05-pokemon-data.sql",
    "06-pokemon-items.sql",
    "07-pokemon-maps.sql",
    "08-pokemon-evolutions.sql",
    "09-pokemon-skills.sql",
    "12-pokemon-statuses.sql",
    "13-pokemon-effects.sql",
]

# 日期前缀的升级迁移（migrations/2026-xx-*.sql）：面向已安装站点，
# 与 from-x3 迁移一起平铺打包进 zip 的 migrations/ 目录。
DATED_MIGRATIONS_GLOB = "2*.sql"

# plugin/wasm holds the tairitsu components (WASM components + jco wrapper, see
# scripts/publish/build_tairitsu_*.py). Everything under it ships except the
# TypeScript declarations the jco wrapper emits for development.
RUNTIME_WASM_TOP = {
    "boot.js", "manifest.json", "glue-core.js", "glue/", "shims/", "wasi/",
    "component-wrapper/", "hikari.css", "game.css",
    # admin-mirror.css 只在 hikari Rust 镜像有未进 Vue 表的样式时才由
    # dump_hikari_mirror_css.py 生成；#170 之后已无缺样式，不再作为必需资产。
    "admin-boot.js", "admin-manifest.json", "admin.css", "admin-dx.css", "admin-hikari.css",
    "admin-chrome.js",
    "cap-boot.js", "cap-manifest.json",
}
DEV_WASM_NAMES = {".gitignore"}
DEV_WASM_SUFFIXES = (".d.ts",)
DEV_WASM_DIRS = {"__pycache__"}

# 不打包的开发期目录：Discuz 参考代码，以及 Mimosa 安全插件的本地工作状态
# （.gitignore 已忽略，但 shutil 拷贝不认 gitignore，得在这里明确排除）。
DEV_PLUGIN_TOP = {"_x5-ref", ".mimosa"}

REQUIRED_IN_ZIP = [
    "pokemon/discuz_plugin_pokemon.json",
    "pokemon/install.php",
    "pokemon/uninstall.php",
    "pokemon/admin.inc.php",
    "pokemon/game.inc.php",
    "pokemon/pokemon.inc.php",
    "pokemon/api/index.php",
    "pokemon/wasm/boot.js",
    "pokemon/wasm/manifest.json",
    "pokemon/wasm/component-wrapper/_game.js",
    "pokemon/wasm/component-wrapper/_game.core.wasm",
    "pokemon/wasm/game.css",
    "pokemon/wasm/admin-boot.js",
    "pokemon/wasm/admin-manifest.json",
    "pokemon/wasm/component-wrapper/_admin.js",
    "pokemon/wasm/component-wrapper/_admin.core.wasm",
    "pokemon/wasm/admin-chrome.js",
    "pokemon/migrations/001_x3_to_x5_migration.sql",
    "pokemon/sql/02-pokemon-schema.sql",
    "pokemon/sql/05-pokemon-data.sql",
]

def read_version() -> str:
    if VERSION_FILE.exists():
        return VERSION_FILE.read_text(encoding="utf-8").strip()
    return "0.1.0"


def bump_patch_version(ver: str) -> str:
    parts = ver.split(".")
    if len(parts) != 3:
        return ver
    parts[2] = str(int(parts[2]) + 1)
    return ".".join(parts)


def write_version(ver: str):
    VERSION_FILE.write_text(ver + "\n", encoding="utf-8")
    manifest = PLUGIN / "discuz_plugin_pokemon.json"
    if manifest.exists():
        text = manifest.read_text(encoding="utf-8")
        text = re.sub(r'("version"\s*:\s*")[^"]*(")', lambda m: m.group(1) + ver + m.group(2), text, count=1)
        manifest.write_text(text, encoding="utf-8")

def git_bump_and_tag(ver: str):
    run(["git", "add", "VERSION", "plugin/discuz_plugin_pokemon.json"])
    run(["git", "commit", "-m", f"🔖 Bump version to {ver}."])
    run(["git", "tag", f"v{ver}"])
    run(["git", "push"])
    run(["git", "push", "--tags"])
    print(f"[publish] version bumped to {ver}, tagged v{ver}, pushed")


def default_version() -> str:
    manifest = PLUGIN / "discuz_plugin_pokemon.json"
    if manifest.exists():
        data = json.loads(manifest.read_text(encoding="utf-8"))
        if isinstance(data, dict) and isinstance(data.get("Data"), dict):
            version = data["Data"].get("version")
            if isinstance(version, str) and version.strip():
                return version.strip()
    return "0.1.0"


def run(cmd, cwd=ROOT):
    print(f"[publish] $ {' '.join(cmd)}", flush=True)
    subprocess.run(cmd, cwd=cwd, check=True)


def build_wasm():
    """Build the three tairitsu components and assemble plugin/wasm."""
    for script in ("build_tairitsu_poc.py", "build_tairitsu_admin.py", "build_tairitsu_cap.py"):
        run([sys.executable, str(ROOT / "scripts" / "publish" / script)])

def check_runtime_wasm():
    missing = [f for f in sorted(RUNTIME_WASM_TOP) if not (WASM / f).exists()]
    if missing:
        sys.exit(f"[publish] error: missing runtime assets in {WASM}: {', '.join(missing)}\n"
                 "        Run `python scripts/publish/build.py --build-wasm` first (or pass --skip-build only if assets exist).")

def stage_plugin():
    target = STAGE / PLUGIN_NAME
    if target.exists():
        shutil.rmtree(target)
    target.mkdir(parents=True)

    for entry in sorted(PLUGIN.iterdir()):
        if entry.name in DEV_PLUGIN_TOP:
            continue
        if entry.name == "wasm":
            def ignore(_dir, names):
                return [n for n in names if n in DEV_WASM_NAMES or n in DEV_WASM_DIRS or n.endswith(DEV_WASM_SUFFIXES)]
            shutil.copytree(entry, target / "wasm", ignore=ignore)
        else:
            dest = target / entry.name
            if entry.is_dir():
                shutil.copytree(entry, dest)
            else:
                shutil.copy2(entry, dest)

    mig_dest = target / "migrations"
    mig_dest.mkdir(exist_ok=True)
    if MIGRATIONS_DIR.exists():
        for sql in sorted(MIGRATIONS_DIR.glob("*.sql")):
            shutil.copy2(sql, mig_dest / sql.name)
    for sql in sorted(MIGRATIONS_DIR.parent.glob(DATED_MIGRATIONS_GLOB)):
        shutil.copy2(sql, mig_dest / sql.name)

    sql_dest = target / "sql"
    sql_dest.mkdir(exist_ok=True)
    if INIT_D_DIR.exists():
        for fname in SEED_SQL_FILES:
            src = INIT_D_DIR / fname
            if src.exists():
                shutil.copy2(src, sql_dest / fname)
        (sql_dest / "README.txt").write_text(
            "Pokemon Plugin — Database Initialization SQL\n"
            "==============================================\n\n"
            "For a fresh install (no existing data):\n"
            "  1. Upload pokemon/ to source/plugin/pokemon/\n"
            "  2. In Discuz admin, install the plugin (runs install.php → creates tables)\n"
            "  3. Import these SQL files in numeric order via phpMyAdmin or mysql CLI:\n"
            "       02-pokemon-schema.sql   (table structure — skip if install.php already ran)\n"
            "       04-pokemon-config.sql   (system config)\n"
            "       05-pokemon-data.sql     (pokemon species / Pokedex)\n"
            "       06-pokemon-items.sql    (item catalog)\n"
            "       07-pokemon-maps.sql     (map data)\n"
            "       08-pokemon-evolutions.sql (evolution chains)\n"
            "       09-pokemon-skills.sql   (skill catalog)\n\n"
            "For upgrading from an old X3/X2 database:\n"
            "  Run migrations/001_x3_to_x5_migration.sql instead — it renames columns\n"
            "  and preserves your existing data.\n"
            "\n"
            "For upgrading an existing X5 install to newer plugin versions:\n"
            "  Run the dated migrations in migrations/ in filename order, e.g.\n"
            "    2026-09-backfill-pokemon-exp.sql   (exp backfill)\n"
            "    2026-10-battle-engine-2.sql        (battle engine 2.0 tables/effects)\n"
            "  They are idempotent and safe to re-run.\n",
            encoding="utf-8",
        )

    return target


def stage_theme():
    source = ROOT / "template"
    if not source.exists():
        sys.exit("[publish] error: template/ directory not found")
    target = STAGE / THEME_NAME
    if target.exists():
        shutil.rmtree(target)
    shutil.copytree(source, target)
    return target


def make_zip(name: str, top: Path):
    zip_path = DIST / f"{name}.zip"
    zip_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as zf:
        for path in sorted(top.rglob("*")):
            if path.is_file():
                zf.write(path, arcname=f"{top.name}/{path.relative_to(top).as_posix()}")
    return zip_path


def verify_zip(zip_path: Path):
    if not zip_path.exists():
        sys.exit(f"[publish] error: {zip_path} not found")
    with zipfile.ZipFile(zip_path) as zf:
        names = set(zf.namelist())
        entries = [n for n in names if not n.endswith("/")]
        bad = [n for n in entries if ".." in n or n.startswith("/")]
        if bad:
            sys.exit(f"[publish] error: unsafe entries in {zip_path}: {bad}")
        missing = [n for n in REQUIRED_IN_ZIP if n not in names]
        if missing:
            sys.exit(f"[publish] error: missing required entries in {zip_path}: {missing}")
        # Every import the boot scripts declare must be inside the zip: a boot
        # whose importmap points at a shim that did not ship is a blank page.
        for boot in ("pokemon/wasm/boot.js", "pokemon/wasm/admin-boot.js", "pokemon/wasm/cap-boot.js"):
            content = zf.read(boot).decode("utf-8", errors="replace")
            imports = set(re.findall(r'"/source/plugin/pokemon/wasm/([^"?]+)', content))
            missing_imports = [i for i in sorted(imports) if f"pokemon/wasm/{i}" not in names]
            if missing_imports:
                sys.exit(f"[publish] error: {boot} imports files missing from {zip_path}: {missing_imports}")
        manifest = json.loads(zf.read("pokemon/discuz_plugin_pokemon.json"))
        if not isinstance(manifest.get("Data", {}).get("plugin"), dict):
            sys.exit("[publish] error: discuz_plugin_pokemon.json is not a valid Discuz plugin manifest")
        total = sum(i.file_size for i in zf.infolist())
    print(f"[publish] ok: {zip_path}")
    print(f"[publish]      entries={len(entries)} uncompressed={total / 1024 / 1024:.1f} MiB")
    return True


def main():
    parser = argparse.ArgumentParser(description="Build and package the TSDM Pokemon plugin for Discuz X5")
    parser.add_argument("--skip-build", action="store_true", help="skip the WASM rebuild")
    parser.add_argument("--build-wasm", action="store_true", help="only rebuild the tairitsu components into plugin/wasm")
    parser.add_argument("--with-theme", action="store_true", help="also package the tsdm_newWing theme")
    parser.add_argument("--version", help="override the package version (default: VERSION file)")
    parser.add_argument("--verify", metavar="ZIP", help="verify a previously built zip instead of building")
    parser.add_argument("--no-bump", action="store_true", help="skip version bump + git tag after packaging")
    parser.add_argument("--bump-only", action="store_true", help="only bump version + tag (no build/package)")
    parser.add_argument("--clean", action="store_true", help="wipe dist/ before building")
    args = parser.parse_args()

    if args.verify:
        verify_zip(Path(args.verify))
        return

    if args.clean and DIST.exists():
        shutil.rmtree(DIST)
        print(f"[publish] cleaned {DIST}")

    current_version = read_version()

    if args.bump_only:
        new_ver = bump_patch_version(current_version)
        write_version(new_ver)
        git_bump_and_tag(new_ver)
        return

    version = args.version or current_version
    version_tag = re.sub(r"[^A-Za-z0-9._-]", "-", version)

    if args.build_wasm:
        build_wasm()
        return

    if not args.skip_build:
        build_wasm()
    check_runtime_wasm()

    plugin_stage = stage_plugin()
    print(f"[publish] staged plugin at {plugin_stage}")
    zip_path = make_zip(f"tsdm-pokemon-{version_tag}", plugin_stage)
    verify_zip(zip_path)

    if args.with_theme:
        theme_stage = stage_theme()
        print(f"[publish] staged theme at {theme_stage}")
        theme_zip = make_zip(f"{THEME_NAME}-{version_tag}", theme_stage)
        verify_theme(theme_zip)

    if not args.no_bump:
        new_ver = bump_patch_version(current_version)
        write_version(new_ver)
        git_bump_and_tag(new_ver)


def verify_theme(zip_path: Path):
    if not zip_path.exists():
        sys.exit(f"[publish] error: {zip_path} not found")
    with zipfile.ZipFile(zip_path) as zf:
        names = set(zf.namelist())
        missing = [
            f"{THEME_NAME}/discuz_style_new_wing.json",
            f"{THEME_NAME}/common/header.htm",
            f"{THEME_NAME}/common/footer.htm",
            f"{THEME_NAME}/cells/common/header/css.htm",
        ]
        missing = [n for n in missing if n not in names]
        if missing:
            sys.exit(f"[publish] error: missing required theme entries in {zip_path}: {missing}")
        json.loads(zf.read(f"{THEME_NAME}/discuz_style_new_wing.json"))
        total = sum(i.file_size for i in zf.infolist())
        entries = [n for n in names if not n.endswith("/")]
    print(f"[publish] ok: {zip_path}")
    print(f"[publish]      entries={len(entries)} uncompressed={total / 1024 / 1024:.1f} MiB")
    return True


if __name__ == "__main__":
    main()
