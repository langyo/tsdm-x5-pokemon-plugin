//! 后台外壳：hikari 的 `AdminShell`（文档模式）+ `AdminHeader` + `NavSidebar`
//! + 状态栏 + Toast 宿主。
//!
//! 与 shittim-chest 的 `AdminLayout`、ayane 的 `ShellLayout` 是同一种壳——壳
//! 独占整个视口（后台是独立页面，见 `plugin/admin_v2.inc.php`）：
//!
//! ```text
//! AdminShell                        = hikari FaceShell，文档模式（内容区自带滚动）
//!   ├─ header    AdminHeader        标题 = 当前页；右上翼 = 当前页登记的页头动作
//!   │                               （见 [`PageActions`]）；头像菜单：返回论坛 /
//!   │                               宠物中心 / 退出
//!   ├─ sidebar   NavSidebar         八个数据页，一行一条路由
//!   ├─ content   当前页
//!   ├─ footer    状态栏             左区：身份与版本 · 同步指示灯
//!   └─ overlays  头像下拉的遮罩、弹窗、Toast
//! ```
//!
//! hikari 的壳组件自己不存状态（`FaceShell` / `AdminHeader` 头注的
//! STATE CONTRACT）：抽屉开合、头像下拉、视口宽度全是受控 props，由
//! [`ShellState`] 持有，这里只做两件事——把状态映射成 props、把回调写回状态。
//!
//! 桌面 / 移动由 `viewport_width` 对 `MOBILE_BREAKPOINT` 决定：桌面挂侧栏 +
//! 头像下拉；移动端侧栏进抽屉（`mobile_open`），头像变成抽屉的开关，账号
//! 菜单挪到抽屉底部的 `user_panel`——与 shittim-chest 的两张脸一致。

// rsx! 的子节点位置上，VNode 要走 `..vec![node]` 展开，函数调用式组件
// （`{NavItem(NavItemProps { .. })}`）要带花括号；纯标识符裸写会被当成属性。
// 后台的图标全部是 `crate::lucide` 的描边 SVG（与 Dioxus 版同一份路径数据），
// 不用 hikari 的 MDI 填充字形。

use crate::lucide::LucideIcon;
use hikari_components::feedback::popover::PopoverAnchorRect;
use hikari_components::{
    admin_header_avatar_initial, status_bar_tag_classes, AdminHeader, AdminHeaderAvatarAction,
    AdminHeaderGroup, AdminHeaderProps, AdminShell, AdminShellProps, Badge, BadgeProps, BadgeSize,
    BadgeVariant, NavItem, NavItemProps, StatusBarConnection,
};
use tairitsu_macros::rsx;
use tairitsu_vdom::{EventHandler, VNode, VText};

use crate::state::{AdminRoute, AppState, MenuAnchor, ShellState};
use tairitsu_web::wit_platform::wasm_impl::bindings::tairitsu_browser::full::location;

/// hikari 壳的桌面 / 移动分界（`FaceShell` 的 `mobile_breakpoint` 默认值）。
const MOBILE_BREAKPOINT: f64 = 1024.0;

fn is_desktop(viewport_width: f64) -> bool {
    // 0 = 尚未测量：按桌面渲染，首帧不闪抽屉（hikari `face_shell_is_desktop`）。
    viewport_width <= 0.0 || viewport_width >= MOBILE_BREAKPOINT
}

fn go(url: &str) {
    location::set_href(url);
}

// ---------------------------------------------------------------------------
// 页头动作（hikari useActionBar 的受控版）
// ---------------------------------------------------------------------------

/// 页头动作的用途。hikari 的页面不直接往页头里塞按钮，而是按用途登记，页头按
/// 固定的次序排（hikari `docs/en/design/page-chrome.md`）：
/// `[create][filter][search][refresh][window]`，登记的先后不影响位置。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageActionSlot {
    /// 页面的新建动作：右上角的加号，排在刷新左边。
    Create,
    /// 筛选的开关。
    Filter,
    /// 搜索的开关。
    Search,
    /// 刷新。
    Refresh,
    /// 打开二级窗口的入口。
    Window,
}

impl PageActionSlot {
    /// 次序，小的在左。
    fn rank(self) -> u8 {
        match self {
            PageActionSlot::Create => 0,
            PageActionSlot::Filter => 1,
            PageActionSlot::Search => 2,
            PageActionSlot::Refresh => 3,
            PageActionSlot::Window => 4,
        }
    }
}

/// 一个页面登记给壳的页头动作。Vue 里是 provide/inject 的 `useActionBar()`
/// （页面在 setup 里登记、离开时自动清掉）；tairitsu 没有这条通道，改成受控
/// 的：页面渲染时把动作随正文一起交回来（[`PageView`]），壳按用途排好交给
/// 页头。
#[derive(Default)]
pub struct PageActions {
    canonical: Vec<(PageActionSlot, VNode)>,
    /// 不在规范用途里的动作：排在规范区之后，先登记的在最右、后登记的往左
    /// 挤——规范区的位置永远不被挤动。
    customs: Vec<VNode>,
}

impl PageActions {
    /// 登记一个规范用途的动作。
    pub fn add(&mut self, slot: PageActionSlot, action: VNode) {
        self.canonical.push((slot, action));
    }

    /// 登记一个自定义动作（见 [`PageActions::customs`]）。
    pub fn custom(&mut self, action: VNode) {
        self.customs.push(action);
    }

    /// 排好次序的页头动作，交给 `AdminHeaderProps::header_actions`。
    pub fn into_header_actions(self) -> Vec<VNode> {
        let mut canonical = self.canonical;
        canonical.sort_by_key(|(slot, _)| slot.rank());
        canonical
            .into_iter()
            .map(|(_, action)| action)
            .chain(self.customs.into_iter().rev())
            .collect()
    }
}

/// 一页的渲染结果：正文交给壳的内容区，页头动作交给壳的页头。
pub struct PageView {
    pub content: VNode,
    pub actions: PageActions,
}

impl PageView {
    /// 没有页头动作的一页。
    pub fn content(content: VNode) -> Self {
        Self {
            content,
            actions: PageActions::default(),
        }
    }

    /// 正文与页头动作。
    pub fn with_actions(content: VNode, actions: PageActions) -> Self {
        Self { content, actions }
    }
}

// ---------------------------------------------------------------------------
// 导航
// ---------------------------------------------------------------------------

/// 侧栏一行 = 一条路由。Dioxus 版的侧栏是纯文字按钮（`layout.rs` 的
/// `button { "{label}" }`，没有图标），这里对齐它：不带图标槽。
fn nav_rows() -> [AdminRoute; 8] {
    [
        AdminRoute::GlobalConfig,
        AdminRoute::PokemonData,
        AdminRoute::ItemData,
        AdminRoute::MapData,
        AdminRoute::UserData,
        AdminRoute::EvolutionData,
        AdminRoute::SkillType,
        AdminRoute::EffectData,
    ]
}

/// 导航行的 testid（对齐 Dioxus `AdminLayout`：效果管理 `nav-effects`、
/// 技能数据 `nav-skills`、其余 `nav-admin`——后者一页里有六个，验收脚本只
/// 用前两个，这里也只给前两个挂，免得 `getByTestId` 撞上重复）。
fn nav_testid(route: AdminRoute) -> Option<&'static str> {
    match route {
        AdminRoute::EffectData => Some("nav-effects"),
        AdminRoute::SkillType => Some("nav-skills"),
        _ => None,
    }
}

/// 侧栏面板：`nav > NavItem`（一行一条路由，与 hikari `NavSidebar` 同一
/// DOM 契约——`NavSidebar` 自己只是对 `NavItem` 的一层循环，而 `NavItem`
/// 不收 testid，带 testid 的两行外面多包一层 div）。
fn sidebar(state: &AppState) -> VNode {
    let current = state.route.get();
    let busy = state.busy.get();
    let rows: Vec<VNode> = nav_rows()
        .into_iter()
        .map(|route| {
            let nav_state = state.clone();
            let label = route.title().to_string();
            let row = NavItem(NavItemProps {
                active: route == current,
                disabled: busy,
                // Dioxus 的侧栏没有图标；槽位留空，让标签对齐。
                icon_slot: None,
                children: rsx! {
                    span { class: "s-nav-item-content",
                        span { class: "s-nav-item-label", "{label}" }
                    }
                },
                onclick: Some(EventHandler::new(
                    move |_event: tairitsu_vdom::MouseEvent| {
                        crate::pages::switch_route(&nav_state, route);
                        // 移动端：选中一条即收起抽屉（桌面端这个标志无人读）。
                        nav_state.shell.mobile_open.inner().set(false);
                        crate::request_remount();
                    },
                )),
                ..Default::default()
            });
            match nav_testid(route) {
                Some(testid) => rsx! {
                    div { class: "admin-nav-testid", "data-testid": testid, ..vec![row] }
                },
                None => row,
            }
        })
        .collect();
    // 侧栏是一个滚动区，按 hikari 覆盖式滚动条的宿主约定包两层：外层只管定位
    // （轨道挂它末尾），内层滚动。导航条再短也不会滚，但窄高的窗口里会。
    rsx! {
        div { class: "admin-nav-panel", "data-hk-scroll": "true",
            div { class: "admin-nav-panel__scroll", "data-hk-scroll-viewport": "true",
                nav { class: "admin-nav", ..rows }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 账号菜单
// ---------------------------------------------------------------------------

/// 一行账号菜单项，沿用 hikari `HkMenu` 的行语法
/// （`button.hk-menu-row > span.hk-menu-item-icon + span.hk-menu-label`），
/// 头像下拉与移动端抽屉共用。
fn menu_row(
    icon: LucideIcon,
    label: &'static str,
    danger: bool,
    on_pick: impl Fn() + 'static,
) -> VNode {
    rsx! {
        // hikari Menu 的行节点就是 button.hk-menu-row（Vue 的 HkMenuItem 同款 DOM），
        // 不是自搓按钮：外观由 hikari 的 menu 表给。
        button {
            "type": "button",
            class: "hk-menu-row",
            "data-danger": if danger { Some("true") } else { None },
            onclick: move |event: tairitsu_vdom::MouseEvent| {
                event.stop_propagation();
                on_pick();
            },
            span {
                class: "hk-menu-item-icon",
                {crate::lucide::lucide(icon, 16, "")}
            }
            span { class: "hk-menu-label", "{label}" }
        }
    }
}

/// 账号菜单的四个去处，点了即整页跳转。`in_drawer` 只决定跳走之前先收起
/// 哪一面——下拉里收下拉，抽屉里合抽屉。
fn account_rows(state: &AppState, in_drawer: bool) -> Vec<VNode> {
    let boot = state.shell.boot.clone();
    let leave = |url: String, shell: ShellState| {
        move || {
            if in_drawer {
                shell.mobile_open.inner().set(false);
            } else {
                shell.user_menu_open.inner().set(false);
            }
            crate::request_remount();
            go(&url);
        }
    };
    let shell = state.shell.clone();
    vec![
        menu_row(
            LucideIcon::ExternalLink,
            "返回论坛",
            false,
            leave(boot.forum_url.clone(), shell.clone()),
        ),
        menu_row(
            LucideIcon::House,
            "宠物中心",
            false,
            leave(boot.game_url.clone(), shell.clone()),
        ),
        menu_row(
            LucideIcon::LogOut,
            "退出登录",
            true,
            leave(boot.logout_url.clone(), shell.clone()),
        ),
    ]
}

/// 身份块（头像 + 用户名 + 用户组），与 `AdminHeader` 下拉顶部的同一套
/// 标记；抽屉里没有那个下拉，由宿主自己渲染一份。
fn identity_block(state: &AppState) -> VNode {
    let boot = state.shell.boot.clone();
    let group = boot.user_group.clone();
    let name = boot.user_name.clone();
    let avatar = boot.avatar.clone();
    let failed = state.shell.avatar_failed.get();
    let show_img = !avatar.is_empty() && !failed;
    let initial = admin_header_avatar_initial(&name);
    let badge = if group.is_empty() {
        VNode::empty()
    } else {
        Badge(BadgeProps {
            variant: BadgeVariant::Primary,
            size: BadgeSize::Sm,
            children: VNode::Text(VText::new(group.as_str())),
            ..Default::default()
        })
    };
    rsx! {
        div { class: "s-user-header s-user-header--profile",
            span { class: "s-user-avatar-chip", "aria-hidden": "true",
                if show_img {
                    img { class: "s-user-avatar-img", src: avatar, alt: "" }
                } else {
                    span { class: "s-user-avatar", "{initial}" }
                }
            }
            div { class: "s-user-header-body",
                div { class: "s-user-header-name", "{name}" }
                div { class: "s-user-header-groups", ..vec![badge] }
            }
        }
    }
}

/// 移动端抽屉底部的账号区：身份块 + 菜单行（Vue 的 `userPanel` 槽）。
fn user_panel(state: &AppState) -> VNode {
    let rows = account_rows(state, true);
    let identity = identity_block(state);
    rsx! {
        div { class: "admin-drawer-user",
            div { class: "hk-menu-slot hk-menu-slot--head", ..vec![identity] }
            div { class: "hk-menu-level", "role": "menu", ..rows }
        }
    }
}

fn close_menu(shell: &ShellState) {
    shell.user_menu_open.inner().set(false);
    crate::request_remount();
}

fn open_drawer(shell: &ShellState) {
    shell.mobile_open.inner().set(true);
    crate::request_remount();
}

/// 打开下拉前量一次头像按钮的矩形：hikari 的下拉是 `position: fixed`，
/// 锚点由宿主给（`AdminHeaderProps::menu_anchor`），没有锚点就只能贴在
/// 头部左缘。
fn measure_avatar_anchor() -> Option<MenuAnchor> {
    crate::hk::measure(".s-admin-header-avatar")
}

fn set_menu_open(shell: &ShellState, open: bool) {
    if open {
        shell.menu_anchor.inner().set(measure_avatar_anchor());
    }
    shell.user_menu_open.inner().set(open);
    crate::request_remount();
}

/// 页头 chrome 的尺寸档（hikari `useChromeActionSize`）：宽屏（≥1024）32，
/// 窄屏 28。页头右上角的图标按钮全走这一档，混一个别的尺寸进去就像换了
/// 一族按钮。
pub fn chrome_action_size(viewport_width: f64) -> hikari_components::IconButtonSize {
    if is_desktop(viewport_width) {
        hikari_components::IconButtonSize::S32
    } else {
        hikari_components::IconButtonSize::S28
    }
}

/// 头部：标题 = 当前页（「我在哪」，不是「我是谁」——身份在头像菜单里）；
/// 右上翼是当前页登记的页头动作（`header_actions`，壳已按用途排好）。
/// 下拉里的菜单行由宿主给（`user_menu` 覆盖内置行：hikari 内置的是头像
/// 编辑 / 语言 / 退出，这里要的是论坛侧的四个去处）。
fn header(state: &AppState, desktop: bool, header_actions: Vec<VNode>) -> VNode {
    let sh = state.shell.clone();
    let boot = sh.boot.clone();
    let group = boot.user_group.clone();

    let hamburger_state = sh.clone();
    let drawer_avatar_state = sh.clone();
    let menu_state = sh.clone();
    let avatar_error_state = sh.clone();
    let menu_avatar_error_state = sh.clone();

    let rows = account_rows(state, false);
    let user_menu = rsx! {
        div { class: "hk-menu-level", "role": "menu", ..rows }
    };

    AdminHeader(AdminHeaderProps {
        title: if desktop {
            state.route.get().title().to_string()
        } else {
            String::new()
        },
        compact: !desktop,
        show_hamburger: !desktop,
        on_hamburger: Some(EventHandler::new(move |_event: ()| {
            open_drawer(&hamburger_state);
        })),
        username: boot.user_name.clone(),
        avatar_url: boot.avatar.clone(),
        user_groups: if group.is_empty() {
            Vec::new()
        } else {
            vec![AdminHeaderGroup {
                id: "staff".to_string(),
                name: group,
            }]
        },
        avatar_action: if desktop {
            AdminHeaderAvatarAction::Menu
        } else {
            AdminHeaderAvatarAction::Drawer
        },
        avatar_trigger_label: Some("账号菜单".to_string()),
        avatar_failed: sh.avatar_failed.get(),
        on_avatar_error: Some(EventHandler::new(move |_event: ()| {
            avatar_error_state.avatar_failed.inner().set(true);
            crate::request_remount();
        })),
        user_menu_open: sh.user_menu_open.get() && desktop,
        menu_anchor: sh.menu_anchor.get().map(|anchor| PopoverAnchorRect {
            x: anchor.x,
            y: anchor.y,
            width: anchor.width,
            height: anchor.height,
        }),
        on_avatar_click: Some(EventHandler::new(move |_event: ()| {
            open_drawer(&drawer_avatar_state);
        })),
        on_user_menu_change: Some(EventHandler::new(move |open: bool| {
            set_menu_open(&menu_state, open);
        })),
        on_menu_avatar_error: Some(EventHandler::new(move |_event: ()| {
            menu_avatar_error_state.avatar_failed.inner().set(true);
            crate::request_remount();
        })),
        user_menu: Some(user_menu),
        header_actions,
        ..Default::default()
    })
}

// ---------------------------------------------------------------------------
// 状态栏
// ---------------------------------------------------------------------------

/// 同步指示灯此刻的连接态与状态词。在途 → 黄；上一次没到达服务器、或登录
/// 已过期 → 红；其余绿。全局配置页有还没保存的改动时也算没同步上：服务器上
/// 还不是这一份，等它保存。
fn sync_mode(state: &AppState) -> (StatusBarConnection, &'static str) {
    use crate::state::SyncState;
    if crate::api::session_lost() {
        return (StatusBarConnection::Disconnected, "登录已过期");
    }
    match crate::state::sync_state() {
        SyncState::Syncing => (StatusBarConnection::Connecting, "正在同步"),
        SyncState::Lost => (StatusBarConnection::Disconnected, "同步中断"),
        SyncState::Synced => {
            let config_pending =
                state.route.get() == AdminRoute::GlobalConfig && state.config.is_dirty();
            if config_pending {
                (StatusBarConnection::Connecting, "有未保存修改")
            } else {
                (StatusBarConnection::Connected, "已同步")
            }
        }
    }
}

/// 同步指示灯：hikari 状态栏的信号灯语法——`s-status-bar-tag` 里一枚圆点 +
/// 状态词。灯色取自 `StatusBarConnection::dot_color`，类名（在途时的黄色呼吸
/// 底色、恢复时的那一次绿闪）由 hikari 的 `status_bar_tag_classes` 给。
fn sync_tag(state: &AppState) -> VNode {
    let (mode, label) = sync_mode(state);
    let classes = status_bar_tag_classes(mode, crate::state::sync_recovered());
    let dot = format!("background:{}", mode.dot_color());
    let tip = match mode {
        StatusBarConnection::Connected => "与服务器已同步",
        StatusBarConnection::Connecting => "还没和服务器同步上：有请求在途，或有改动没保存",
        _ => "与服务器失去同步：上一次请求没有到达，下一次成功后恢复",
    };
    let mode_token = mode.as_str();
    rsx! {
        span {
            class: classes.as_str(),
            style: "cursor:default",
            "data-test-adm-sync": mode_token,
            title: tip,
            span { class: "s-status-bar-dot", style: dot.as_str() }
            span { class: "s-status-bar-tag-value", "{label}" }
        }
    }
}

/// 状态栏。带子本身由 `FaceShell` 渲染（`footer.s-status-bar`），这里按 hikari
/// `ConnectionStatus` 的分区填：左区是身份与版本、同步指示灯；中、右两区
/// 留给以后。
fn status_footer(state: &AppState) -> VNode {
    let boot = state.shell.boot.clone();
    let version = if boot.plugin_version.is_empty() {
        String::new()
    } else {
        format!("v{}", boot.plugin_version)
    };
    let brand_tip = format!("{} · 宠物插件后台", boot.site_name);
    // 身份胶囊：hikari StatusBar 的胶囊语法（标签 + 版本格），没有灯——它说的是
    // 「这是什么」，「现在怎样」归旁边的同步灯。点不出详情卡，不做按钮。
    let brand = rsx! {
        span {
            class: "s-status-bar-tag",
            style: "cursor:default",
            title: brand_tip.as_str(),
            span { class: "s-status-bar-tag-value",
                span { class: "s-status-bar-tag-label", "宠物插件后台" }
                if !version.is_empty() {
                    span { class: "s-status-bar-version", title: version.as_str(),
                        span { class: "s-status-bar-version__static", "{version}" }
                    }
                }
            }
        }
    };
    let left = rsx! {
        div { class: "s-status-bar-left", ..vec![brand, sync_tag(state)] }
    };
    let center = rsx! {
        div { class: "s-status-bar-center" }
    };
    VNode::Fragment(vec![left, center])
}

// ---------------------------------------------------------------------------
// 外壳
// ---------------------------------------------------------------------------

/// 把当前页与浮层装进壳。`page` 是页面交回的正文与页头动作，`overlays` 是浮在
/// 壳之上的弹窗（各页的编辑器、删除确认）。
pub fn render(state: &AppState, page: PageView, mut overlays: Vec<VNode>) -> VNode {
    let sh = state.shell.clone();
    let desktop = is_desktop(sh.viewport_width.get());
    let header_actions = page.actions.into_header_actions();

    // 头像下拉打开时铺一层透明遮罩：点到别处即收起。hikari 的下拉没有
    // 「点外部关闭」引擎（见 AdminHeader 头注），这一步留给宿主；层级压在
    // 头部之下，所以头部自己的控件照常可点。
    if desktop && sh.user_menu_open.get() {
        let backdrop_state = sh.clone();
        overlays.insert(
            0,
            rsx! {
                div {
                    class: "admin-menu-backdrop",
                    "data-test-adm-menu-backdrop": "1",
                    onclick: move |_| close_menu(&backdrop_state),
                }
            },
        );
    }
    // 提示栈与全屏忙遮罩（Dioxus `AdminToastProvider` / `AdminLayout` 的 busy
    // 分支）：压在其余浮层之上。
    overlays.push(crate::hk::toast_host());
    if state.busy.get() {
        overlays.push(crate::hk::fullscreen_overlay());
    }

    let mobile_state = sh.clone();
    AdminShell(AdminShellProps {
        viewport_width: sh.viewport_width.get(),
        mobile_open: sh.mobile_open.get(),
        nav_title: Some("宠物插件后台".to_string()),
        // 桌面侧栏不折叠成图标栏：折叠要宿主自己实现悬停 peek 状态机
        // （见 FaceShell 头注），先按 ayane 的做法保持展开。
        sidebar_collapsible: false,
        sidebar_width: "224px".to_string(),
        header: Some(header(state, desktop, header_actions)),
        sidebar: Some(sidebar(state)),
        user_panel: Some(user_panel(state)),
        content: page.content,
        footer: Some(status_footer(state)),
        on_mobile_open_change: Some(EventHandler::new(move |open: bool| {
            mobile_state.mobile_open.inner().set(open);
            crate::request_remount();
        })),
        overlays: Some(VNode::Fragment(overlays)),
        ..Default::default()
    })
}
