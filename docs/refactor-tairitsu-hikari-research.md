# Dioxus → Tairitsu + Hikari 前端重构：系统研究报告

> 研究日期：2026-11-04。tairitsu @ master `4a93466e`（0.5.26，2026-11-03），hikari @ origin/master `9d571fb4`（npm 0.55.276，crates 0.5.1）。
> 研究对象：`celestia/tairitsu`、`celestia/hikari`、本仓库 `rust/game`（46 个 rs 源文件 / 11,115 行 + 15 个 SCSS / 9,841 行）。

---

## 1. 结论摘要（TL;DR）

1. **可行，且契合度远超预期**。hikari 的 Rust 端 prelude 自述为 "Compatibility layer for migrating from Dioxus to Tairitsu"（`packages/components/src/prelude.rs`），tairitsu 官方甚至带有 Dioxus 迁移指南（`docs/en/guides/migration/dioxus-to-tairitsu.md`）。rsx! 语法形状、`use_signal` + `.read()/.write()`、`MouseData` 类型别名、`dangerous_inner_html` 全部与 Dioxus 兼容或同名。
1. **组件覆盖矩阵几乎全覆盖**（见 §6）：商店宫格/分页/Tooltip/Toast/Modal/Drawer/Tabs/徽标/表单/侧栏/列表/树/右键菜单/战斗日志/地图 scene 家族，hikari 全部有现成或薄封装可用的组件；中文（zh-Hans）内置于 hikari-i18n。
1. **最大技术风险：无 async spawn**。tairitsu 没有 `spawn`/`spawn_local`/wasm-bindgen-futures；`use_resource` 的文档注释自认 "async execution not supported on WASM targets"（`hooks/src/suspense.rs:494`）。而现有 game 前端的所有 API 调用（购买/战斗/刷新）都跑在 `spawn(async move { … })` 上。**这是 POC 第一优先验证项**，候选方案见 §5.2。
1. **构建链完全换血**：wasm32-unknown-unknown + wasm-bindgen → **wasm32-wasip2 组件 + jco 转译**，产物是纯静态文件（JS 模块 + wasm + glue + wasi-shim），可由任意静态服务器（含 PHP 目录）伺服。`examples/website/README.md` 明确演示 `python3 -m http.server` 即可伺服。
1. **嵌入 Discuz 页面的可行路径已找到**，但生成的 index.html 用根绝对路径且硬编码 `#app`——需要手写 boot 脚本（参照 `scripts/build_cdn_demo.py` 的 importmap + 手动装配模式），Rust 侧手动 `get_element_by_id(0, "main") → init_runtime → store_initial_vnode`。
1. **许可证义务（SySL 1.0）**：分发即须携带「含 AI 生成代码」声明 + 模型披露（对象代码分发时须对最终用户可见，如关于页/文档）。这是不可豁免的条款（§2），需要在发布流程里落实。
1. **两库 API 高频漂移**（周级重写、双版本族 0.3→0.5 跳变），**必须以 git rev 精确锁定依赖**。

---

## 2. 框架定位与版本

| | Tairitsu | Hikari |
| --- | --- | --- |
| 定位 | WASM 组件模型全栈框架（VDOM + hooks + rsx! + 编译期 scss!/svg! + SSR + dev/build 工具链） | 同一设计系统双端 UI 库：Rust/WASM（跑在 tairitsu 上）+ Vue3 端 |
| 版本 | 0.5.26（crates 锁步版本；注意 0.5.23 从未发布，消费须 `^0.5.24+`） | crates 0.5.1（2026-10-31）；npm `@celestia-island/hikari` 0.55.276 |
| 活跃度 | 每日提交；13 个 CI 工作流（含视觉回归/浏览器 e2e） | npm 近日更；PR 编号 > #1064；CI 含 wasm32-wasip2 check + vue-mirror 漂移检查 |
| 许可证 | SySL 1.0（Apache-2.0 等效授予 + AI 披露义务；仓库 Cargo.toml 却写 MIT，元数据不一致） | 同 SySL 1.0 |

Hikari 结构：Vue 3 包（`packages/vue`）是**规范源**；Rust 端每个组件文件自称 "mirror of the canonical Vue `Hk*`"，直接 `scss! { file: "src/styles/vue-mirror/...", no_hash }` 编译同一张 SCSS 表进二进制，文件头逐条记录与 Vue 端的"适配差异"（无 Teleport/无焦点陷阱/无自动翻转等）。**读组件头注释就是读文档**（docs/ 目录滞后于代码）。

---

## 3. 现有前端盘点（迁移工作量基线）

- `rust/game`：46 个 rs 文件 / 11,115 行。页面：shop / battle(+battle/) / adventure / `my_pokemon`（最大，约 2,500 行）/ inventory / `pokemon_storage` / `pokemon_center` / home / welcome；组件：layout（sidebar/header）、common（popup/modal/toast/type_badge/icon/pet_marks/loading_overlay/providers）、pokemon（mini_grid/tooltip）；状态：`state/ui.rs`（popup/modal/toast 全局态）+ 各 hooks。
- `rust/admin`：16,845 行 —— **本阶段不动**（管理端保持 Dioxus，待 game 端验证后再议）。
- 样式：15 个 SCSS 组件文件 + variables/mixins/fonts ≈ 9,841 行，含 `$color-*` 主题变量体系 —— 可整体迁移到 tairitsu 的 packager SCSS 管线（grass 编译、`load_paths` 支持），再逐步被 hikari 组件替换。
- 构建：`scripts/publish/build.py --build-wasm`（cargo + wasm-bindgen/dioxus-web）→ 需要新写 tairitsu 构建段（cargo wasm32-wasip2 + jco transpile + glue 装配）。

---

## 4. API 迁移映射（Dioxus 0.7 → Tairitsu）

| Dioxus 0.7 | Tairitsu 0.5.26 | 备注 |
| --- | --- | --- |
| `rsx!` 语法 | 同形：`tag { attr: v, "text", children }`、`if/match/for`、Fragment、字符串插值 `{expr}` | 官方迁移指南 |
| `#[component]` + `#[props(default)]` | `#[component]` + `#[default]` / `#[children]` | props 为 builder 结构体 |
| `use_signal` + `.read()/.write()/.set()` | `use_signal` → `ReactiveSignal`，`.read()`/`.write()`/`.set()` 全兼容 | 无 `.peek()`（get 即克隆） |
| `use_effect/use_memo/use_context` | 同名 | |
| `MouseData` | `pub type MouseData = MouseEvent`，含 `client_x/y` | `onmouseover/oncontextmenu` 不在已知名单——可编译但收到 `Box<dyn EventData>` 需手动 downcast |
| `key:` 属性 | **未接通**：rsx 的 `key:` 只是普通属性；keyed LIS diff 引擎存在但要走 `VElement::new(..).key(..)` 手工构造 | 长列表性能场景需注意 |
| `dangerous_inner_html` | 同名 | 内联 lucide SVG 路线可直接保留；注意 boot 后动态创建的 `<svg>` 需要命名空间修复（glue 有 post-boot fixup，动态节点需自行处理/验证） |
| `onmounted` | 无此事件；`use_dom_ref()`/`use_element_ref`（挂载时回填句柄）+ 平台 `get_bounding_client_rect` 等 | |
| web-sys 直连 | **全部经由 WIT 绑定**（`tairitsu_browser:full` 30+ 域）；窗口尺寸 `inner_width/height`、resize observer、matchMedia 都有 Platform trait | 应用代码也能 `use bindings::tairitsu_browser::full::*` 直达 |
| `spawn(async …)` | **无等价物**（见 §5.2） | 最大缺口 |
| CSS：独立 SCSS 文件 + dioxus 注入 | packager SCSS 管线（`[package.metadata.tairitsu.scss]` entry + load_paths，grass+autoprefixer+minify）或 `scss!`/`include_scss!` 宏（哈希类名/`no_hash`） | 15 个 SCSS 可整体走 packager 管线 |
| `svg!` / SafeSvg | `svg!` 编译期内联 + XSS 消毒 → `VElement::safe_svg()` | |
| dioxus-web 挂载 div | `mount_vnode_to_app` 硬编码 `#app`；或手动 `get_element_by_id(0,"main") → WitElement::from_raw → init_runtime → use_component + store_initial_vnode` | 嵌入场景走手动路线 |

---

## 5. 关键风险与缓解

### 5.1 无 web-sys/wasm-bindgen —— 已定论，按 WIT 世界观写代码

浏览器能力 = `tairitsu_browser:full` 的 30+ WIT 域（`tairitsu-browser-worlds` crate 内嵌，构建无需联网/注册表）。超出域的能力做不了。现有代码里直接 web-sys 的点：`web_sys::window().inner_width/inner_height`（shop tooltip 定位、popup 定位）、`js_sys::eval`（admin 的 lucide——game 端已内联化，无碍）。均有 WIT 等价。

### 5.2 无 async spawn —— **POC 第 0 优先级**

现状：game 前端每个写操作都是 `spawn(async move { api.buy_item(..).await })`。
候选方案（POC 中逐个验证，按优先序）：

1. **JS 回调桥**：自定义一个极小的 host→guest 通道（glue 层做 `fetch` + 回调 set 信号）。研究确认 glue 的 `fetch_text` 是"同步 WIT 调用"——同步 HTTP 会卡 UI 线程，不可取；需要验证 glue 是否有异步完成回调形态，或我们自己在 boot 脚本层加一个 `__PM_FETCH__` JS 桥（fetch → Promise → 回调进组件表 → set signal）。
1. **WIT setTimeout 轮询/poll**：把"future"改成状态机 + 定时器驱动的重试轮询（丑，兜底）。
1. **服务端代理成两段式**：提交即返回 + 轮询结果接口（改 PHP API 面不可取，除非万不得已）。

> 若 (1) 走通，API 层从"async fn"改为"发起 + 回调 set 信号"形态，`spawn(async move {…})` 处全部机械改写。

### 5.3 静态嵌入 Discuz 页面 —— 路径已明确，需手写 boot

- 产物：`<pkg>.wasm` + `component-wrapper/`（jco 产物）+ `component-wrapper-loader.js` + `browser-glue/__tairitsu_glue__.js` + `wasi-shim/*`（本地 bundle，避免 esm.sh 依赖）+ `styles.css`。
- 生成 index.html 的根绝对路径（`/component-wrapper-loader.js` 等）不适配 `/source/plugin/pokemon/wasm/` 子路径 → 参照 `scripts/build_cdn_demo.py` 手写 importmap + boot module；Rust 侧手动挂到 `#main`。
- 构建期 glue 漂移：fresh clone 缺 `packages/browser-glue/dist`（未跟踪的生成物）→ `TAIRITSU_RUNTIME_BUNDLE` 或 npm 安装 `@celestia-island/tairitsu-web-glue`。
- 需要 node + `@bytecodealliance/jco`（`npx --yes` 可用）；`rustup target add wasm32-wasip2`。
- 嵌入后与 Discuz 页面 CSS 共存：hikari 组件自带 vue-mirror SCSS（`no_hash` 全局类 `hk-*`），`ThemeProvider` 输出 CSS 变量；与 Discuz 样式冲突面小但需实测。

### 5.4 Hikari 已知缺口（影响游戏 UI 的）

- Tooltip 无翻转/夹紧（视口边缘会溢出）——商店 tooltip 我们已有自研定位算法，可保留自研版本；
- 无 Teleport/焦点陷阱/z 层带管理 —— **所有 fixed 定位元素的祖先不得有 transform/contain**；
- 无进出场过渡驱动（Modal/Drawer/Toast 静态出现）——需要动效就自己用 `hikari-animation` 驱动；
- 图标仅 MDI（`hikari-icons`）——lucide 风格内联 SVG 继续自绘（本次 PR #102 刚做的 Icon 组件体系可平移）；
- 虚拟滚动仅树形——背包长列表若卡再说；
- 右键菜单 `ContextMenuProvider` 是全受控（open/x/y 信号自己管，行内容自己给）——现有 popup 状态机可平移。

### 5.5 版本漂移

两库周级重构。策略：**git rev 精确锁定**（`{ git = "…", rev = "…" }`），升级作为显式小 PR 走 CI。

### 5.6 许可证（SySL 1.0）

分发（zip = 对象代码分发）须：① 携带"包含 AI 生成代码"声明且对最终用户可见（关于页/随附文档）；② 保留作者模型披露原文或链接；③ 自身改动做 AI/人工披露。建议在游戏"关于"页与发布 zip 的 NOTICE 落实。**需要你确认接受该义务。**

---

## 6. 组件覆盖矩阵（游戏 UI → Hikari）

| 游戏 UI | Hikari 组件 | 判定 |
| --- | --- | --- |
| 主题（蓝主/橙次） | `ThemeProvider`（palette 覆盖 / 自定义 `register_theme`） | 直接用 |
| 侧栏训练师面板 | `Sidebar`/`NavItem`/`NavSidebar` | 直接用 |
| 快捷背包 | `CardList`+`ListRow` | 直接用 |
| 商店宫格 | `SelectionGrid` / `Grid`+`Card` | 直接用 |
| 商店 tooltip | `Tooltip`（无翻转） | 保留自研定位版 |
| 右键菜单 | `ContextMenuProvider`（受控）+ `Menu` 行 | 薄封装 |
| 商店分页 | `Pagination` | 直接用 |
| 背包列表 | `CardList`/`Table` | 直接用 |
| 仓库宫格 | `SelectionGrid`+`DraggableGrid` | 直接用 |
| HP 条 | `ProgressBar` 重肤 + `hikari-animation` | 薄封装 |
| 技能按钮（冷却） | `Button`(shortcut/loading)+`ProgressRing` | 薄封装 |
| 战斗日志 | `LogWindow`（本体）+ 自加窗口 chrome | 薄封装 |
| 冒险地图 | `Board`/`NodeCanvas`/`Minimap`/`ZoomToolbar` | 薄封装（玩法自研） |
| Modal/抽屉/Toast/Tabs/徽标/表单/空态 | 全覆盖 | 直接用 |
| 中文 UI | `hikari-i18n` `Language::ChineseSimplified` + 组件串 | 直接用 |
| 自绘游戏图标 | 无（MDI only） | 自研内联 SVG（已有体系平移） |
| 进出场动效 | 镜像未驱动 | 薄封装/接受静态 |

---

## 7. 分阶段迁移计划

### Phase 1 —— POC（硬风险清零）

新建 `rust/game2`（与现有 game 并行共存，互不干扰）：

- Cargo：tairitsu-vdom/hooks/macros/web(wit-bindings, default-features=false) + hikari-components/icons/palette/i18n，**git rev 锁定**；
- 构建段：build.py 新增 `--build-tairitsu`（cargo wasm32-wasip2 → jco → glue/wasi-shim 装配到 `plugin/wasm/`）；
- 页面嵌入：game.inc.php 加并行入口（如 `&ui=v2`）挂 `#main`；
- 验证清单（每项都要绿灯）：

  1. 挂载 + hikari `ThemeProvider` + Button/Toast 渲染；
  1. **async 桥**：一次真实 API 往返（登录态下拉 `get::user_info` 类只读接口）；
  1. 信号驱动列表渲染 + rsx `if/for`；
  1. scss 管线出 `styles.css` 且与 Discuz 共存不互污；
  1. 内联 SVG 图标渲染正常（命名空间 fixup 验证）。

- **验收门**：POC 全绿才进入 Phase 2；async 若无解，回全体检讨（带 §5.2 的方案 2/3 或暂缓重构）。

### Phase 2 —— 基础设施层

全局状态（UI store / toast / popup）、API client（回调形态重写）、Icon 组件平移、路由（dioxus Routable → tairitsu router 或自管 signal）、主题变量桥接（`$color-*` → CSS 变量）。

### Phase 3 —— 页面逐个迁移（每页一个 PR）

顺序：**shop（本次痛点、最小闭环）→ welcome/home → inventory → `pokemon_center` → `pokemon_storage` → adventure → `my_pokemon`（最大）→ battle（最复杂，含子组件目录）**。
每页验收：功能等价（对照现有 e2e/浏览器回归）、视觉走查、与旧版并行开关可回退（`&ui=v2` 参数或灰度开关）。

### Phase 4 —— 收尾

删 dioxus/game 旧栈、build.py 移除旧构建段、样式去重、（可选）admin 端同路线评估。
每阶段遵循仓库 AGENTS.md：feat/<name> 分支、gitmoji、3 轮验证、本地门禁、squash PR。

---

## 8. 待确认决策点

1. **POC 先行，OK？**（Phase 1 全绿后再大规模动页面）
1. **范围**：先 game；admin 留 Dioxus，后续再议 —— 是否同意？
1. **SySL 披露义务**：接受并落实（关于页 + zip NOTICE）——是否 OK？
1. **依赖锁定**：tairitsu/hikari 以 git rev 锁定，升级走独立 PR —— 是否 OK？

---

## 9. Phase 1 POC 实施记录（2026-11-04，分支 feat/tairitsu-poc）

### 已验证通过

| 清单项 | 结果 |
| --- | --- |
| wasm32-wasip2 组件构建 + jco 转译 + 静态装配 | ✅ scripts/publish/build_tairitsu_poc.py |
| 嵌入 Discuz 页面（Caddy 白名单加 wasm） | ✅ /source/plugin/pokemon/wasm/poc.html |
| hikari ThemeProvider/Button 渲染（品牌色覆盖） | ✅ |
| 信号 → 重渲染 → diff → patch → DOM 全链路 | ✅（最小计数器 + 文本 span 更新） |
| fetch 回调桥（fetchPromise → promiseCallbacks → set 信号） | ✅ |

### 已定位的问题（阻塞列表类更新）

1. **上游 diff/apply 语义缺口**：列表追加场景 diff 产出
   `UpdateChild{index:N, [InsertChild{index:N}]}`（N == 旧子节点数，越界），
   apply 的 `get_child_at` 对越界索引返回 None 后**静默跳过**整段嵌套 patch，
   DOM 无任何变化（文本更新不受影响）。已在干净构建中用 `MutationObserver` +
   全链路探针复现。需上游修复或本地 workaround（见下）。
1. **npm glue(0.5.4) 与 0.5.26 组件的命名错位**：glue 回连
   on_animation_frame/on_timeout/on_promise_resolve（snake/旧名），组件导出
   实为 onFrame/onTimeout/onPromiseResolved（kebab→camel 新约定）。
   POC 已在装配层做别名代理修正（poc.html 内 CALLBACK_ALIASES）。
1. **glue 缺口补齐**：node.`getChildNodes`、node-list 接口整体、
   platform-helpers.`fetchPromise`（签名失配：传 Response 而非 String）
   均为装配层手写补齐（build_tairitsu_poc.py shims 段）。

### 关键实现要点（迁移时必须遵守）

- **状态模式**：tairitsu 的 `use_signal` 每次渲染创建新信号（受控组件设计）。
  持久状态必须：注册组件拿 id → `with_component(id, || 创建状态)` →
  `update_render_function(id, 闭包)` 共享同一组信号 → 经 props 传入组件。
  渲染闭包外创建的信号其 `mark_dirty` 会落到兜底空组件（静默失效）。
- **rsx 文本**：仅支持 `"{ident}"` 整串占位符简写；混合文本（`"前缀 {x}"`）
  不插值，需在组件体内 format! 后再以整串占位符渲染。
- **后台标签页 rAF 不触发**：自动化测试需以 setTimeout 模拟帧驱动；
  前台真实使用不受影响。
- **调试**：tracing 在 wasm 无订阅者，`apply_patches` 等失败完全静默；
  需要 eprintln 探针（stderr → console.error）。git rev 锁定时 checkout
  内改动会被 cargo 还原，调试需临时切 path 依赖。

### 追加发现（PR #117 验证过程中确认的上游缺陷）

1. **调度非确定性**：`ReactiveSignal`::set → `mark_dirty` → schedule 回调在部分
   页面加载中不触发（stderr 探针证实 set 完成但 schedule 未执行），疑似
   flush_render/rt.scheduled 状态机问题；同构建不同加载表现不一致。
1. **嵌套 `InsertChild` 丢失**：即使 flush+apply 携带完整 patch
   （span UpdateText 落地 ✓），ul 的 `InsertChild`{2, li} 不产生 DOM 变更
   （原生 createElement/appendChild 包装计数为 0）。疑似 apply 递归下降
   对 Fragment/深层子树索引解析仍有缺口。
以上两项需在上游用 browser e2e（scripts/browser_e2e.py + shirabe）建立
「挂载→点击→断言 DOM」回归用例后修复，消费侧无法绕过。

补充判定（后台自动化标签的 rAF 节流会造成冻结假象）：前台可见标签页 +
原生 rAF 下，span 的 `DynamicText` effect 更新实时生效；列表追加在根元素
修正 + glue 修复齐备后亦曾观测到成功（`MutationObserver` 记录 +1 li）。
结论：页面在用户真实前台会话中可用；后台冻结问题建议上游给 flush 加
setTimeout 兜底调度（game2 的 schedule 回调已改为 timer 驱动作验证）。

### 下一步（Phase 1 收尾选项）

A. 向上游反馈 diff/apply 缺口（附复现），期间游戏列表用「整棵重挂载」
workaround（`set_text_content`(app,'') + `mount_vnode_to_app` 全量重渲染，
游戏规模可接受）。
B. 【已执行】向 tairitsu 提交修复 PR：
celestia-island/tairitsu#116（fix/init-runtime-rendered-root 分支）。
根因实为 `init_runtime` 根元素接线错误：patch 相对「组件 vnode 根」计算，
文档/示例/模板却传挂载父级 #app，顶层索引全部错位一层（首条撞巧命中、
其余静默丢弃）。修复 = `mount_vnode_to_app` 返回渲染后的根元素，
示例/模板/迁移文档统一改为以该根调用 `init_runtime`。
合入后插件侧的「列表更新失效」即随之消失，届时重验 POC 清单即可。
C. 暂缓列表类页面，先迁无列表页面（welcome/home）验证范式后随上游修复推进。

---

## 10. Phase 2：列表不增长的真正根因与上游修复

Phase 1 记录的「列表追加 patch 被吞」有一个更深的原因，不是 `init_runtime` 的
根元素接线，而是 **Fragment 的 vnode 形状与 DOM 形状不一致**：

- `rsx!` 把 `for` / `if` 的产物包成 `VNode::Fragment(...)`，作为元素的
  **一个** child 存进 `VElement::children`；
- 渲染器（`render_vnode`）、HTML 序列化（`write_html`）都把 Fragment 当透明
  容器，把成员直接 append 到父元素；
- diff 按 `VElement::children` 的下标算 patch，apply 却按 **DOM** 的下标去取
  节点。

于是只要出现一个 Fragment，它之后的所有下标都错位一格，patch 落到错误节点，
或取到 `None` 被静默丢弃。这正是「列表点几下不动」的根因，也解释了为什么
整树重挂载能绕过它（重挂载不经过 patch 下标）。

已在 `celestia-island/tairitsu#119` 修复（`VElement::child/children` 递归
展平 Fragment），同一 PR 还修了三个会让「一次点击永久失灵」的调度缺陷：

1. **丢一帧 = 永久冻结**：`scheduled` 只在 `flush_render` 里复位，帧一旦没
   送达（后台标签页节流、animation callback id 丢失、宿主中途换调度器），
   之后每次 `mark_dirty` 都在 `AlreadyScheduled` 提前返回，更新被静默丢弃。
   现在 booking 带请求时间，超过 `FRAME_DEADLINE`（32ms）就当丢失并直接
   flush，损失上界是一帧而不是整个会话。
1. **依赖列表无上限增长**：`track_signal` / `subscribe_component` 每次渲染
   都 push 一次组件 id，而 `notify_signal` 会遍历它——一次写入会触发
   O(已渲染次数) 次冗余渲染。两处现已去重。
1. **`flush_render` 只渲染一轮**：渲染期间被标脏的组件留在队列里，
   `scheduled` 已清空、无人再调度它们。现在循环排空队列。

### 10.1 迁移期采用的调度策略

插件侧（`rust/game2/src/lib.rs`）当前用**同步 flush**作为 schedule callback，
等价于 Dioxus 的同步重渲染。原因：上面 1 的根因在消费侧无法绕过，而
rAF 与 `TimerOps::set_timeout` 两条异步路径在本机实测都观察不到回调到达
（`onFrame` / `onTimeout` 均未被调用），只有 `FRAME_DEADLINE` 兜底能让更新
生效——表现为「点几下不动，过一会儿一次性全冒出来」。

同步 flush 行为确定，游戏单屏元素量（20–50 个瓦片）下开销可接受。
上游 #119 合入后应改回异步批处理，并补一条「点击 → 断言 DOM」的浏览器回归。

### 10.1.2 「三条投递链路全哑」的最终根因与全链路打通

§10.1.1 记录的 rAF / setTimeout / promise 三条回调链路「全部不达」，根因
**不是** wasm 重入限制，而是两层叠加：

1. **旧版 glue 的浏览器缓存**。shim→glue 的相对导入（`../glue/platform/index.js`）
   没带版本参数，浏览器一直复用 npm tarball 0.5.4 的旧 glue——它回连的是
   `snake_case` 旧回调名（`on_timeout` / `on_animation_frame` /
   `on_promise_resolve`），经 `?.` 可选链**全部静默无操作**。三条链路同时哑、
   且不报任何错，正是这个特性。构建脚本已给 shim→glue 导入与 wasi
   importmap 全部加 `?v=<构建戳>`，glue-core 单独用自己的 mtime 打戳。
1. **apply 路径残留的 eprintln 探针**（上游 #116 带进 master 的调试代码，
   #120/#119 移除）。wasm 的 stderr 是 wasi:cli 的 `OutputStream` **资源**，
   绑定在首次解析它的线程上；从 onFrame 的回调线程写 stderr 直接抛
   "Not a valid `OutputStream` resource"，把 `InsertChild` 的 apply 中途打断——
   而 Phase 3 已把新 vnode 存进 `component_vnodes`，后续 diff 全部视为无变化，
   UI 永久冻结且无任何报错。这也解释了 §10.1 时代「点几下不动、过一会儿
   一次性冒出来」：只有 FRAME_DEADLINE 兜底在 32ms 后把积压刷出。

另有两处独立缺陷一并修复（均在 tairitsu#119）：

- **重入 flush 双借用**：apply 回调内部的 `mark_dirty` 兜底路径会再次进入
  `flush_render`，嵌套 drain 重入 `render_component` 时撞上外层 apply 回调的
  RefCell 借用（"RefCell already borrowed"），unwind 后存储 vnode 已被污染。
  现在 flush 带重入守卫（RAII），嵌套调用让位给外层排空循环。
- **监听器每渲染叠一个**：`UpdateEvent` 补丁是 remove+add，remove 半路被吞时
  add 仍执行，DOM 上叠出 N 个监听（实测一个按钮 7 个 click），第 N 次点击
  触发 N 次 handler。上游 `add_event_listener` 现在先撤同 (element, event)
  的旧条目；消费侧 glue-core 的 `__listenerHandles` 也改为唯一表 + DOM 级
  驱逐（插入新条目时 detach 旧 DOM 闭包），双保险。
- **句柄幂等**（glue-core）：`__storeElement/__storeNode` 加 WeakMap 反查，
  同一 DOM 节点永远解析回同一句柄——否则 wasm 侧「元素身份」每次都变，
  监听去重全部失配。

**验证（真实浏览器 + Discuz 页面 + 异步 rAF 调度）**：连续 5 次点击每次
恰好 +1 行（2→3→4→5→6→7，增量 patch，无整树重挂载）；一次点击恰好一次
请求；fetch 异步往返打通（状态文本更新为「OK（163 字节）」）；rAF 帧投递
7/7；信号值与 DOM 行数一致无漂移。§10.1 的同步 flush 绕行已移除，恢复
异步批处理调度。

panic 上报注意：wasm 的 eprintln 在 jco 隐式线程里不可用（stderr 资源跨线程
无效，panic hook 里的 eprintln 自身会崩并把真 panic 吞掉）。game2 的 panic
hook 先写 `#app[data-panic]` 再尝试 stderr，任何 panic 都能在 DOM 上读到。

### 10.1.3 商店页移植与 jco 任务/锁机制的边界

商店页（shop.rs，首个真实页面）移植完成后，交互主循环在**带数据的树**上
暴露出 jco（componentize-js 运行时）任务机制的更深边界，与 POC（纯内存
列表）表现不同：

**已确认的事实（全部带 DOM 探针证据）**：

1. promise 回调线程里发起的**异步导入**（`request-animation-frame` 等）
   会被 jco 排队而非执行；一旦锁账本损坏（日志可见
   `exclusiveRelease ignoring foreign release`），排队操作永不落地——
   表现为 rAF 预订「完成」但 `window.requestAnimationFrame` 从未被调用。
1. promise 回调线程里直接 `flush_render()` 会在渲染路径的某次接口调用上
   **永久挂起**（排空标志卡 true，后续所有 flush 被重入守卫推迟）。
1. 同步 DOM 写入（`set-attribute`）在任何隐式线程都可靠。
1. 事件任务（DOM 事件处理器）上下文渲染**空树**（loading 态）完整可行。

**当前采用的调度设计（双通道）**：

- 事件/挂载线程 → 经典 rAF 预订（POC 验证过的路径）。
- promise 线程回调 → `Signal::inner().set()`（纯内存，不触发 `mark_dirty`
  的调度路径）+ `mark_dirty_deferred`（入队不调度）+ 写
  `#app[data-flush-pending]`（同步导入）；boot.js 的 `MutationObserver`
  看到后向 #app 派发 `pm-flush` 自定义事件，lib.rs 注册的监听器在事件
  任务里执行 `flush_render()`。

**剩余卡点（下一会话从这里开始）**：pm-flush 事件正常送达（on-generic-event
有完整的 enter/Return），但带数据（8 个瓦片）的重渲染仍未落地——dirty 在
队列里、监听器命中、事件返回，DOM 不变。怀疑点按优先级：

1. 渲染路径中某个特定接口调用在事件任务上仍被排队（用 JCO_DEBUG 对比
   挂载期 flush（成功）与 pm-flush flush（失败）的日志行差集可定位）；
1. `exclusiveRelease ignoring foreign release` 的锁账本损坏来源——检查
   jco wrapper 的 `exclusiveAcquire/Release` 配对与 promise 任务的
   task id 归属；
1. 规避方案：把整个渲染搬到 JS 侧不可行；可尝试 componentize-js 新版本
   或 `tairitsu-web` 增加「整树重挂载」降级 API（POC 时代验证过
   `mount_vnode_to_app` 在挂载任务上对任意规模树都可靠）。

上游配套修复（本轮，tairitsu#119 分支）：

- `mark_dirty` 的过期检测从 `Instant::now()`（wasi:clocks 同步导入，
  在 promise 线程会陷阱致死）改为**标记计数**（OVERDUE_MARKS=8，纯内存）；
- `flush_render` 增加 DEBUG_FLUSHES/DEBUG_DEFERRED_FLUSHES 原子计数与
  `debug_flush_counts()`，配合 `debug_state()` 把「调度未到/排空挂起/
  队列孤儿」三种冻结形态分开。

### 10.1.3 glue `getParentElement` 补丁的退役复查点

`scripts/publish/build_tairitsu_poc.py` 里的 `patch_glue()` 修的是 vendored
glue 的一个缺陷：`getParentElement` 用「元素对象」当 key 去查
`__elementHandles`——那张表的键是 bigint 句柄，元素当 key 永远查不到，
parent 链第一跳就断。事件委托全靠向上找祖先属性，所以这个缺陷会让
所有 `data-pm-*` 委托失效、点任何按钮都没反应。

本地修法：改走 glue-core 维护的 `__nodeIdentity`（WeakMap 元素 → 句柄）。
上游修法在 `celestia-island/tairitsu#124`，等价但用的是 `__storeNode`——
两者都是「元素 → 句柄」反查，只是辅助函数不同。**因此上游版落地后必须
删掉本地补丁，不能并存**（并存会让同一处代码被改两次，第二次替换不再命中，
且阅读时容易误判实际生效的是哪一版）。

**复查步骤**（三步都满足才可退役）：

1. `gh pr view 124 --repo celestia-island/tairitsu --json state,mergedAt`
   → 期望 `state=MERGED` 且 `mergedAt` 非空；
1. `gh release list --repo celestia-island/tairitsu --limit 3`
   → 期望出现晚于合并时间的新 release；
1. 升级 vendor 后 `grep '__elementHandles.get(t)' plugin/wasm/glue/dom/index.js`
   → 期望不再命中（说明上游实现已就位）。

退役动作：删除 `patch_glue()` 及其两处调用
（`build_tairitsu_poc.py` 主流程、`build_tairitsu_admin.py`），重建产物，
然后重跑八路由后台回归 + `scripts/verify_game2.mjs`——事件委托全链路都
依赖 parent 链，回归必须覆盖到点击行为，不能只看页面能渲染。

**复查记录**：

| 日期 | PR 状态 | mergedAt | 最新 release | 结论 |
| --- | --- | --- | --- | --- |
| 2026-11-07 | OPEN | null | v0.5.26（2026-11-03） | 受上游阻塞，补丁保留 |
| 2026-11-07（同日晚些） | MERGED（squash `84ca3f7`） | 2026-11-07 | 未发版 | **补丁已退役**（见下） |

**退役执行记录（2026-11-07）**：PR 原分支基于 #123 之前的 master，直接
合并会把 #123 的 workflow 触发策略收缩整个拖回去（`mergeStateStatus` 只保证
文本无冲突）。因此先用 worktree 把 PR 的代码部分（glue-dom.ts + 测试）
rebase 到当前 master——顺带给测试脚本加了 `--experimental-strip-types`，
让 `npm run test` 在 Node 22 也能直接跑（14/14 过）——强推后 squash 合入
（`84ca3f7`）。随后从合并后的 master 构建 glue dist（33/33 域）、
走 `vendor_copy` 完整刷新 vendor，确认
`plugin/wasm/glue/dom/index.js` 的 `getParentElement` 已走 `__storeNode`
且 `__elementHandles.get(t)` 不再命中，删除 `patch_glue()` 及两处调用并
重建产物。八路由后台回归与 `verify_game2.mjs`（71 通过 / 0 失败 / 1 跳过）
在新 glue 上全绿。

### 10.1.4 diff/patch 通道的工程化尝试与三重阻断（2026-11-07）

整树重挂是当前架构的最大性能税（最坏 1126 行弹窗开关 776-843ms）。本轮尝试切到
框架原生响应式管线（signal.set → `notify_signal` → `mark_dirty` → `flush_render` →
diff → `apply_patches`），接线全部正确（初始渲染在组件上下文内注册依赖、
`apply_patches` 挂到 vnode 根元素、schedule 回调与 pm-flush 桥就位），实测被 jco
wrapper 层三重阻断：

1. **rAF→wasm 不存在**：wrapper（jco 转译产物）未导出
   `onAnimationFrame`（`onTimeout`/`onPromiseResolve`/`onGenericEvent`/
   `onMouseEvent` 都有，唯独缺它）——`set_schedule_callback` 的 rAF 路径
   整条死路，这是 §10.1.1「三条投递链路全哑」的精确根因。
1. **promise 任务上 flush 卡死**：fetch 回调（promise 任务）里执行
   `flush_render` 后 `FLUSHING` 守卫永不复位（`debug_state()` 实测
   `true|true|1|1`），之后所有 flush 被静默跳过——即 §10.1.2 遗留清单
   「渲染路径中某个特定接口调用在事件任务上仍被排队」的可复现形态。
1. **事件任务重入一次后失活**：观察器→pm-flush→事件任务 flush 的第一
   次投递成功（render+apply 各 1 次），之后 `MutationObserver` 与 pm-flush
   监听器双双失活（JS 侧手动 `setAttribute` / `dispatchEvent` 均不再触发
   wasm 回调），wasm 实例疑似在首次重入中被毒化。

工作副本已回退到整树重挂（回归全绿）。**解锁 diff 路径需要上游动作**：
jco wrapper 补 `onAnimationFrame` 导出、修 promise 任务的渲染重入、或提供
显式的「帧调度导出」。这是 tairitsu 作为正式工程化框架（对标 Vue 生态）
的关键缺口——通用接口问题（wasm component）已解决，任务调度/回调投递
的可靠性是下一道门槛。

### 10.1.5 §10.1.4 勘误与 diff/patch 管线落地（2026-11-08）

**勘误**：§10.1.4 的「三重阻断」结论部分错误。复核 wrapper（jco 转译产物）
与 glue 后：

1. 「wrapper 未导出 `onAnimationFrame`」——**grep 错名**。WIT 的导出名是
   `on-frame`，jco 转译为 `onFrame`（实测 wrapper 内 11 处），glue 派发
   `exp.onFrame`，整条 rAF→wasm 链路结构完整且实测可达（boot.js 的
   `MessageChannel` 帧驱动 + `window.__tairitsuFrames` 计数器可观测）。
1. 「promise 任务上 flush 卡死」——真实现象、错误归因。卡死的
   `debug_state()=true|true|1|1` 是**补丁应用阶段 wasm trap** 的结果：
   首个交互补丁在 text 节点槽位上执行了元素专有 DOM 调用（见下），
   trap 不走 Rust 解栈（`FlushGuard::drop` 不执行），守卫永久卡住。
   promise 任务本身没有限制。
1. 「实例毒化」——机制确认：jco wrapper 的每个导出入口先
   `throwIfTrapped()`，wasm 调用内的任何 JS 异常都会 `markTrapped` 永久
   毒化实例（boot.js 帧驱动的 try/catch 恰好拦在 wrapper 之外时才幸免）。

**真实根因（全部在 tairitsu 上游，PR celestia-island/tairitsu#126 已合入）**：

- **`ReplaceNode` 是「原位重建内容」而非「替换节点」**：槽位换了节点种类后
  仍保留旧元素身份（stale `<table>`/modal overlay），后续所有按索引寻址
  的补丁逐批错位，DOM 与 diff 基线永久失同步。修复：按新 vnode 种类建
  新节点 + `replaceChild` 真替换。
- **元素专有操作落在 text 槽位上直接 trap**：glue 的 `setAttribute` 在
  text 节点上抛 TypeError → jco 下是 wasm trap。修复：用
  `node.get-node-type` 判别，非元素槽位 warn+skip。
- **同批 `RemoveChild` 必须降序执行**：位置 diff 的全部索引基于旧子表，
  先执行的删除会把后续索引顶偏（实测 `rm4(f,n=6)` 后 `rm5(found=false,
  n=5)`，overlay 幸存）。修复：非删除操作按原序先跑（数量中性、旧帧
  索引保持有效），删除操作按索引降序后跑。**关键在嵌套 `UpdateChild` 的
  子补丁列表同样要走这套纪律**——最初的修复只覆盖根层批次，弹窗关闭
  依然挂，事件序列（rmh 日志）揪出了递归层的朴素 for 循环。
- **npm glue 分发缺 node 三操作**：`getNodeType`/`insertBefore`/
  `replaceChild` 在运行时 glue 源里有、npm 分发源里没有——wrapper
  加载即报 "does not provide an export named '`getNodeType`'"。

**附带发现（jco 生态坑，下游规避即可）**：帧任务（隐式线程）里 wasi
stderr 的 `OutputStream` 资源句柄无效——渲染/补丁路径上任何
`eprintln!`/panic-hook 落 stderr 都会 trap（"Not a valid
`OutputStream` resource"）。诊断输出必须走 DOM 属性（本仓库的
`data-dbg-*` 仪表即为此设计）。

**落地架构（两端均已切换，rev 锁定 7f2f6ef）**：

- 状态变更 → `request_remount()`（名字保留，语义=`mark_dirty`）→ rAF
  调度（`init_runtime` 注册 + boot.js `MessageChannel` 帧驱动）→
  `flush_render` → `diff(old,new)` → `apply_patches`。旧的
  data-flush-pending 属性 → `MutationObserver` → pm-flush → 整树重挂
  桥退役。
- **admin2：纯增量管线**。八路由 + 六编辑器套件（弹窗开闭往返、发放
  向导、下钻实例管理、野怪管理、六实体删除）全部实测通过；最坏场景
  性能提升 15–35×（1126 行弹窗开/关 776/843ms → 51/24ms；全量加载
  10.7s → 3.76s；千行加载更多 873–934ms → 440–459ms）。
- **game2：增量 + 结构性批次整树替换兜底**。深层嵌套 `UpdateChild` 的
  索引错位类缺口尚未根除（背包搜索实测复现：状态 1 项、DOM 残留 3 卡，
  服务端响应无辜），含 Insert/Remove/Replace/Create 的批次直接整树
  替换（游戏单屏 20–50 塔片，替换 ≈21–24ms 与旧重挂持平），换来
  「DOM 与基线永远同源」的硬保证；纯属性/文本批次（战斗回合 19–21ms）
  保持增量。玩家端 70 断言全绿、战斗回合/逃脱/结算链路实测通过。
- 管线仪表：#app 上的 `data-dbg-*` 属性（req/sched/frame/patch/
  patch-n/state-after/plog，game2 另有 [S] 标记），验收脚本与现场
  诊断共用。

**已知边界（上游后续）**：diff 基线是 stored vnode、apply 目标是活 DOM，
二者没有对账机制——错位一次即永久漂移（admin 的流程全对齐所以纯增量
安全；game2 兜底绕开）。根治需要基线/DOM 一致性校验或 reconcile 通道。

### 10.1.6 wasm component 能力探针：每个平台能力真实跑通（2026-11-08）

目标「给 tairitsu 的每个 wasm component 能力都真正可以跑起来」的落地：
新增第三个组件 **capprobe**（`rust/capprobe/`，入口
`plugin.php?id=pokemon:game&index=capprobe`，构建
`scripts/publish/build_tairitsu_cap.py`），在真实浏览器里顺序执行
48 项能力测试（DOM/布局/定时器/事件/网络/剪贴板/observer/媒体查询/
滚动/导航/canvas/IDB/文件/音频/视频/地理/全屏/batch/ws/misc），
每项输出 Pass / Fail / Skip（Skip 必须带环境或 API 面理由）。

**探针揪出并修复的上游缺陷（PR celestia-island/tairitsu#127 已合入，
本仓库 rev 锁定 `3e4c17d`）**：

1. **回调派发的 RefCell 锁纪律**：Rust 2021 的 if-let 条件临时值存活
   到块尾，`with(|m| { if let Some(cb) = m.borrow_mut().remove(..) { cb() } })`
   的守卫跨用户回调持有——回调里再注册 timer/interval/idb/ws 必撞
   「already borrowed」，jco 下 panic 即 wasm trap（守卫卡死 +
   `markTrapped` 毒化实例）。全部派发器改为 take-then-run（FnOnce）/
   take-run-put-back（FnMut）：timer/interval/idb/ws×4/observer×2/
   mql/scroll/window-resize/video/geo×2/file-reader×2。
1. **npm 分发 glue 缺整块能力**：setInterval/clearInterval（`set_interval`
   一调就 trap）、`connectWebSocket`（web-socket-callbacks 派发）、
   canvas 2D 三件套、element closest/getClientWidth/getInnerHtml/
   `requestFullscreen`（WIT 返回 u64，glue 必须返回数字）、document
   elementFromPoint/execCommand、node `getParentNode`、window
   matchMedia/getScrollY、media-query-list 接口组。
1. **wire 级修正**：`onPromiseRejected` 必须带 error 字符串（缺参被 jco
   拒，整个拒绝派发静默死在 JS 侧）；idbOpen 走 `onIdbRequestSuccess`
   回库句柄字符串（组件无 on-idb-open 导出）+ 升级兜底建 kv 店
   （IdbOps 无建店 API 面）；idbGet 结果 String 化；`MutationObserver`
   entries 必须是 WIT record（句柄数组会被记录校验拒掉）；
   history pushState/replaceState 单参形态兼容。

**最终结果：40 Pass / 0 Fail / 8 Skip**（每个 Skip 带理由：headless
剪贴板/地理权限、无视频源、无 input.files→blob 句柄获取途径）。
修复前：33/10/5 且两处 trap。

**后续补齐（2026-11-08 第二批）**：

- **rAF 帧驱动真 cancel**：boot 模板的 `MessageChannel` 驱动从
  「pending 数组 + cancel no-op」升级为「单调 id + 按 id 置空」，
  `TimerOps::cancel_animation_frame` 真正生效，探针
  timer/cancelAnimationFrame 由 Skip 转 Pass（40/0/8）。
- **reconcile 守卫（上游 celestia-island/tairitsu#128 已合入，本仓库
  rev 锁定 `49e4d0c`）**：§10.1.5 记录的「diff 基线是 stored vnode、
  apply 目标是活 DOM、无对账机制」边界自此关闭——每批补丁落地后，
  runtime 把（组件, 期望根子数, 新 vnode）交给 web 层守卫；守卫实测
  DOM 根子数，不一致即 warn + 原位重建（保留根元素身份，嵌入方的
  patch 锚点不失效）。O(1) 开销。实测：正常增量批次零误触（补丁
  1→4→5 全程增量），人为删除根子节点制造的漂移在下一帧被发现并
  修复（子数回到期望、页面功能完好）。三组件在 `49e4d0c` 复验：
  探针 40/0/8、admin2 八路由 ALL DONE、game2 背包搜索精确、
  战斗启动/回合有服务端行级证据（battle 14 fled / 15 victory /
  16 defeat——bturn 脚本超时是战斗 RNG（弱宠战败自动结束），非管线
  回归）。

**Firefox 抽测（尝试记录）**：本机装有 Firefox，但其 CDP 端点已在上游
移除（--remote-debugging-port 不监听）、--screenshot 模式被站点自签
证书页挡住（headless 无证书豁免开关）——无法无人值守抽测，留待手动
或 geckodriver 方案。Chromium 系（Edge）为已验证环境。

### 10.2 双站点并行（行为对照）

入口按 `ui` 参数分流，两套前端共用同一 Discuz 外壳与 API：

| 入口 | 实现 | 状态 |
| --- | --- | --- |
| `plugin.php?id=pokemon:game` | `game.inc.php`（Dioxus，`plugin/wasm/`） | 存量，完整 |
| `plugin.php?id=pokemon:game&ui=v2` | `game_v2.inc.php`（tairitsu，`plugin/wasm/`） | 迁移中，POC 骨架 |

两个页面顶部各有「界面版本」切换条，便于逐页对照。

### 10.3 构建与本地开发

- 构建：`python scripts/publish/build_tairitsu_poc.py`
  （`--skip-build` 复用 wasm，`--skip-vendor` 复用已装配的 glue/wasi）。
  产物写入 `plugin/wasm/`：`boot.js`（页面启动脚本，绝对 URL + importmap +
  `MessageChannel` 帧驱动）、`manifest.json`（构建 id 与入口）、`poc.html`
  （独立验证页）。
- `game2` 已从根 workspace 的 `members` 中 `exclude`：它依赖整个
  tairitsu/hikari 组件库、只能在 `wasm32-wasip2` 下产出，并入会让
  `cargo clippy --workspace` 与 CI 的 rust 门禁背上无关成本。它的门禁就是
  上面那条构建脚本。
- 依赖用 git rev 锁定，CI 可复现；本地迭代在
  `rust/game2/.cargo/config.toml`（**不提交**，见 `.gitignore`）里用
  `[patch]` 指向 `../../celestia` 下的工作副本。
- `docker/entrypoint.sh` 每次启动都把 `/plugin` 同步进容器（`cp -R`，不用
  `cp -a`——后者保留源时间戳会跳过目标里更新的文件，构建产物改了不生效）。

## 11. 对等收口：三组件对齐 0.6 线、glue 缺陷与 Dioxus 用例尺（2026-12-04）

目标从「功能面全量对等、逐链路实测」（§10）升级为「**用 Dioxus 版自己的回归用例当验收尺**」：
`scripts/browser` 的五套 Playwright 用例（battle 13 / storage 3 / player 25 /
admin 13 / effects 6）编码了 Dioxus 前端的 DOM 钩子与全部边界行为（丢失响应
的同 request id 重试、revision 冲突、另开页签结束战斗、库存超时释放忙态……），
此前只在 Dioxus 包上跑。

### 11.1 环境与版本对齐

- 本地 `.cargo/config.toml` 的 [patch] 指向已不存在的 `../../../../celestia`
  检出（仓库被挪进了子目录），cargo 直接拒绝加载 manifest。三份配置停用
  （`config.toml.off`，均 gitignored），按已提交 manifest 构建；上游检出在
  `D:\源代码\工程项目\celestia\{tairitsu,hikari}`，需要时再改 patch 路径。
- admin2 / capprobe 还锁在 0.6.0 之前的 git rev `e070a409`（#173），game2 已在
  crates.io 0.6.0——共用一份 glue 的三个组件骑在两条 tairitsu 线上。三组件统一
  为 `^`0.6`（lockfile 钉 0.6.0），admin2 的 hikari 跟到 game2 的 `25fd33c3`
  （0.6.4）。三份 lockfile 重新生成。
- dev stack：podman machine（WSL）下 `podman restart tsdm-app` 两次把 FrankenPHP
  卡在 TLS 握手（容器内 80 应答、443 不应答），`down` + `up` 重建可靠；登录
  验证码由 X5 的 `secqaa.statuses` 控制（`seccodestatus=0` 不够），去掉
  `login` 项并 `updatecache('setting')` 后 `verify_game2.mjs` 才能登录。
  admin 密码被改成 `admin`，按 README 恢复为 `admin123`。

### 11.2 npm glue 的回调形状缺陷（上游 PR celestia-island/tairitsu#185）

capprobe 在 0.6.0 三组件上重跑：41 pass / 0 fail / 8 skip，但页面有两条未捕获
异常：`onResize → toUint64(undefined)`、`onPositionError → requireString(undefined)`。
根因在 tairitsu **npm 分发的 glue**（`packages/npm/celestia-tairitsu-web-glue`
，源码 `src/glue-platform.ts`）：它没有跟上 runtime glue（#127）的形状修正，
resize 回调仍传 `u64` 条目句柄数组（WIT 要 `list<resize-entry>` record），
地理定位回调仍传散落的 `latitude, longitude` / `code, message`（WIT 要
`geo-position` / `geo-position-error` record）。jco wrapper 逐字段转换 record，
于是首次回调就在 wasm 边界抛 TypeError——组件永远收不到回调，页面吃到未捕获
错误；`ResizeObserver` 与地理定位两项探针因此一直停在 Skip。

构建期的对账（`verify_imports` / `verify_glue_exports`）只核对**函数名**，
核对不出参数形状，所以 vendored glue 与组件不同源时静默漏过。处置：

- 上游修复（#185）：`createResizeObserver` 按 WIT 组 record（`target` 走
  `__storeElement`，与 `get-target` 同一张表）并像 runtime glue 一样 try/catch
  包住 guest 调用；`getCurrentPosition` 传完整 record。附 5 个测试（对旧源码
  0 pass / 5 fail，变异检查成立），包内 36/36。
- 本仓库：从修复分支重建 dist 重新 vendor；`vendor_copy()` 新增
  `glue/SOURCE.txt` 记录 glue 来源 rev / 包版本（漂移一眼可见）。
- 结果：capprobe **43 pass / 0 fail / 6 skip**，`ResizeObserver` 与地理定位两项由
  Skip 转 Pass，页面零未捕获异常。

### 11.3 构建脚本：共享资产加锁

三份构建脚本各自只转译自己的组件，但都会重写 `plugin/wasm` 的共享资产
（shims/、glue-core.js、boot.js、manifest.json，vendor 模式下还有 glue/ 与
wasi/）。两条 lane 并行构建时，正在读 wasm 的浏览器会话可能拿到半写的 shim。
`shared_assets_lock()` 用 OS 文件锁（Windows `msvcrt.locking` / POSIX
`fcntl.flock`，锁文件在 `target/`）串行化这一段——进程被杀时锁由内核释放，
不会留下僵尸锁。cargo 与 jco 阶段各写各的，不入锁。

### 11.4 用例换包：`scripts/browser/bundle.cjs`

`GAME_WASM_DIRECTORY` / `ADMIN_WASM_DIRECTORY` 指向含 `boot.js` /
`admin-boot.js` 的目录即切到 tairitsu 包：页面壳复刻 `game_v2.inc.php` /
`admin_v2.inc.php`（样式表顺序、`#main > #app[data-booting]`、formhash
fetch 包装、`__tairitsuBoot()`），静态服务同时挂 `wasm/`（共享的 game.css）与
`wasm/` 两个根，`waitForApp` 等 `#app:not([data-booting])` 并把 boot 失败
（`data-boot-failed` / `data-panic`）抛成可读错误。`npm run test:tairitsu`
五套连跑。Dioxus 侧输出与改造前字节一致，`npm test` 改造前后均 60 PASS。

首轮读数（2026-12-04，两遍枚举一致，无时序抖动）：battle 0/13、storage 0/3、
player 11/25、admin 0/13、effects 1/6。全部用例两套包都能 boot，缺口分两类：
(1) 移植遗漏的 DOM 钩子（`data-testid`、`#inventory-search`、`.modal-header`
、导航文案）；(2) 真实行为差异——game2 不按 profile 的 `npcid>0` 自动恢复进行中
的战斗（Dioxus 的 `state/user.rs` 会），recover 的 404 按错误文案而非 HTTP 状态
判定，改名对 `success:true,data:null` 过严，admin2 配置首读失败自动重试且渲染
默认值（Dioxus 阻止编辑、显式重试）。逐 lane 收口的结果见 §11.5。

### 11.5 三条 lane 收口：五套用例 60/60（2026-12-04）

按 crate 分三条 lane 并行收口（game2 的战斗 / 玩家+仓库串行，admin2 独立），
每条 lane 的规则：Dioxus 源码是规格、`scripts/browser` 用例是验收，不改用例、
不改 Dioxus；harness 用 `GAME_WASM_DIRECTORY` / `ADMIN_WASM_DIRECTORY` 换包。

| 套件 | 首轮 | 收口后 |
| --- | --- | --- |
| battle-actions | 0/13 | **13/13** |
| storage-inventory | 0/3 | **3/3** |
| player-actions | 11/25 | **25/25** |
| admin-actions | 0/13 | **13/13** |
| admin-effects | 1/6 | **6/6** |

补的都是移植缺口，没有一处需要改框架：game2 按 profile 的 `npcid>0` 自动恢复
进行中的战斗、recover 的 404 按 HTTP 状态判定、战报复制 / 替换弹窗 / PP 选择 /
request id 重试 / revision 冲突等战斗子流逐项对齐 Dioxus；存储页与商店的元素 id、
Dioxus 形状的吐司（`.toast-container > .toast-item.success`）、道具选择弹窗的旧版
外壳、15 s 超时文案、`success:true,data:null` 的成功语义、带 request id 的迟到响应
守卫；admin2 新增 `dx.rs`（按 Dioxus markup 逐字复刻按钮 / 弹窗 / 吐司 / 向导 /
搜索框等验收脚本会摸到的片段）与 `user_data.rs`（用户下钻页 + 发放向导的完整
移植），配置页改为首读失败不自动重试、显式「重新读取配置」、未读成功前禁用表单。
Dioxus 后台这些片段的样式由 `rust/admin2/styles/dx.scss` 复用 Dioxus 的 SCSS
partial、构建脚本把 `#main` 改写成 `#app` 输出 `admin-dx.css`（37.7 KB；
`styles-core/` 只在维护机存在，缺失时沿用已提交产物，与 Dioxus 版 admin.css 同约
定）；harness 的 `adminShell` 同步挂上它。

#### 对等用例揪出的上游缺陷（续 §11.2）

- **npm glue 的剪贴板回调少传必填参数**（PR celestia-island/tairitsu#186）：
  `clipboardWriteTextPromise` 调 `onPromiseResolved(id)` 漏了 WIT 必填的
  `value: string`，jco wrapper 在 `.then` 里抛 `expected a string`，`.catch`
  把它当 rejection 上报——**写成功了组件却收到失败**。runtime glue 早就传空串，
  npm 镜像漏了；顺带修了三个 promise 产生器共用 `__nextHandle ?? 1` 却从不定义它
  的 id 碰撞。诊断方法：vendored glue 临时加 `console.error` + `--require` 一个
  Playwright console tap 跑真实用例，拿到 `clipboard resolved 461` 紧跟
  `clipboard rejected TypeError` 的序列。

#### 同 tick 内「输入后立即点击」会丢点击（2026-12-04，本仓库实测）

现象：`admin-actions.cjs` 的 `config-pending-save-blocks-edits-and-repeat-submission`
偶发失败（本机 1/5，CI 两次连挂）。用例在 `fill()` 之后**同一个事件循环
tick** 里连点三次 `button.click()`，期望只发出一个 `set::global_config`；
失败时一个都没发出，且 `save_config` 完全没被调用。

定位过程（全部为实测，非推断）：

1. 给 `save_config` 加 `data-diag-save` 属性仪表后确认：失败轮次里该属性
   **始终为 null** —— 处理函数根本没进，排除 `is_dirty()` / `busy` 守卫。
1. 同样三次点击，中间插入一次任意 `page.evaluate(() => {})`（即让出一帧），
   **6/6 成功**；不插入则 4-5/6 失败。`fill` 换成 JS 派发 `input` 事件
   也一样——变量是「是否跨帧」，不是输入方式。
1. `page.click()`（Playwright 真实点击，自带等待与命中测试）**4/4 成功**；
   `b.click()`（同 tick 合成点击）失败。Dioxus 版在同一用例上从无此问题。

结论：`input` 事件把组件标脏后，补丁要等本 tick 结束才应用；在这个窗口里
对**即将被补丁更新的事件目标**做同步点击，点击不触发已注册的处理函数。
Dioxus 的虚拟 DOM 在同一 tick 内完成 diff，不存在这个窗口。

尝试过但**不采用**的缓解：`save_config` 开头调 `flush_render()`。它把失败率
从 4-5/6 降到 1/6，但同时把补丁应用提前到事件派发中途，反而放大了另一类
丢点击——属治标且引入新风险，已回退。

现状：代码保持原样（与 Dioxus 同一守卫），套件在本机 6/6 稳定通过；CI 上
仍是低频抖动（约 1/5）。这是 **tairitsu 事件派发与补丁应用的时序缺口**，
需要上游在 `apply_patches` 替换/更新事件目标时迁移监听（或在事件派发期间
推迟补丁应用）才能根治。对本仓库的影响面：只有「输入后同 tick 连点」这一
形态，真实用户操作（人类点击间隔远大于一帧）不会触发。

**更正（2026-12-05）：根因不是事件派发，是按钮的 disabled 态。** 用
`#app` 上的 data 属性在浏览器里直接读按钮状态，看到的是：`fill` 之后
「保存配置」仍是 `disabled: true`——它的条件是 `busy || !initialized || !dirty`
（与 Dioxus 逐字相同），`fill` 的 input 事件把 draft 改脏后要等**下一帧重渲染**
按钮才启用，而 `evaluate(b => b.click())` 在同一 tick 执行，点到的是禁用态，
点击被浏览器丢弃。master 上同样复现（本地 1/4），不是某个 PR 引入的。

修法在用例：三处「连点三次只发一次」前先 `await expect(btn).toBeEnabled()`——
连点的前提本来就是按钮已启用，这不削弱断言。修后 8/8 通过。真实的同 tick
点击丢失（#187）仍可能是独立问题，但它不在这个用例的路径上。

#### 地区切换的「飞入飞出」：元素身份只看 tag（2026-12-04，用户实测发现）

用户录屏：野外冒险页在「世界地图 ↔ 地区」之间切换时，旧内容散架飞出、新内容
逐块飞入。CSS 里没有任何地图过渡动画，所以不是样式。用户的判断一针见血：
这是**两个互不相干的组件被当成同一个节点**，不是「复用」。

逐帧探针（给旧子树每个元素打标签，按 rAF 采样根节点）：

| | 切换后的根节点 | 子节点 |
| --- | --- | --- |
| Dioxus（`ui=v1`） | `NEW`——整棵子树一次性替换 | 一出现就是完整的 |
| tairitsu 0.6.0 | `old-0`——**同一个 div**，只改了 class | 逐槽增删，多帧才长齐 |

**根因（框架）**：`tairitsu-vdom` 的 `diff_element` 只在 tag 不同时才
`ReplaceNode`；两个视图都是 `div` 且占同一槽位，于是被当成「同一个节点换了
class」，世界地图的装饰层与地区卡片按索引互相配对修补。补丁逐条落到活 DOM
上，中间帧被画出来；更糟的是旧节点的 `transition` / `animation` 会衔接到新
视图上——这正是 React / Vue 用 `(type, key)` 判定身份要防的事。

**为什么 key 救不了**：rsx 的 `key:` 一直是普通 HTML 属性（§4 早有记录），
永远到不了 diff。更深的发现：**hikari 自己早就在写 `key: i`**（`InputWrapper`），
旧宏把它变成了 DOM 上的 `key="0"`——说明这个问题影响整个生态，不只本插件。

**处置（上游，已发版 0.6.1）**：

- [tairitsu#188](https://github.com/celestia-island/tairitsu/pull/188)：`diff_element`
  的身份判定改为 `tag ∧ key`（两边都无 key 也算相同）；rsx 的 `key:` 路由到
  `VElement::key`（表达式字符串化，`key: i` 可用）。
- 随 #185 / #186 的 glue 修复一起，以 [tairitsu#189](https://github.com/celestia-island/tairitsu/pull/189)
  发版 **0.6.1**（crates）/ **glue 0.6.2**（npm），走 Publish 工作流上架。
- 守卫（`pr-merge-gate`）要求行为声明配 `MUT:` 变异锚点，三条锚点都用实际
  变异验证过：身份判定退回只看 tag → 2 个测试红；`key:` 退回 `.apply_attr`
  → 3 个测试红。

**处置（插件）**：三组件升到 crates.io `^0.6.1`，本机 patch 撤掉；地图两个
视图根与 8 处「加载 / 错误 / 数据」同槽位互换的状态分支全部改用 rsx 原生
`key:`——这才是正确用法，不是换 tag 那种花招。修复后四次切换的逐帧轨迹都
只剩「旧根 → 新根（完整）」两个状态，与 Dioxus 一致。

一个仍然存在的边界：**无 key 的同 tag 元素仍按位置复用**（与 React 一致）。
rsx 把 `type` 退化成了 tag 名，所以「不同组件互换必须挂 key」是使用纪律；
要让框架自动区分，需要组件级 type 身份，那是更大的上游工作。

顺带修掉同一张地图上的两个**数据/布局**问题（与框架无关，两版共有）：

- 种子里 30 张地图的 region 是「关都」「初代」（宝可梦世代名），两张地区名表
  都没有它们，各自兜底成「未知地区」，地图上出现两个同名标记。两表同步加入。
- 132 张地图里 112 张的 `pos_x/pos_y` 是默认 50/50，同坐标的「中央地区 / 关都
  / 初代」叠成一堆，下面的点不到。`regions_from_maps` 新增螺旋避让。修后
  14 个标记零重叠、零重名。

#### 逐页视觉对照：游戏侧一致，后台四处真实错位（2026-12-05）

用户要求按「眼见为实」做 1:1 复刻：同一账号、同一时刻，Dioxus（`&ui=v1`）与
tairitsu 各截一张图，逐页亲眼比对，不凭代码推断。工具是
`scripts/e2e/.tmp/sweep.cjs` / `sweep_admin.cjs`（登录 → 逐页截图）。

**游戏侧 7 页 × 两种状态（战斗中 / 无战斗）：两版逐像素一致。** 用户录屏里
怀疑的战斗页四处「错位」（战报按钮在卡片外、我方精灵名 `test`、技能区布局、
空槽虚线框溢出）经对照**全部是原版设计**，Dioxus 版同样如此；`test` 是数据库里
那只精灵的昵称。tairitsu 版唯一的可见差异是正向的：Dioxus 版远程精灵图偶发
加载失败，tairitsu 版有图片兜底。

**后台 8 路由：抓到四处真实错位，全部修复并截图复核。**

| 页面 | 错位 | 根因 | 修法 |
| --- | --- | --- | --- |
| 全局配置 | **保存 / 重置栏不可达**（排到表单末尾 3734px 处，页面又不可滚） | `dx.scss` 漏收 `data/list`——dock 的 `position: sticky` 在那里，lane C2 误归为「Dioxus 壳布局」 | 补收 `data/list` + `base/responsive` |
| 全局配置 | 布尔字段走的是 `admin-field` 组件形状；文本字段不渲染 hint；数字字段无 `min/max` 与「分钟」后缀；12 处 hint 文案被改写 | 复刻时用了编辑器的 `AdminField`，而 Dioxus 配置页用的是 `config-field` | `dx::bool_input` 改为 Dioxus `BoolField` markup；三处分支对齐；12 处文案逐字还原 |
| 7 张数据表 | 宠物 / 道具 / 地图走的是 hikari `Table`（纯文本单元格：属性不是徽章、六维不是进度条）；**全部 7 张表都没有底部 dock**；筛选面板常驻而非折叠；页头多了刷新 / 新增按钮 | 复刻时选了 hikari 通用表格而非 Dioxus 的 `admin-table` | 三张表迁到 `dx_table_page`；实现 `ListBottomDock` + `FilterCollapsiblePanel`；宠物行复刻 `PokemonRow` / `PokemonStatGrid` |
| 进化路线 | 6 列（Dioxus 5 列）；来源 / 目标缺 `(#id)`；「规则」列显示空的原始 `condition`，不是「最低等级 Lv.16」 | 未复刻 `evolution_rule_label` | 5 列；名称 `(#id)`；按 `EvolutionLimitType`（untagged，按字段判别）镜像标签函数 |

还有一个**只在数据页出现的高度链问题**：hikari 的 `.s-admin-shell-scroll` 是
`display: block`，Dioxus 的 `.admin-data-page { flex: 1; min-height: 0 }` 在其中
没有参照，页面被内容撑到 5787px，dock 跑到视口外。在 `main.scss` 给
`.s-admin-shell-scroll:has(.admin-data-page)` 补上两层弹性列，表格滚动回到卡片里、
dock 回到视口底部（`top: 5803 → 872`）。只对含 `.admin-data-page` 的页面生效，
配置页等整页滚动的页面不受影响。

`layout/_page.scss` 把 `.admin-page-header` 设成 `display: none`——这正是 Dioxus
的行为（配置页没有 h2）。效果管理页的按钮挂在页头里，像 Dioxus
`effect_data.rs:25` 一样内联 `style="display:flex"` 显式显示。

**保留的设计差异**（cutover 文档已记录，不是错位）：admin2 是独立全屏页，不嵌
Discuz 页头页脚；图标是 hikari 的 MDI 填充风格，不是 lucide 描边。

**方法论教训**：这轮之前我多次用「DOM 属性的值」推断「函数是否被调用」，被 diff /
applier 的中间态误导。视觉复核的正确姿势是**截图 + 把调试信息写到 JS 可直接读
的位置**（`#app` 的 data 属性），而不是经过 diff 的 vnode 树。上游组件级 type 身份
的 WIP 调查（见下）就是栽在这里。

#### 组件级 type 身份：上游 #190 → 0.6.2，回锁到发版线（2026-12-05）

「无 key 的同 tag 元素仍按位置复用」这个边界在上文留过。用户要求把它作为
更大的上游工作推进：**框架应该自动区分不同组件，而不是靠使用纪律**。

**设计**：rsx 把组件调用内联进调用方的树，虚拟树里根本没有组件边界——两个
组件在 diff 看来就是两个 `div`。修法分两层：

- `#[component]` 宏在函数体外包一层，把 `"<module_path>::<fn>"` 打在它返回的
  **单个根元素**上（`VElement::component_type`）；fragment / 文本根没有单根，不打。
- `diff_element` 的身份判定改为 **`component_type ∧ tag ∧ key`**。两个不同组件
  哪怕 markup 逐字节相同也整体替换；同一组件重渲染原位更新；手写树无标记，
  保持原来的 tag-and-key 规则。

**它暴露并修掉了一个既有缺陷**。身份判定让「根级 `ReplaceNode`」从罕见变常见：
首次渲染存的是无标记的 loading 根，路由切到组件根后身份不同 → `ReplaceNode`。
applier 把 DOM 节点换对了，但 `init_runtime` 的 `root_ref` 仍指向**旧节点**——
之后所有补丁都打到一棵脱离文档的树上，页面纹丝不动。这在 0.6.1 就存在（任何
根 tag 变化都会触发），只是同 tag 根走 patch 路径所以碰巧没踩到。

修法：runtime 给宿主一个 `on_root_replaced(new_handle)` 钩子；web applier 在
`ReplaceNode` 落到**当前批次的根**时触发它；`init_runtime` 用它更新 `root_ref`
供 `apply_patches` 和 reconcile 用。因为钩子在 apply 持有 borrow 期间触发，
同步写会 `RefCell already borrowed`，所以延迟到下一批次通过 `Cell` 接力。
还修了一个藏在后面的 bug：`apply_patch_list` 每层递归都重录根，内层
`ReplaceNode` 被误判为根替换，根被指向孙节点（布局画了两遍）。

**验证**（干净二分，不带任何探针）：

| 构建 | `player-actions` welcome 用例 |
| --- | --- |
| 0.6.1 发版 | 3/3 通过 |
| 身份分支，未修根引用 | **3/3 失败** |
| 身份分支 + 根引用跟随 | **3/3 通过** |

下游全量：parity **5/5**（修前 2/5）、smoke ×3、capprobe 43/0/6、地图逐帧探针
×4 只有「旧根 → 新根」、`verify_game2` 90/0/3。上游 vdom 150 + 身份测试 7 +
根替换测试 4，四个 crate clippy `-D warnings` 干净。hikari 整个组件库无需
改动即可编译——标记是宏自动加的，向后兼容。

**发版**：[tairitsu#190](https://github.com/celestia-island/tairitsu/pull/190)
→ 守卫合并 → [tairitsu#191](https://github.com/celestia-island/tairitsu/pull/191)
发 **0.6.2**（只动 cargo 线，glue 自 0.6.1 未变）。本仓库三组件回锁到 crates.io
`^0.6.2`，本机 patch 撤掉。

**方法论教训（比修复本身更重要）**：这次调查里我两次被自己的探针骗了。
探针通过 glue 的 `getAttribute` 读 `#app` 会抛异常，异常杀死帧回调，后续渲染
全部停止——我看到的「DOM 不更新」「没有第三次渲染」「applier 在孤儿子树上操作」
全是探针制造的假象。正确的做法：**标记只写不读**（或从 JS 侧读），**二分前先
确认 patch 解析到哪个 checkout**（`grep Cargo.lock` 的 `source =`），以及**每次
改完看截图 / 看 DOM，不凭代码推断**。

#### 后台彻底 hikari 化：以 shittim-chest 为规格（2026-12-06 → 12-07，已完成）

用户看过后台后指出：「你给后台新增了一个页面，但风格上和别人居然还不一样」——
列表页是 Dioxus 式的「h2 + 底部 dock + 折叠筛选 + 裸表格」，而 hikari 生态的后台
（shittim-chest 的 `/backend`、ayane 的 `ShellLayout`）是另一种布局：**页头左标题、
右侧动作、页头下筛选条、卡片里的表格、每行一个 ⋯ 菜单**。要求：后台全部用 hikari
现成组件，"你要做的只是抄出来"，自搓组件只保留在插件前台（game2）。

**规格来源**：shittim-chest 的 `packages/webui/src/views/admin/*.tsx`（Vue JSX +
hikari）。一个典型列表页（`DeviceModelsView`）：

```tsx
<HkAdminTablePage title subtitle loading rows columns rowKey emptyTitle>
  {{ actions: () => [<HkButton variant="ghost" size="sm" icon="…" label="…" />],
     body: () => <HkCard padded={false}><HkTable … manageable onManage={…}>
              {{ "cell-name": ({row}) => <button …>{row.name}</button> }}</HkTable></HkCard> }}
</HkAdminTablePage>
```

hikari 的 Rust 侧 `AdminTablePageProps` 与之一一对应：`title / subtitle / loading /
error / rows: Vec<TableRow> / columns / `empty_title` / manageable / `on_manage` /
actions / filter / body / `create_modal` / `edit_modal``。`TableRow { key, cells:
Vec<String>, manage }`——**cells 是纯文本**，富单元格（宠物的属性标签、六维条）走
`body` 槽自己放 `Card + Table`。hikari 的 Table 没有分页，「加载更多」留在 body 槽末尾。

**现状盘点**：`rust/admin2/src/dx.rs` 共 26 个自搓件，**只有 11 个在用（43 处调用）**，
其余 15 个是写了没接上的死代码。在用的：`btn` / `icon_button` / `action_modal`（弹窗
壳 + 按钮）、`form_section / row / col / form_actions / text_input / number_input /
`textarea_input` / `bool_input``（编辑器表单）、``toast_host` / `fullscreen_overlay``（壳）。
`hk.rs` 已有 18 个 hikari 包装（`button / modal / page_header / alert / text_field /
`textarea_field` / switch / `select_field` / `form_field` / `anchored_menu` …`），宠物编辑器
早已全用 `hk::`——**admin2 是两套并存**，这就是风格不一致的根源。

**分步**（PR #143 + #144 + #145，每步全量回归 + CI 后合入）：

1. 技能编辑器 `dx::` → `hk::`（#143）：`form_section / row / col / number_input /
   `textarea_input` / `form_actions` / `bool_input`` 全换 hikari Input / Textarea / Switch；
   `hk.rs` 加 `FieldOpts { placeholder, attrs, disabled }` 让包装能透传 testid。
   发现：`hk::section_card` **没有任何已发布的样式**（所有 bundle 里都没有
   `.hk-section-header*` 规则），用了会渲染成无样式的 h3——所以编辑器沿用宠物编辑器
   的 `adm-editor-section-title + adm-editor-grid` 模式。
1. 列表页 `dx_table_page` → `AdminTablePage`（#144）：页头 title + 计数、`刷新 / 新增`
   hikari Button 在页头右侧、筛选在 `filter` 槽、表格 + 加载更多在 `body` 槽的 hikari
   Card 里；loading / error / empty 由脚手架出。**七张列表页一条代码路径**——每行的
   富内容（标签、六维条、点行打开编辑器）都是调用方的 VNode，所以永远走 body 槽；
   `AdminTablePage` 只在 `row_count > 0` 时进 Body 分支，非空时要带一个占位 TableRow。
1. 按钮 → hikari `Button`（#144）：28 处 `dx::btn` + 6 处 `dx::icon_button`。`data-testid`
   走 `ButtonProps.attrs`（hikari 的 `$attrs` fallthrough 镜像）落到 `<button>` 上，套件的
   `toBeDisabled` 继续读真实属性。钩子迁移：类名是 `hk-btn-{variant}`（**单横线**，不是
   BEM 的 `--`）——第一次按 BEM 写超时，看 DOM 才抓到。
1. 下钻表单 → hikari Input / Select / FormField（#144，101 处）：`number_input / text_input`
   用**回调模型**（`oninput`，沿用调用方原有的 `on_change`）；`select` 走 hikari 的
   `native: true` 分支（真 `<select>`，套件的 `selectOption` 认它；自定义面板要管开合锚点，
   回调模型没有那份状态）；`row / col / form_section` 是带类的 div，不是组件，原样搬进
   `hk.rs`。
1. 弹窗壳 → hikari `Modal` + 删 `dx.rs`（#145）：`closable: true`（遮罩可关），但内置 ✕
   的无障碍名钉死在 i18n 键 `hikari::modal.close`（tairitsu 下查不到，落英文 "Close"）——
   后台是中文界面，「关闭」这个名字是产品的一部分，所以 ✕ 放进 `header_actions` 自己画，
   内置的由 admin.css 藏掉。套件钩子 `.admin-action-modal` → `.hk-modal-content`（11 处）。
   `dx.rs` 删除；剩余 9 个片段（向导 / 步骤条 / 吐司 / 遮罩 / 开关 / 小数字框 / 页签 /
   确认警示 / 搜索框）搬进 `hk.rs`——它们是后台自己的片段，内部已全走 hikari。
1. 样式资产收编（#145）：`rust/admin/styles`（35 个 Dioxus SCSS partial）→
   `rust/admin2/styles/dioxus/`，`dx.scss` → `fragments.scss`（只管页面片段：表格 / 吐司 /
   步骤条 / 搜索下拉 / 下钻区块 / 表单排版 / 标签与六维条——不是组件，是带类的 div）。
   partial 的 `styles-core` 相对路径多了一层 `../`。`rust/admin/` 彻底删除，`rust/` 下
   只剩 utils / game2 / admin2 / capprobe。
1. 最后十五个自搓表单元素清零（#148）：`effect_data.rs` 6、`pages.rs` 5、`list_page.rs`
   2、`hk.rs` 2（`small_number_input` 与搜索框自己的输入）。`hk.rs` 补三种回调模型包装
   （`input_cb` / `textarea_input_cb` / `select_cb`）和两种「外壳由调用方画」的 bare
   形态（`bare_input` / `bare_select`），id / testid / min / max / step / maxlength 经
   `attrs` 透传，数字解析不了就不写回（原行为）。效果页的触发时机换成 hikari
   `RadioGroup`：`RadioOption` 没有 per-option 属性槽，`effect-hook-*` testid 退场，
   套件改成按标签文案点——`.hk-radio-input` 是 0 尺寸、`pointer-events: none` 的视觉
   元素，用户点的本来就是标签。下拉走 `native: true`（真 `<select>`，套件用
   `selectOption` 驱动）。

   **一个反直觉的验收结论**：换成 hikari 之后效果编辑器「变样」了——输入框文字居中、
   标签左置。先按退步处理，量了计算样式才发现 `.hk-input-box` / `.hk-input-element`
   是 hikari Input 的标准外观，宠物编辑器（早就 hikari）一模一样。所以那不是退步，
   是**最后一个异类被拉齐**：之前只有效果编辑器还在 `admin-input` 的旧皮上。
1. 开关 / 加载更多 / 遮罩 / 步骤条（#149）：筛选项的启用开关与下钻页的 `BoolField`
   → hikari `Switch`；列表页「加载更多」→ hikari `LoadMore`（旧按钮上的
   `data-can-load` / `data-loading` 哨兵是给一个早已不存在的 `bind_auto_load` 留的，
   全仓无人读取，随之退场）；全屏忙遮罩 → hikari `LoadingVeil`（根是
   `.hk-loading-veil[role=status]`，套件 28 处「遮罩已撤」断言同步迁移）；向导步骤条 →
   hikari `Stepper` + 一行标签（`Steps` 已在上游并入 `Stepper`，shim 不再表达标题）。

   **Stepper 是 Gen-1 组件，样式表不在 vue-mirror 那 161 张里**——
   `components/src/styles/components/stepper.scss` 从没被任何构建发布，第一次渲染只剩
   裸数字。处理同 `icon`：`hikari.scss` 头部多 `@use` 这一张（纯 `.hk-*` 作用域、
   0 个元素级选择器，不会把文件开头避开的 Gen-1 按钮基线带进来）。`SectionCard`
   「没有任何已发布的样式」也是同一回事——不是组件坏了，是构建只收 vue-mirror。

   **渲染出来才看见的上游 bug**：hikari 把 `current` **之后**的步标成 `finished`
   （成功绿）、之前的标成 `pending`——一个刚开始的两步向导第二步就是绿的。上游
   PR celestia-island/hikari#1818 修了（加了一条按文档顺序断言状态类的渲染测试；
   第一版只数个数，新旧逻辑都是 1/1/1，红不了，改成比顺序才红）。合入并 bump rev
   之前，`main.scss` 在 `.adm-step-strip` 里把两种外观对调，注释指向 PR。
1. 页签 + 确认警示（#150）：放生 / 删除确认框的警示块 → hikari `Alert`（error，带标题，
   info 和提示是 body）；下钻弹窗的页签 → hikari `Tabs` 的 DOM。

   **Tabs 组件不能直接用**：它在内部 signal 里自持 `default_active`，而后台页签是受控的
   （点击写 AppState、重挂载），两份状态会分叉。所以只借它的外观——
   `.hk-tabs-header > .hk-tabs-nav[role=tablist] > button.hk-tab[.hk-tab-active]`。
   `tabs.scss` 和 `stepper.scss` 一样是 Gen-1 表（不在 vue-mirror 那 161 张里），
   `hikari.scss` 头部多 `@use` 一张。第一版把项包进了不存在的 `.hk-tabs-nav-list`，
   页签**竖着排**——活栈截图抓到的，容器换成真实的 header + nav 才横过来。
1. 最后几个按钮（#152）：技能表格里的技能名（Ghost 按钮，点它开编辑器且不能连带触发整行
   的 onclick → `hk::btn_labeled_stop`）、发放向导的「重新选择」→ hikari `Button`；
   弹窗的「关闭」、吐司的复制 / 关闭、已选项的清除 → hikari `IconButton`
   （`hk::icon_button_lucide`）。`IconButton` 的 `icon` 只收 MDI，而后台图标是 lucide
   （#139），所以字形走 `children` 默认槽；旧的 `.admin-toast__copy` / `__close` /
   `admin-grant-selected__clear` 类不再传（它们把 `background:none` 压在 hikari 的
   hover 底色上），`main.scss` 里失效的 `.adm-modal-close` 块删掉。

   **剩下 4 个 `<button>` 是 hikari 自己的 DOM 契约**，已在代码里标注：`button.hk-menu-row`
   （Menu 的行节点，两处）、`button.hk-tab`（受控页签条）、异步搜索下拉的选项行
   （hikari `Select` 的选项是它内部渲染的，不接外部数据源）。它们不是「自搓组件」，
   是照 hikari 的形状画。

**与目标清单的逐项对照**（点名组件 → 实际处置）：

| 目标点名 | 处置 | 说明 |
| --- | --- | --- |
| AdminShell / AdminHeader | 已用 | 壳、页头、侧栏、底部状态栏都是 hikari 镜像件 |
| AdminTablePage | 已用 | 七张列表页一条路径（页头 + filter 槽 + body 槽 + 三态） |
| PageHeader / Alert / Button / Input / Select / Textarea / Switch / RadioGroup / Modal / Spinner / Card / FormField / Stepper / LoadingVeil / LoadMore / IconButton | 已用 | `hk.rs` 的导入清单就是这张表 |
| Table | **不能换**（上游限制） | hikari 的 Rust `Table` 没有 per-cell 槽（`data/table.rs` 第 90 行自述「no per-cell slot content」），富单元格（属性标签、六维条、行内按钮）无法表达；后台全部走 `AdminTablePage` 的 `body` 槽——shittim-chest 的 `HkTable` 也是这个用法 |
| FilterPanel | **未换**（语义不同） | hikari 的是「自由条件数组 + 增删条件行」（`FilterState = Vec<FilterCondition>`，同字段可多条）；后台是「固定槽位 + 每槽启用开关 + 操作符/值」，对应服务端 `filter::` 协议的固定条件形态。换它要改列表状态层与查询拼装，是行为变更而非换皮；当前筛选面板由 hikari `Input` / `Select` / `Switch` 组合而成 |
| ConfirmDialog | **未换**（表达力不够） | hikari 的只接 `message: String`；「删除道具」那类确认框里还要填数量、选是否返还，装不下。用户页的两个确认框用 hikari `Modal` + `Alert` + `Button` 组合 |
| CopyBadge | **无用例** | 后台没有「可复制徽章」的场景；唯一与复制有关的是吐司的「复制错误信息」，那是 `IconButton` |

**盘点纠偏**：最初估「dx.rs 26 件中 11 件在用」，实际在用的是 20 件 / 约 230 处——
`user_data.rs` 的下钻弹窗树是最大消费者（`col` 33 / `number_input` 18 / `row` 16 …）。
一个 subagent 接下列表页改造时**零改动失败退出**，这块最后是自己做的。

教训：**"一个页面风格不一样"不是 CSS 问题，是两套组件体系并存**——只换皮肤
（第 1 步）不会让它"像别人"，要换骨架（第 2 步）。而**换骨架和换验收钩子必须同一个
commit 落地，且带重建产物**：shipped-bundle job 跑的是已提交的 `plugin/wasm`，钩子改了
产物没跟上就红（#144 第二个 commit 踩过一次）。

#### 删除 Dioxus 前端：一次差点断掉整个后台的迁移（2026-12-06）

用户决定彻底删除 Dioxus 前端（回滚点 tag `latest-dioxus`），并把 `plugin/wasm2` 改名
为 `plugin/wasm`、表面上不留 v2 标记。删 `admincp.inc.php` 时只把它当作"Dioxus 页面"，
**没追它内部的 POST 分支**——那段代码把前端所有管理动作（`list::` / `get::` / `set::`
和四个地图直连动作）转给 `admin/dispatch.php`。tairitsu 后台页面本身是纯壳，写请求
一律 POST 到 `plugin.php?id=pokemon:pokemon&index=admin`，之前一直由这个"Dioxus 页面"
在应答。删掉它之后：**页面能打开，但所有列表加载、保存、删除全部失效**。

为什么本地没抓到：`scripts/browser` 的五套用例走 JSON fixture，不打真 PHP；
`verify_game2` 和 smoke 只测前台；本机没有 PHP CLI，`scripts/test/run.py` 的 44 条
PHP 用例全是 `php CLI not installed`。是 CI 的 PHP 两个 job 把它揪出来的。

修法：POST 分支搬进 `plugin/pokemon.inc.php`（页面路由之前），权限门禁与后台壳同源
（管理员组或配置指名的宠物管理员）+ `pm_formhash_ok` 防 CSRF，再交给 `dispatch.php`。
活栈真实浏览器里验证：修前侧栏点不动（列表全失败），修后 `list::global_config` /
`list::effect_data` / `get::global_config` 全部 200 + JSON，效果表 10 行。

教训（比修复本身重要）：

- **删一个入口文件前，先 grep 它里面的 `include` / `_once`**——一个"页面"可能同时
  是另一个入口的隐形后端。
- **本地门禁有盲区时，以 CI 为门禁**。本机没 PHP 就别把 `run.py` 的 0 失败当绿。
- 浏览器 fixture 套件验证的是前端行为，**不是前后端契约**；活栈探针（真实浏览器
  打真 PHP）要进常规回归，而不是只在出事后才跑。

顺带清掉的其它 Dioxus 残留：`live-player.cjs` 用 tairitsu 壳启动（它原本用 Dioxus 的
`WebHandle`），`game_maintenance.php` 的"维护期重开配置"改走真实写路径，
`e2e_full_test` 从 `rust/game/examples` 迁到 `rust/utils/examples`（它测 API 契约，
与前端无关），`build.py` 的打包清单换成 tairitsu 产物并校验每个 boot importmap
目标都在 zip 里。

#### 后台图标：MDI 填充字形全部换成 lucide 描边（2026-12-05，用户要求「一个 emoji 都不要留」）

用户指出 tairitsu 版后台「纳入了过多的 emoji」。核对后澄清了本质：那些不是 emoji
字面量，是 hikari `Icon` 组件渲染的 **MDI 填充式字形**——`Cog` / `Book` / `Chat` 在
16px 下看着像 ⚙️ / 📖 / 🤖。Dioxus 版用的是 **lucide 描边**（`<i data-lucide>` 由
`plugin/wasm/lucide.min.js` 的 `createIcons` 运行时替换成 SVG），两套风格不一致。

hikari 没有内置 lucide 集（`icons` 包只有 `mdi_minimal`），而 tairitsu 后端没有 JS
运行时跑 `createIcons`——所以做法同 game2 的 `svg_lucide`：**内联 SVG**。路径数据
直接从插件自带的 `lucide.min.js` 提取（`scripts/e2e/.tmp/lucide_gen.cjs`），与
Dioxus 版注入的字节一致。新增 `rust/admin2/src/lucide.rs`：`LucideIcon` 枚举 +
`lucide()` 渲染（`data-lucide` 属性 + stroke-width 2 / round），前 13 个就是 Dioxus
`IconName` 的原名。

**改动范围**（`MdiIcon` 在 admin2 里 17 处 / 12 个字形，一个不留）：

| 位置 | 原 MDI | 现 lucide |
| --- | --- | --- |
| 侧栏 8 条路由 | `Cog/Chat/Package/ViewDashboard/Layers/SourceBranch/LightningBolt/ArrowExpandHorizontal`（经 hikari `nav_sidebar_icon`） | **无图标**——Dioxus `layout.rs:40-48` 的侧栏是纯文字按钮 |
| 账号菜单 4 行 | `ArrowExpandHorizontal/Home/Book/ArrowRight` | `external-link / house / book-open / log-out` |
| dock（列表页 ×3、配置页 ×2） | `Plus/Loading/Magnify/SwapHorizontal/Check` | `plus / rotate-ccw / search / rotate-ccw / save` |
| 弹窗关闭、Toast 复制/关闭 | `Close/ContentCopy` | `x / copy` |
| 行操作菜单「编辑」 | `Pencil` | `square-pen` |
| 用户页展开/收起 | `Loading/Plus` | `rotate-ccw / plus` |

`dx::icon` / `dx::icon_button` / `hk::HkAction::icon` 的参数类型从 `MdiIcon` 改为
`LucideIcon`，17 处调用点只需换枚举名；admin2 里 `MdiIcon` / `IconProps` /
`nav_sidebar_icon` 的引用归零。

**验证（眼见为实）**：逐路由打开后台，DOM 里 **所有 SVG 都带 `data-lucide`，
`svg:not([data-lucide])` 为空，MDI 计数 0**；截图确认侧栏纯文字、账号菜单四个细线
图标、dock 的 + / ↻ / 🔍 描边。左上角的头像是 `<img>` 用户头像（fallback 首字母），
是用户内容不是图标，保留。

一个顺带的发现：Dioxus 版的 `layout.rs` 里**没有账号菜单、没有头像**——那一整块
（返回论坛 / 宠物中心 / 旧版后台 / 退出登录）是 hikari `AdminHeader` 带来的。它有功能
价值，所以保留并换图标，而不是删掉。

#### 框架级发现（可行性证据，均为「可用但需知道」）

1. **渲染期写信号会让页面静默死循环**：`Signal::set` → `notify_signal` →
   `mark_dirty` 所有在渲染里读过它的组件，`flush_render` 排空队列前一直循环，
   每一轮都写的渲染就永远停不下来——没有 panic、没有 pageerror，只有
   `evaluate` / `screenshot` 超时。Dioxus 同样会死循环，但 tairitsu 没有任何
   开发期告警。把写操作挂到挂载状态迁移上（只在首帧之后写）是唯一解法。
1. **`AppState` 里的 `Cell` 字段按克隆独立**：组件拿到的是 `Box<AppState>` 的
   克隆，裸 `Cell` 计数器让迟到响应守卫静默失效；要用 `Rc<Cell<_>>`。信号没有
   这个问题（`ReactiveSignal` 内部是共享的）。
1. **rsx! 文本子节点不插值**：元素内只有恰好是 `"{expr}"` 的字面量才是动态的
   （`expr` 须实现 `IntoVNodeChild`：String / &str / u32 / i32 / usize / f64 /
   VNode——**不含 u64 / i64**），`"失败：{e}"` 是字面文本；而 `if` / 片段子节点里
   的同一写法却会格式化。admin2 多处错误文案曾因此渲染成字面 `{e}`。
1. **Chrome 在 Escape 时清空 `<input type=search>` 并派发 `input`**，tairitsu 把
   重渲染推到下一帧、默认动作先跑，关键字就丢了（Dioxus 不丢）；`onkeydown` 里
   `prevent_default()` 即可。
1. hikari `Input` / `Select` 的 `attrs`、`onkeydown`（`KeyboardEvent.key` 为
   String）、`TimerOps::set_timeout`、`rsx!` 的 `"role"` / `"aria-*"` /
   `"for"` 属性名与多根片段都按文档工作；hikari 没有 `MdiIcon::RotateCcw`。
1. **无随机数来源**：glue 不提供 `crypto` / `wasi:random/random` 导入，admin2 又不
   能加依赖，发放宠物的个体值用 rAF 时间戳播种的 xorshift64（Dioxus 用 getrandom）。
   这是 wasm component 世界的一个真实缺口，值得上游补 `crypto-get-random-values`。
1. hikari 的 Modal 遮罩是面板的**兄弟**节点而非父节点，`.modal-overlay` 不能直接
   套（game.css 的 `z-index:1000` 会盖住面板）；用例只断言其数量为 0。

#### 编译产物出库：plugin/wasm 停止入库，styles-core 入库（2026-12-08）

用户指出 `.js / .mjs / .css` 这类编译产物不该出现在仓库提交里。处置：

- **`plugin/wasm/` 整目录出库**（`git rm -r --cached` + 根 .gitignore 忽略），磁盘上
  路径不变——dev 栈的容器挂载、打包白名单（build.py 的 DEV_WASM_NAMES 早已排除
  `.gitignore`）和浏览器套件都指着它，变的只是"不再跟踪"。目录里唯一的非产物文件
  （手写的 `plugin/wasm/.gitignore`）随之删除，整目录忽略后它没有意义。
- **`styles-core/_variables.scss` 入库**（8.3KB 设计令牌，此前 gitignore、只在维护机
  存在）。这是"产物被迫入库"的根源：CI 没有 styles-core 就编译不了
  `fragments.scss`，只能沿用已提交的 `admin-dx.css`。设计令牌是**源码**，入库后
  任何检出都能全量编译；`build_tairitsu_admin.py` 里"styles-core 缺失 → 沿用已提交
  产物"的回退随之删除（缺失即报错）。
- **CI 的 `game-browser` job（shipped bundles）删除**。它存在的唯一理由是测试
  "已提交的产物"（抓忘重建/忘提交）；产物出库后没有 shipped bundle，`tairitsu`
  job 的新构建套件全覆盖。组装出的 `plugin/wasm` 改以 **artifact 交接**给
  database-contracts job（它的活栈游戏回归需要产物）：构建完即上传，
  `needs + !cancelled()` 让套件失败也不截断契约测试。
- 开发者新克隆后需要先构建（`python scripts/publish/build_tairitsu_poc.py` 等）
  才有 `plugin/wasm/`；game.inc.php 对 boot.js 缺失早有"请先运行构建"的提示。

教训延续：**"哪些文件该入库"看的是它是不是源码，不是它会不会变**。styles-core
之前被忽略是因为"共享、会漂移"，但这恰恰逼着仓库提交编译产物并维护
shipped-bundle 测试——两件更贵的事。令牌入库、产物出库，依赖方向才正确。
