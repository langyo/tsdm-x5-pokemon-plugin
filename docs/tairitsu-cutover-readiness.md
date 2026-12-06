# tairitsu 版替代 Dioxus 版上线的可行性研判

日期：2026-11-07 ｜ 依据：本仓库双前端并行迁移全程的实测记录

## 结论先行

**具备正式替代条件，建议按「配置默认值翻转 → 保留旧版即时回滚」的路径切换。**
功能面已全量对等且逐链路实测；性能在全最坏场景下保持交互级（<1s）；
切换开关已内建（`ui` 参数），回滚成本为零。遗留项均为已知且有明确处置方案。

**2026-12-04 更新——对等改用 Dioxus 版自己的回归用例当验收尺。**
`scripts/browser` 的五套 Playwright 用例（battle 13 / storage 3 / player 25 /
admin 13 / effects 6）编码了 Dioxus 前端的 DOM 钩子与全部边界行为，此前只在
Dioxus 包上跑；现在 `GAME_WASM_DIRECTORY` / `ADMIN_WASM_DIRECTORY` 指向
`plugin/wasm` 即可让**同一组断言**跑在 tairitsu 包上（`npm run test:tairitsu`）。
首轮读数 battle 0/13、storage 0/3、player 11/25、admin 0/13、effects 1/6，
补齐移植缺口后 **60/60 全绿**，且已接入 CI（`ci.yml` 的 `tairitsu` job：构建三组件
→ rustfmt → chromium smoke → 对等用例）。三组件统一到 crates.io tairitsu 0.6.0 +
hikari `25fd33c3`（0.6.4）；vendored glue 同步重 vendor，含两个上游修复
（celestia-island/tairitsu#185 resize / geo 回调的 record 形状、#186 剪贴板回调的
必填 value）；能力探针 43 pass / 0 fail / 6 skip、活栈 `verify_game2.mjs` 92 / 0 / 2。
细节见研究文档 §11。下面各节保留 11 月的历史研判，作为对照。

**2026-12-06 收尾**：Dioxus 前端彻底删除，回滚点 tag `latest-dioxus`；
`plugin/wasm2` → `plugin/wasm`；上游 tairitsu 已发 0.6.2（组件级 type 身份，
研究文档 §11 末两节）。下文「&ui=v2 / &ui=v1」的提法均为历史。

## 一、功能对等（全量实测，非渲染级）

### 玩家端（`game2`，入口 `&ui=v2`）

九个页面与全部操作链路均有**执行成功**证据（非仅渲染）：

| 链路 | 证据摘要 |
| --- | --- |
| 欢迎页/初始化、首页（论坛帖+在线玩家） | verify_game2 71 断言全绿 |
| 商店购买 | toast「成功购买×1 余额:116」（136−20 精确扣款），物品入背包 |
| 背包用道具 | type_id 键控（曾修 bug），真实消耗 |
| 宠物中心治疗 | 单体/全体/逃跑后治疗 |
| 我的宠物：属性/装备/技能三页 | 改名往返、装备穿上（`equipmentid1` 落库）与卸下（toast）、学习/遗忘技能 |
| 进化 | 妙娃草→妙娃花 toast「进化成功」，species 2→3 |
| 仓库 | 移包/移仓/设首位（DB 证实）、玩家侧放生、多选+批量放生 |
| 冒险+战斗核心循环 | 开战→回合→结算→返回，无 panic |
| 战斗子流 | 战报弹窗、PP 恢复（2→7 精确）、倒下替换弹窗+执行、换人确认（site 语义正确）、精灵球捕捉（第 5 球成功，野怪入队 `result=captured`） |

### 后台（`admin2`，入口 `&index=admin&ui=v2`）

八个路由全部落地，操作对账（枚举 Dioxus 全部服务端调用）闭环：

- 列表/筛选/分页：宠物 921、物品 152、地图 123、进化链 438、技能 1126（全量加载验证）、效果 10、用户
- 七个编辑器（宝可梦/物品/地图/技能/进化链/效果/用户元数据）+ 用户发放两步向导 + 配置分节表单 + 新闻公告编辑器
- 六实体行删除（确认弹窗+服务端护栏透出）+ 用户下钻实例管理（宠物/物品实例编辑、放生、删除）
- 地图野怪管理（三个直连动作：列表/搜索添加/移除）

### 刻意不移植项（均经查证留档）

- `JsonPanel`/`JsonEditorField`：Dioxus 死码，无渲染调用点
- 文件管理器：三重死码（模块未声明、导入不存在的函数、服务端无路由）
- 物品「恢复 PP」字段：服务端不读不写，Dioxus 版输入框从未生效
- 物品「强化道具」类型：服务端 translator 无分支，提交必报错
- 技能加值效果变体：`pm_skill` 无对应列，Dioxus 版同样无法保存

## 二、性能实测（headless Edge，本机容器栈）

2026-11-08 起渲染管线切换为 diff/patch 增量（`mark_dirty` → rAF →
`flush_render` → `diff` → `apply_patches`，研究文档 §10.1.5；admin 纯增量，
玩家端含结构性批次整树替换兜底）。当前数字：

| 场景 | 旧·整树重挂 | 新·diff/patch | 评价 |
| --- | --- | --- | --- |
| 玩家端冷启动（导航→app 渲染） | 1133 ms | 1078 ms | 首次含模块加载，可接受 |
| 玩家端二次进入（导航→导航栏就绪） | 560 ms | 563 ms | 良好 |
| 页面切换（首页/背包/商店） | 21–24 ms | 21–39 ms | 即时（结构批走替换兜底） |
| 战斗回合（点击技能→DOM 更新一帧） | 21–22 ms | 19–21 ms | 即时（纯属性批走增量） |
| 后台技能页「加载更多」~1000 行 | 873–934 ms | **440–459 ms** | 减半 |
| 后台技能页全量 1126 行（11 页连载） | 10.7 s | **3.76 s** | 罕见操作 |
| 后台 1126 行全表 + 编辑弹窗开 | 776 ms | **51 ms** | 15× |
| 后台 1126 行全表 + 编辑弹窗关 | 843 ms | **24 ms** | 35× |

结论：日常交互全部 <40 ms；管理端最坏场景从「近 1s」进入「数十 ms」。

## 三、载荷与兼容

| | tairitsu (wasm) | Dioxus (wasm) |
| --- | --- | --- |
| 游戏 wasm | 2.16 MB | 2.04 MB + lucide 412 KB |
| 后台 wasm | 1.68 MB | 2.50 MB |
| JS 引导 | boot 7 KB + glue-core 4.6 KB + shim 域模块 | 85–87 KB loader |

总体相当或更轻。两者同为 WASM + ES Modules，浏览器兼容门槛一致（现代浏览器）。

## 四、切换与回滚机制（已内建）

现状（`plugin/game.inc.php`）：

- `plugin.php?id=pokemon:game` → Dioxus 版
- `plugin.php?id=pokemon:game&ui=v2` → tairitsu 版
- 后台同理（`&index=admin[&ui=v2]`）
- 两版页面顶部均有「界面版本」切换条，双向可达

**正式替代 = 翻转默认分支**（`game.inc.php` 两处 `ui` 判断反转，旧版改挂 `&ui=v1`
逃生参数）。回滚 = 改回两行，或用户侧直接用 `&ui=v1`。双前端文件并存，互不影响，
共享同一服务端 API 面（服务端零改动）。

**2026-11-25 已翻转**：tairitsu 版为默认入口（game 与 admin 两处），
Dioxus 旧版挂 `&ui=v1`；两版页顶的版本对照条同步反转。

**2026-12-06 已删除 Dioxus 前端**：`rust/game`、`rust/admin`、它们的产物与 PHP 入口
（`game.inc.php`、`admincp.inc.php` 旧版）全部移除；路由直接 include tairitsu 入口
`game.inc.php` / `admin.inc.php`（原 `*_v2.inc.php` 改名，表面不再有 v2 标记）。
`&ui=v1` 逃生参数与版本对照条随之消失。**回滚点**是 git tag `latest-dioxus`
（最后一个含双前端的提交），回滚 = 检出该 tag。目录 `plugin/wasm2` 改名为
`plugin/wasm`（原来放 Dioxus 产物的目录），所有 boot / 构建脚本 / CI / 回归套件路径
跟随；`scripts/browser` 的五套用例保留为 tairitsu 的验收基线，默认目标即 `plugin/wasm`。

## 五、切换前置条件清单

1. **应用迁移 002**（剑舞 power 40→0）——与 UI 版本无关但建议一并上；
   已在种子与 `migrations/seed-fixes/` 就绪
1. ~~两处 UX 简化~~ **已消除（2026-11-08 UX 对等 A/B 落地）**：

   - Boss 配置为二级弹窗（物种搜索+等级+六个体值+倍率+编辑/删除，
     19 断言验收全绿，含落库往返）
   - 技能可学种族为 chip 选择器（搜索添加/去重/移除/名称后台解析，
     验收全绿）
1. ~~**多浏览器/移动端抽测**~~ **已完成（2026-11-25）**：`scripts/browser/
   tairitsu-smoke.cjs` 以 Playwright 驱动 chromium / firefox / webkit 三引擎
   对 wasm 产物做启动级冒烟（boot 完成、欢迎页渲染、调度器出帧、无 panic），
   全部 PASS。verify_game2.mjs 深断言仍绑定 CDP+活栈（chromium），功能级
   回归继续由它承担；webkit 与 Safari 同源 WebCore，作为 Safari 兼容代理
   信号，iOS Safari 真机（内存受限环境）仍建议手动抽测一次
1. **构建产物就绪**：`plugin/wasm/` 由 `build_tairitsu_admin.py` /
   `build_tairitsu_poc.py` / `build_tairitsu_cap.py`（能力探针）产出，
   vendored glue 与组件同源，锁定在 tairitsu master `6eee0482`（含上游
   #124/#126/#127/#128 的修复，以及本仓库提交的 #162 SVG 命名空间、
   #163 `store!` 宏、#164 `InputEvent.value`、#166 glue 的 `location`
   接口全量、#167 补丁落地顺序——带 key 的子节点交换「先删后插」不再
   把刚插入的节点删掉，列表页不会再卡在加载态、#170 表单控件的
   `value`/`checked` 写入落到实时状态——受控输入框跟随模型回退，
   `<textarea>` / `<select>` 也能显示模型值）。后台页自 b5f4c74 起
   是独立页面（不套论坛版式），外壳与七张列表页、全部弹窗用 hikari
   0.55.497 的 AdminShell / `AdminHeader` / NavSidebar / `AdminTablePage` /
   Modal / `ConfirmDialog` 标准件，样式由 `build_tairitsu_admin.py` 的
   `compile_hikari_css()` 按 Vue 规范组合编译；只有 Rust 镜像、没有 Vue
   表的组件（如 `FormField`）由 `dump_hikari_mirror_css.py` 补齐。

## 六、风险与长期项

| 风险 | 等级 | 处置 |
| --- | --- | --- |
| ~~整树重挂在超大列表上的上限~~ | 已消除 | diff/patch 管线（§10.1.5）：1126 行弹窗 51/24ms |
| ~~上游 tairitsu 锁定 git rev `6eee0482`（vendored）~~ **已改为 crates.io 0.6.0**（2026-12-04） | 低 | 三组件同一张 lockfile 图（tairitsu 0.6.0 + hikari git rev `25fd33c3`）；glue 来源记录在 `plugin/wasm/glue/SOURCE.txt`，升级=显式重跑 vendor 流程并同步三份 `Cargo.toml` |
| npm glue 与组件不同源时构建期查不出（对账只核函数名） | 中 | 回调参数形状只有浏览器首次回调才暴露（§11.2）；`glue/SOURCE.txt` 让漂移可见，capprobe 与对等用例在 CI 兜底 |
| ~~diff 基线与活 DOM 无对账~~ | 已消除 | reconcile 守卫（#128）：子数漂移自动发现 + 原位修复，实测注入漂移可自愈 |
| 效果编辑器 hooks/params 为 JSON 文本框 | 低 | 服务端严格校验兜底，错误原因透出到弹窗 |
| Discuz 论坛主题对 `#app` 容器的样式干扰 | 低 | 现双前端已同壳运行多月，未见冲突 |
| Dioxus 版退役后 `plugin/wasm/` 目录 | 信息 | 确认稳定一个版本周期后可删除 |

## 七、建议路径

1. ~~**现在**：双前端继续并存~~ **已完成**：`feat/tairitsu-battle-polish` 全量
   合入 master（2026-11-25），admin2 八路由 + UX 对等落地
1. ~~**短期**：完成 Firefox/Safari 抽测 → 翻转默认~~ **已完成（2026-11-25）**：
   三引擎冒烟全 PASS 后翻转默认（tairitsu 为默认，`&ui=v1` 逃生），
   进入观察期（建议覆盖一个版本周期）
1. **之后**：确认无回滚需求后，删除 Dioxus 前端与 `plugin/wasm/`，目录归一

## 附：研判依据索引

- 功能实测：本会话各切片验收记录（PR #104 描述含 17 个切片的逐项验证摘要）
- 性能数据：`zcode-perf.mjs` / `zcode-bturn.mjs` 实测（数据见上表）
- 操作对账方法：枚举 Dioxus 全部服务端 action（含 `direct_actions`）逐一比对
- 上游修复：celestia-island/tairitsu#124（已合入）、#125（已合入）
