#!/usr/bin/env python3
"""构建 tairitsu 版管理后台（_admin）到 plugin/wasm/。

复用 build_tairitsu_poc.py 的 vendor/glue/shim 装配（同一份共享资产），
只生成 admin 自己的组件产物与启动脚本：

  1. cargo build -p _admin --target wasm32-wasip2 --release
  2. jco transpile 到临时目录，仅拷贝 _admin* 到 component-wrapper/
     （与 _game* 共存，互不覆盖）
  3. 写 admin-boot.js / admin-manifest.json（入口页 admin_v2.inc.php 用）

用法与 poc 脚本一致：--skip-build / --skip-vendor。
"""

import argparse
import importlib.util
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]

# 复用 poc 脚本的共享装配与常量（OUT / INTERFACE_MAP / ...）。
_spec = importlib.util.spec_from_file_location("poc_build", HERE / "build_tairitsu_poc.py")
poc = importlib.util.module_from_spec(_spec)
sys.modules["poc_build"] = poc
_spec.loader.exec_module(poc)

OUT = poc.OUT
OUT_REL = poc.OUT_REL
OUT_REL_URL = poc.OUT_REL_URL
INTERFACE_MAP = poc.INTERFACE_MAP

ADMIN_DIR = ROOT / "rust" / "admin"
WASM_ARTIFACT = ADMIN_DIR / "target" / "wasm32-wasip2" / "release" / "_admin.wasm"
COMPONENT = "_admin"

# 宿主 chrome：hikari 留给宿主驱动的两样东西（覆盖式滚动条、窗口进出场）。
# 源码是 TypeScript（仓库规则：手写 JS 一律 .ts，.js 只做产物），由这里用 Node
# 的类型剥离编译成 plugin/wasm/admin-chrome.js，admin-boot.js 在组件启动前装载。
# 缓存戳取产物自己的 mtime，不跟 wasm 的构建戳走：只改了它、Rust 没动的时候
# wasm 的构建戳不变，它不能跟着一起被浏览器缓存住。
HOST_CHROME_SOURCE = ADMIN_DIR / "host" / "admin-chrome.ts"
HOST_CHROME_NAME = "admin-chrome.js"

# 注入 admin-boot.js 的宿主 chrome 装载段（落在 __tairitsuBoot 之前）。
HOST_CHROME_LOADER = """\
  // 宿主 chrome（hikari 的覆盖式滚动条 + 窗口进出场）：同样是普通 script，要在
  // 组件启动前同步就位——它的观察器得先于第一帧补丁。装载失败只降级（原生
  // 滚动条、硬切），不阻断后台启动。
  function loadHostChrome() {
    if (globalThis.__adminChrome) return Promise.resolve();
    return new Promise(function (resolve) {
      var script = document.createElement('script');
      script.src = BASE + '/admin-chrome.js?v=' + HOST_CHROME_ID;
      script.onload = resolve;
      script.onerror = function () {
        console.error('[admin] admin-chrome.js failed to load: native scrollbars and hard cuts stay');
        resolve();
      };
      document.head.appendChild(script);
    });
  }

"""

# hikari-components 的 styles/index.scss 里一行 vue-mirror 组件表导入。
MIRROR_IMPORT_RE = re.compile(r"^\s*@import\s+'(\./vue-mirror/[^']+)'\s*;", re.MULTILINE)


def cargo_build(skip: bool) -> Path:
    wasm = WASM_ARTIFACT
    if skip and wasm.exists():
        print("[admin] skip cargo build")
        return wasm
    result = subprocess.run(
        [
            "cargo", "build",
            "--manifest-path", str(ADMIN_DIR / "Cargo.toml"),
            "--target", "wasm32-wasip2",
            "--release",
        ],
        cwd=str(ADMIN_DIR),
        check=False,
        shell=False,
    )
    if result.returncode != 0:
        sys.exit(result.returncode)
    if not wasm.exists():
        sys.exit("admin wasm artifact missing after build")
    return wasm


def jco_transpile_admin(wasm: Path) -> None:
    """转译到临时目录后只拷贝 _admin*（component-wrapper 与 _game 共存）。"""
    wrapper = OUT / "component-wrapper"
    wrapper.mkdir(parents=True, exist_ok=True)
    npx = shutil.which("npx") or "npx.cmd"
    with tempfile.TemporaryDirectory() as td:
        tmp_out = Path(td) / "wrapper"
        result = subprocess.run(
            [
                npx, "--yes", "@bytecodealliance/jco",
                "transpile", str(wasm), "-o", str(tmp_out),
            ],
            check=False,
            shell=False,
        )
        if result.returncode != 0:
            sys.exit(result.returncode)
        for src in tmp_out.iterdir():
            if src.name.startswith(COMPONENT):
                shutil.copy2(src, wrapper / src.name)


def bust_wrapper_cache(build_id: str) -> None:
    wrapper = OUT / "component-wrapper" / f"{COMPONENT}.js"
    js = wrapper.read_text(encoding="utf-8")
    js = js.replace(
        f"./{COMPONENT}.core.wasm", f"./{COMPONENT}.core.wasm?v={build_id}"
    )
    wrapper.write_text(js, encoding="utf-8")


# 导入对账用 poc 脚本的同一份（逐函数、三份产物全查，见其 verify_imports）：
# admin 独有的导入（如 location.setHref）以前不在接口级对账的视野里。


def copy_host_chrome() -> None:
    """rust/admin/host/admin-chrome.ts → plugin/wasm/admin-chrome.js（剥离类型）。"""
    node = shutil.which("node") or "node"
    script = (
        "const fs=require('fs'),m=require('node:module');"
        "const src=fs.readFileSync(process.argv[1],'utf8');"
        "process.stdout.write(m.stripTypeScriptTypes(src,{mode:'strip'}));"
    )
    result = subprocess.run(
        [node, "--disable-warning=ExperimentalWarning", "-e", script, str(HOST_CHROME_SOURCE)],
        check=False,
        capture_output=True,
    )
    if result.returncode != 0:
        sys.exit(f"host chrome type stripping failed:\n{result.stderr.decode('utf-8', 'replace')}")
    output = OUT / HOST_CHROME_NAME
    output.write_bytes(result.stdout)
    print(f"[admin] host chrome → {output.name} ({len(result.stdout)} bytes)")


def replace_once(text: str, old: str, new: str) -> str:
    """替换恰好一处。锚点落空就报错退出：模板变了措辞，宁可构建失败，也别
    悄悄生成一份少了宿主 chrome 的启动脚本。"""
    if text.count(old) != 1:
        sys.exit(f"boot.js template anchor not found exactly once: {old!r}")
    return text.replace(old, new)


def write_boot_assets(build_id: str) -> None:
    """admin-boot.js：以 boot.js 为模板，替换组件名与产物清单，并在组件
    启动前装上宿主 chrome。

    boot.js 的装配（importmap / MessageChannel rAF / 同步 glue-core /
    findStart / pm-flush 观察器）已在本仓库验证可靠，直接复用最稳。
    """
    boot = (OUT / "boot.js").read_text(encoding="utf-8")
    boot = boot.replace(
        "由 scripts/publish/build_tairitsu_poc.py 生成",
        "由 scripts/publish/build_tairitsu_admin.py 生成（模板：boot.js）",
    )
    chrome_id = str(int((OUT / HOST_CHROME_NAME).stat().st_mtime))
    boot = replace_once(
        boot,
        "import(BASE + '/component-wrapper/_game.js?b=' + BUILD_ID)",
        "import(BASE + '/component-wrapper/_admin.js?b=' + BUILD_ID)",
    )
    boot = replace_once(
        boot,
        "  var BASE = ",
        f"  var HOST_CHROME_ID = '{chrome_id}';\n  var BASE = ",
    )
    boot = replace_once(
        boot,
        "  // 挂载点：#app 由 PHP 模板预置。",
        HOST_CHROME_LOADER + "  // 挂载点：#app 由 PHP 模板预置。",
    )
    boot = replace_once(
        boot,
        "    return loadGlueCore().then(function () {\n"
        "      return import(BASE + '/component-wrapper/_admin.js?b=' + BUILD_ID);",
        "    return loadGlueCore().then(function () {\n"
        "      return loadHostChrome();\n"
        "    }).then(function () {\n"
        "      return import(BASE + '/component-wrapper/_admin.js?b=' + BUILD_ID);",
    )
    (OUT / "admin-boot.js").write_text(boot, encoding="utf-8")

    manifest = {
        "build_id": build_id,
        "base": OUT_REL_URL,
        "entry": f"{OUT_REL_URL}/admin-boot.js?v={build_id}",
        "component": f"{OUT_REL_URL}/component-wrapper/{COMPONENT}.js?b={build_id}",
        "interfaces": sorted(INTERFACE_MAP),
    }
    (OUT / "admin-manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


def compile_admin_css() -> None:
    """编译 rust/admin/styles/main.scss → plugin/wasm/admin.css。

    后台样式归前端：以前这段 CSS 内联在 admin_v2.inc.php 里，PHP 改样式、
    `<style>` 还直接落在论坛页面上。现在由这里产出，入口页只挂 `<link>`。
    """
    source = ADMIN_DIR / "styles" / "main.scss"
    output = OUT / "admin.css"
    sass = shutil.which("sass")
    if not sass:
        sys.exit("sass not found on PATH (needed for rust/admin/styles/main.scss)")
    result = subprocess.run(
        [sass, "--style=compressed", "--no-source-map", "--quiet", str(source), str(output)],
        check=False,
        shell=False,
    )
    if result.returncode != 0:
        sys.exit(result.returncode)


def compile_dx_css() -> None:
    """编译 rust/admin/styles/fragments.scss → plugin/wasm/admin-dx.css。

    fragments.scss 复用 Dioxus 后台的 SCSS partial（按钮 / 表格 / 吐司 / 表单字段 /
    弹窗 / 发放向导……），这些 partial 把作用域硬编码为 `#main`，而后台的挂载点
    是 `#app`：编译后把 `#main` 改写成 `#app` 再落盘。selector 里不会出现
    别的 `#main` 用法（partial 只写 `#main .xxx`），整串替换即安全。

    partial `@use` 的 styles-core/_variables.scss 是仓库内的源文件（设计令牌），
    所以任何检出上都能直接编译——plugin/wasm/ 下的产物不入库（见仓库根 .gitignore）。
    """
    source = ADMIN_DIR / "styles" / "fragments.scss"
    output = OUT / "admin-dx.css"
    if not (ROOT / "styles-core").is_dir():
        sys.exit(
            "styles-core/ is missing: it is committed source (design tokens),\
 needed to compile fragments.scss"
        )
    sass = shutil.which("sass")
    if not sass:
        sys.exit("sass not found on PATH (needed for rust/admin/styles/fragments.scss)")
    with tempfile.TemporaryDirectory() as td:
        compiled = Path(td) / "admin-dx.css"
        result = subprocess.run(
            [sass, "--style=compressed", "--no-source-map", "--quiet", str(source), str(compiled)],
            check=False,
            shell=False,
        )
        if result.returncode != 0:
            sys.exit(result.returncode)
        css = compiled.read_text(encoding="utf-8")
    if "#main" not in css:
        sys.exit("fragments.scss compiled without a single '#main' scope: the partials changed")
    css = css.replace("#main", "#app")
    output.write_text(css, encoding="utf-8", newline="\n")
    print(f"[admin] dx.css: Dioxus fragments rescoped to #app → {output.name} ({output.stat().st_size} bytes)")


def hikari_packages_dir() -> Path:
    """hikari 检出的 packages/ 目录。

    从 cargo metadata 读 hikari-components 的 manifest 位置：依赖来自 git 检出
    还是本地 path patch，答案都是同一个目录，所以 CI 与本地开发共用这一条路径。
    """
    result = subprocess.run(
        [
            "cargo", "metadata",
            "--format-version", "1",
            "--manifest-path", str(ADMIN_DIR / "Cargo.toml"),
        ],
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
        shell=False,
        cwd=str(ADMIN_DIR),
    )
    if result.returncode != 0:
        sys.exit(result.stderr)
    for pkg in json.loads(result.stdout)["packages"]:
        if pkg["name"] == "hikari-components":
            return Path(pkg["manifest_path"]).resolve().parent.parent
    sys.exit("hikari-components not found in cargo metadata")


def hikari_mirror_imports(packages: Path) -> list[str]:
    """hikari-components 全局表里全部 vue-mirror 组件表，路径改写成相对
    `<hikari>/packages`（编译时的 --load-path）。

    清单从 hikari 自己的 styles/index.scss 里取：锁定哪个版本的 hikari，
    入口就跟到哪个版本，不在本仓库手抄一份会过期的列表。
    """
    index = packages / "components" / "src" / "styles" / "index.scss"
    found = MIRROR_IMPORT_RE.findall(index.read_text(encoding="utf-8"))
    if not found:
        sys.exit(f"no vue-mirror sheet imports found in {index}")
    return [f"components/src/styles{path[1:]}" for path in found]


def compile_hikari_css() -> None:
    """编译 hikari 样式入口 → plugin/wasm/admin-hikari.css。

    后台整壳用 hikari 标准件（AdminShell / AdminHeader / NavSidebar / Modal …），
    组件样式不再手写皮肤。入口分两段：

    - 头部：rust/admin/styles/hikari.scss 里的静态 @use（Vue 侧的规范基础层）；
    - 尾部：hikari 的全部 vue-mirror 组件表（见 hikari_mirror_imports）。

    有意不走 hikari-components 自己的 styles/index.scss 整表——那张表还带着
    Gen-1 主题基座，其中的元素级按钮基线会把镜像壳里 s-* 类的原生控件重画
    （AdminHeader 的头像按钮被挤成 0 宽）；Vue 的规范组合不含这一层。
    """
    source = ADMIN_DIR / "styles" / "hikari.scss"
    output = OUT / "admin-hikari.css"
    sass = shutil.which("sass")
    if not sass:
        sys.exit("sass not found on PATH (needed for rust/admin/styles/hikari.scss)")
    packages = hikari_packages_dir()
    # 只取入口里的 @use / @import 行；注释留在源文件里给读的人。
    head = [
        line
        for line in source.read_text(encoding="utf-8").splitlines()
        if line.startswith("@use ") or line.startswith("@import ")
    ]
    mirror = [f'@import "{path}";' for path in hikari_mirror_imports(packages)]
    with tempfile.TemporaryDirectory() as td:
        entry = Path(td) / "hikari-entry.scss"
        entry.write_text("\n".join(head + mirror) + "\n", encoding="utf-8")
        result = subprocess.run(
            [
                sass, "--style=compressed", "--no-source-map", "--quiet",
                "--load-path", str(packages),
                # 组件表里的主题 partial 以裸名 @use（'variables' / 'mixins'）。
                "--load-path", str(packages / "theme" / "styles"),
                str(entry), str(output),
            ],
            check=False,
            shell=False,
        )
    if result.returncode != 0:
        sys.exit(result.returncode)
    print(
        f"[admin] hikari.css: {len(head)} base sheets + {len(mirror)} vue-mirror "
        f"sheets → {output.name} ({output.stat().st_size} bytes)"
    )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-build", action="store_true")
    parser.add_argument("--skip-vendor", action="store_true")
    args = parser.parse_args()

    OUT.mkdir(parents=True, exist_ok=True)
    compile_hikari_css()
    compile_admin_css()
    compile_dx_css()
    copy_host_chrome()
    # Rust 镜像自带、但 Vue 表没覆盖的组件样式（见 dump_hikari_mirror_css.py）。
    # 必须在 compile_hikari_css 之后：它拿编译产物里已有的 .hk-* 类名做底，
    # 只补缺的那几段。
    mirror = subprocess.run(
        [sys.executable, "-I", str(HERE / "dump_hikari_mirror_css.py")],
        check=False,
    )
    if mirror.returncode != 0:
        sys.exit("mirror-only hikari CSS dump failed")
    wasm = cargo_build(args.skip_build)
    jco_transpile_admin(wasm)
    build_id = str(int(wasm.stat().st_mtime))
    bust_wrapper_cache(build_id)
    poc.verify_imports()
    # 共享资产段（glue / shims / boot.js）与另两份构建串行，见 poc.shared_assets_lock。
    with poc.shared_assets_lock():
        if not args.skip_vendor:
            poc.vendor_copy()
        elif not (OUT / "glue").is_dir() or not (OUT / "wasi").is_dir():
            sys.exit("--skip-vendor requires existing plugin/wasm/glue and plugin/wasm/wasi")
        # glue getParentElement 补丁已随上游 #124 的合入退役（见 poc 脚本主流程注释）。
        poc.verify_glue_exports()
        poc.write_boot_assets()  # 刷新 boot.js 模板（importmap 随 INTERFACE_MAP 变化）
        poc.shims_from_glue(build_id)
        poc.glue_core()
        write_boot_assets(build_id)
    print("[admin] done →", OUT)


if __name__ == "__main__":
    main()
