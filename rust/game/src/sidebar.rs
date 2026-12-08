//! 右侧边栏（对齐 Dioxus 版 `components/layout/sidebar.rs`）。
//!
//! 三张卡：
//! - trainer 卡：头像 / 强度勋章 / 名字 / 金币与战绩 chip / 徽章按钮 /
//!   管理员可见的「后台管理」入口（旧版就在这里，不在顶部导航）。
//! - 宠物卡：携带宠物 2×3 迷你格 + 去仓库的箭头。
//! - 背包卡：四个分类迷你块（数量取自 inventory_stats）+ 去背包的箭头。

use hikari_components::{Button, ButtonProps};
use std::rc::Rc;

use tairitsu_macros::{component, rsx};
use tairitsu_vdom::VNode;

use crate::app_state::AppState;
use crate::icon::{Icon, IconName, IconProps};
use crate::state::{PokemonBasic, ToastKind, UserProfile};
use crate::toast;

fn avatar_url(uid: u64) -> String {
    format!("plugin.php?id=pokemon:pokemon&endpoint=avatar&uid={uid}&size=middle")
}

/// 背包分类件数与宠物列表与页面无关（旧版挂在 Layout 上：`use_inventory_state`
/// / `use_pokemon_state`），进主界面时装一次。
pub fn ensure_loaded(state: &AppState) {
    if state.center.pokemons.get().is_none() {
        crate::refresh::pokemon_list(state);
    }
    if state.sidebar.bag_counts.get().is_none() {
        load_bag_counts(state);
    }
}

/// 侧栏挂着时才读徽章状态（旧版 `use_resource` 在 Sidebar 组件里：首页没有
/// 侧栏，不读；换到别的页面侧栏不卸载，也不重读）。读失败只提示，按钮保持
/// 「加载徽章状态...」，点「刷新徽章」可以重新拿到状态。
pub fn ensure_badge_loaded(state: &AppState) {
    if state.sidebar.badge_requested.get() {
        return;
    }
    state.sidebar.badge_requested.set(true);
    let st = state.clone();
    let revision = st.sidebar.badge_revision.get();
    crate::api::badge_status(Box::new(move |result| {
        // 期间刷新 / 切换过徽章：这次读取已经过时，不采纳。
        if st.sidebar.badge_revision.get() != revision {
            return;
        }
        match &result {
            Ok(status) => st.sidebar.badge_hidden.inner().set(Some(Ok(status.hidden))),
            Err(e) => toast::show(
                ToastKind::Error,
                format!("徽章状态加载失败，请点击刷新徽章重试: {e}"),
            ),
        }
        crate::request_remount();
    }));
}

fn load_bag_counts(state: &AppState) {
    let st = state.clone();
    crate::api::inventory_stats(Box::new(move |result| {
        st.sidebar.bag_counts.inner().set(Some(result));
        crate::request_remount();
    }));
}

/// 重拉背包小格的数量（旧版 `refresh_inventory_state`）：买入、用道具、战斗
/// 动作之后调，入口统一在 `crate::refresh::bag_counts`。
pub fn refresh_bag_counts(state: &AppState) {
    load_bag_counts(state);
}

/// 侧栏挂载（旧版 Sidebar 组件挂载：首页没有侧栏，从首页切到别的页面时
/// 重新挂载）：徽章状态回到「未知」并重读一次。
pub fn on_mount(state: &AppState) {
    state.sidebar.badge_hidden.inner().set(None);
    state.sidebar.badge_requested.set(false);
}

/// 刷新帖子徽章（旧版 `refresh_badge`：hide=false 重新同步并显示）。进行中
/// 的请求挡住重复点击；每次发起都递增代数，挂载时那次读取回来就不采纳。
pub fn refresh_badge(state: &AppState) {
    let bar = &state.sidebar;
    if bar.badge_busy.get() {
        return;
    }
    bar.badge_busy.inner().set(true);
    bar.badge_revision.set(bar.badge_revision.get() + 1);
    let st = state.clone();
    crate::request_remount();
    crate::api::refresh_forum_badge(
        false,
        Box::new(move |result| {
            match result {
                Ok(status) => {
                    st.sidebar.badge_hidden.inner().set(Some(Ok(status.hidden)));
                    toast::show(ToastKind::Success, "帖子徽章已刷新");
                }
                Err(e) => toast::show_error(format!("刷新失败: {e}")),
            }
            st.sidebar.badge_busy.inner().set(false);
            crate::request_remount();
        }),
    );
}

/// 切换帖子旁是否显示携带的宠物（旧版 `toggle_badge_visibility`）：隐藏 =
/// 清空徽章数据，显示 = 重新同步。状态还不知道（挂载时的读取没回来）时不动；
/// 保存失败把状态拨回目标的反面，提示错误。
pub fn toggle_badge(state: &AppState) {
    let bar = &state.sidebar;
    let Some(Ok(hidden)) = bar.badge_hidden.get() else {
        return;
    };
    if bar.badge_busy.get() {
        return;
    }
    bar.badge_busy.inner().set(true);
    bar.badge_revision.set(bar.badge_revision.get() + 1);
    let target_hidden = !hidden;
    let st = state.clone();
    crate::request_remount();
    crate::api::refresh_forum_badge(
        target_hidden,
        Box::new(move |result| {
            match result {
                Ok(status) => {
                    st.sidebar.badge_hidden.inner().set(Some(Ok(status.hidden)));
                    toast::show(
                        ToastKind::Success,
                        if status.hidden {
                            "帖子徽章已隐藏"
                        } else {
                            "帖子徽章已显示"
                        },
                    );
                }
                Err(e) => {
                    st.sidebar
                        .badge_hidden
                        .inner()
                        .set(Some(Ok(!target_hidden)));
                    toast::show_error(format!("操作失败: {e}"));
                }
            }
            st.sidebar.badge_busy.inner().set(false);
            crate::request_remount();
        }),
    );
}
/// 携带中的宠物（site 1/2），最多 6 只进迷你格。
fn team(state: &AppState) -> Vec<PokemonBasic> {
    state
        .center
        .pokemons
        .get()
        .and_then(|r| r.ok())
        .map(|list| {
            list.into_iter()
                .filter(|p| p.site == 1 || p.site == 2)
                .take(6)
                .collect()
        })
        .unwrap_or_default()
}

/// 迷你格点击：战斗中开换宠弹窗；否则选中该宠物并跳转（对齐旧版）。
fn select_slot(state: &AppState, team: &[PokemonBasic], index: usize) {
    use crate::app_state::Route;

    let in_battle = crate::battle::user_in_battle(state);
    if in_battle {
        crate::battle::open_switch_modal(state);
        return;
    }
    let Some(pm) = team.get(index) else {
        return;
    };
    let pid = pm.id;
    state.sidebar.selected_id.inner().set(Some(pid));
    // 旧版迷你格和个人中心页读的是同一个 SELECTED_POKEMON_INDEX：点格子就是
    // 选中「个人中心要显示的那只」。这边分成两个信号，所以两处都要写。
    crate::my_pokemon::select_pokemon(state, pid);

    match state.route.get() {
        Route::MyPokemon | Route::PokemonStorage => {}
        Route::Adventure => {
            let st = state.clone();
            crate::api::set_first_pokemon(
                pid,
                Box::new(move |result| {
                    match result {
                        Ok(()) => {
                            toast::show(ToastKind::Success, "已切换操作宠物");
                            reload_team(&st);
                        }
                        Err(e) => toast::show_error(format!("切换失败: {e}")),
                    }
                    crate::request_remount();
                }),
            );
        }
        _ => {
            crate::navigate(state, Route::MyPokemon);
        }
    }
}

fn reload_team(state: &AppState) {
    crate::refresh::pokemon_list(state);
}

/// 背包分类迷你块的数据（type_id / 标签 / 图标 / tooltip）。图标是内联的 lucide
/// SVG，与旧版同一份（`IconName::Pill`…），不是物品图片。
fn bag_tiles() -> [(u64, &'static str, IconName, &'static str); 4] {
    [
        (1, "回复药", IconName::Pill, "查看回复药"),
        (2, "精灵球", IconName::Circle, "查看精灵球"),
        (3, "进化石", IconName::Gem, "查看进化石"),
        (4, "强化", IconName::Zap, "查看强化道具"),
    ]
}

#[component]
pub fn Sidebar(state: Box<AppState>) -> VNode {
    let state = &*state;
    let profile = state.sidebar.profile.get().and_then(|r| r.ok());
    let Some(profile) = profile else {
        return VNode::empty();
    };
    let team = team(state);
    // 高亮的格子：战斗里是在场的那只（旧版按 my_pokemon.instance_id 找），
    // 平时是用户点选的那只。
    let active_id = match state.battle.scene.get() {
        Some(Some(ref scene)) if crate::battle::user_in_battle(state) => {
            Some(scene.my_pokemon.instance_id)
        }
        _ => state.sidebar.selected_id.get(),
    };

    // 点击迷你格：先把 team 摘出来给闭包（'static）。
    let team_for_click: Rc<Vec<PokemonBasic>> = Rc::new(team.clone());
    let click_state = state.clone();
    let on_select: Rc<dyn Fn(usize)> = Rc::new(move |index| {
        select_slot(&click_state, &team_for_click, index);
    });
    // 悬浮态：信号不跨渲染保留，显隐挂在 sidebar.hover_slot 上。
    let hover_slot = state.sidebar.hover_slot.get();
    let hover_state = state.clone();
    let set_hover: Rc<dyn Fn(Option<usize>)> = Rc::new(move |slot| {
        hover_state.sidebar.hover_slot.inner().set(slot);
        crate::request_remount();
    });

    let trainer = trainer_card(state, &profile);
    let pets = pets_card(state, &team, active_id, hover_slot, set_hover, on_select);
    let bag = bag_card(state);

    rsx! {
        aside { class: "app-sidebar",
            ..vec![trainer, pets, bag]
        }
    }
}

fn trainer_card(state: &AppState, profile: &UserProfile) -> VNode {
    let username = profile.username.clone();
    let alt = username.clone();
    let avatar = avatar_url(profile.uid);
    let money = profile.money.to_string();
    let record = format!("{}/{}", profile.wins, profile.losses);
    let strength = profile.strength_level.to_string();
    let is_admin = profile.is_admin;

    let busy = state.sidebar.badge_busy.get();
    let known = state.sidebar.badge_hidden.get();
    // 旧版：状态未知（挂载时的读取还没回来）时按钮禁用并显示「加载徽章状态...」。
    let toggle_label = match &known {
        Some(Ok(true)) => "显示宠物".to_string(),
        Some(Ok(false)) => "隐藏宠物".to_string(),
        _ => "加载徽章状态...".to_string(),
    };
    let toggle_disabled = busy || !matches!(known, Some(Ok(_)));

    let refresh_state = state.clone();
    let toggle_state = state.clone();
    let refresh_label = if busy { "刷新中..." } else { "刷新徽章" };

    rsx! {
        div { class: "sidebar-card",
            div { class: "sidebar-card-body",
                div { class: "trainer-profile",
                    div { class: "trainer-avatar",
                        img { src: avatar, alt: alt }
                        div { class: "strength-medal",
                            span { class: "medal-value", "{strength}" }
                        }
                    }
                    div { class: "trainer-info",
                        div { class: "trainer-left",
                            div { class: "trainer-name-row",
                                div { class: "trainer-name", "{username}" }
                            }
                            div { class: "trainer-stats-row",
                                span { class: "stat-chip",
                                    // 与旧版同一份 lucide 路径（IconName::Coins / Swords）。
                                    {Icon(IconProps {
                                        name: Some(IconName::Coins),
                                        size: Some(12),
                                        class: Some("stat-icon".to_string()),
                                    })}
                                    "{money}"
                                }
                                span { class: "stat-chip",
                                    {Icon(IconProps {
                                        name: Some(IconName::Swords),
                                        size: Some(12),
                                        class: Some("stat-icon".to_string()),
                                    })}
                                    "{record}"
                                }
                            }
                        }
                        div { class: "trainer-right",
                            Button {
                                class: ("admin-btn badge-refresh-btn").to_string(),
                                disabled: busy,
                                onclick: crate::button::click(move || refresh_badge(&refresh_state)),
                                "{refresh_label}"
                                                        }
                            { crate::button::hooked(tairitsu_macros::rsx! { Button {
                                class: ("admin-btn badge-toggle-btn").to_string(),
                                disabled: toggle_disabled,
                                onclick: crate::button::click(move || toggle_badge(&toggle_state)),
                                "{toggle_label}"
                                                        } }, [("title", ("控制帖子旁是否显示携带的宠物").to_string())]) }
                            if is_admin {
                                a {
                                    class: "admin-btn",
                                    href: "plugin.php?id=pokemon:pokemon&index=admin",
                                    target: "_blank",
                                    rel: "noopener",
                                    "后台管理"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn pets_card(
    state: &AppState,
    team: &[PokemonBasic],
    active_id: Option<u64>,
    hover_slot: Option<usize>,
    set_hover: Rc<dyn Fn(Option<usize>)>,
    on_select: Rc<dyn Fn(usize)>,
) -> VNode {
    // 与 select_slot 同一个「在战斗里」的判断。
    let user_in_battle = crate::battle::user_in_battle(state);
    let grid = crate::mini_grid::mini_grid(
        team,
        active_id,
        user_in_battle,
        hover_slot,
        set_hover,
        on_select,
    );
    let storage_state = state.clone();
    rsx! {
        div { class: "sidebar-card",
            div { class: "sidebar-card-header",
                span { class: "sidebar-section-title", "宠物" }
                { crate::button::hooked(tairitsu_macros::rsx! { Button {
                    class: ("sidebar-arrow-btn").to_string(),
                    onclick: crate::button::click(move || {
                        crate::navigate(&storage_state, crate::app_state::Route::PokemonStorage)
                    }),
                    svg {
                        xmlns: "http://www.w3.org/2000/svg",
                        "viewBox": "0 0 24 24",
                        fill: "currentColor",
                        dangerous_inner_html: r#"<path d="M8.59 16.59L13.17 12 8.59 7.41 10 6l6 6-6 6-1.41-1.41z" />"#,
                    }
                                } }, [("title", ("宠物仓库").to_string()), ("data-test-nav", ("storage").to_string())]) }
            }
            div { class: "sidebar-card-body", ..vec![grid] }
        }
    }
}

fn bag_card(state: &AppState) -> VNode {
    let counts = state
        .sidebar
        .bag_counts
        .get()
        .and_then(|r| r.ok())
        .unwrap_or_default();
    let tiles: Vec<VNode> = bag_tiles()
        .iter()
        .map(|(type_id, label, icon, tip)| {
            let count = counts
                .iter()
                .find(|(id, _)| id == type_id)
                .map(|(_, c)| *c)
                .unwrap_or(0)
                .to_string();
            let tile_tip = tip.to_string();
            let cat = *type_id;
            let tile_state = state.clone();
            let label = *label;
            rsx! {
                div {
                    class: "bag-grid-item",
                    title: tile_tip,
                    onclick: move |_| {
                        // 旧版：只记下初始分类，不在背包页时才切过去（背包页挂载时
                        // 取用，见 inventory::on_enter）。已经在背包页时什么都不发生。
                        tile_state.inv.entry_category.set(Some(cat as u32));
                        if tile_state.route.get() != crate::app_state::Route::Inventory {
                            crate::navigate(&tile_state, crate::app_state::Route::Inventory);
                        }
                    },
                    {Icon(IconProps {
                        name: Some(*icon),
                        size: Some(16),
                        class: Some("bag-item-icon".to_string()),
                    })}
                    span { class: "bag-item-label", "{label}" }
                    span { class: "bag-count-badge", "{count}" }
                }
            }
        })
        .collect();
    let inv_state = state.clone();
    rsx! {
        div { class: "sidebar-card",
            div { class: "sidebar-card-header",
                span { class: "sidebar-section-title", "背包" }
                { crate::button::hooked(tairitsu_macros::rsx! { Button {
                    class: ("sidebar-arrow-btn").to_string(),
                    onclick: crate::button::click(move || {
                        crate::navigate(&inv_state, crate::app_state::Route::Inventory)
                    }),
                    svg {
                        xmlns: "http://www.w3.org/2000/svg",
                        "viewBox": "0 0 24 24",
                        fill: "currentColor",
                        dangerous_inner_html: r#"<path d="M8.59 16.59L13.17 12 8.59 7.41 10 6l6 6-6 6-1.41-1.41z" />"#,
                    }
                                } }, [("title", ("查看背包").to_string()), ("data-test-nav", ("inventory").to_string())]) }
            }
            div { class: "sidebar-card-body",
                div { class: "bag-grid-mini", ..tiles }
            }
        }
    }
}
