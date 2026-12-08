//! 商店页（tairitsu 版，1:1 移植自 rust/game/src/pages/shop.rs）。
//!
//! 外观与 Dioxus 版完全同名同类（.page-shop / .shop-tile / .buy-btn …），
//! 直接复用 plugin/wasm/game.css；行为对齐点：
//! - 分类切换/搜索重置回第 1 页，服务端返回总页数后把当前页夹回
//! - 悬浮详情显示在光标上方（视口内横向收拢），不遮挡价格与购买按钮
//! - 购买互斥（buying 守卫），成功/失败反馈走应用级提示（toast.rs）
//! - 战斗中整页盖遮罩、买入入口直接返回（旧版 `use_battle_state()`）
//! - 买入后刷新侧栏的金币与背包数量、买宠物后刷新宠物列表（`crate::refresh`）
//! - 分页器窗口化页码（shop_logic::windowed_pages，同算法带测试）
//!
//! 本模块只在 wasm 下编译（依赖 fetch 回调桥）。

use std::rc::Rc;

use hikari_components::{Button, ButtonProps, Input, InputProps};
use tairitsu_macros::{component, rsx};
use tairitsu_vdom::VNode;

use crate::api;
use crate::app_state::AppState;
use crate::hover_tip;
use crate::icon::{Icon, IconName, IconProps};
use crate::shop_logic::{shop_tooltip_position, windowed_entries, PagerEntry};
use crate::state::{HoverTip, ShopItem, ShopPet, ShopState, ToastKind};
use crate::toast;

/// 图片资源基础路径（对应 Dioxus 版 IMG_PATH）。
const IMG_PATH: &str = "source/plugin/pokemon/images";
/// 宠物分类哨兵：category = None 表示宠物页（与 Dioxus 版一致）。
const PET_CATEGORY: Option<u32> = None;

/// 名称筛选防抖间隔（毫秒），与 Dioxus 版 SEARCH_DEBOUNCE_MS 一致。
const SEARCH_DEBOUNCE_MS: i32 = 250;

fn categories() -> [(Option<u32>, &'static str, &'static str); 6] {
    [
        (Some(1), "回复药", "item/hp.gif"),
        (Some(2), "精灵球", "item/jlq.gif"),
        (Some(3), "进化石", "item/szs.gif"),
        (Some(4), "强化道具", "item/atkg.gif"),
        (Some(5), "装备道具", "item/zb01.gif"),
        (PET_CATEGORY, "宠物", "spm/25.gif"),
    ]
}

// ---------------------------------------------------------------------------
// 数据装载
// ---------------------------------------------------------------------------

/// 按当前状态发起列表请求。回调在 promise 线程投递，只 set 信号；
/// 服务端页数收缩时把当前页夹回并重载（对齐 Dioxus 版 use_effect）。
///
/// promise 线程的调度绕行：该线程发起的异步导入（rAF 预订）会被 jco
/// 排队且在锁损坏时永不执行（UI 冻结无报错），而同步 DOM 调用可用
/// （diag 实测）——因此回调里 set 完直接同步 flush，不等帧。
pub fn reload(state: &ShopState) {
    let keyword = state.keyword.get().trim().to_string();
    let page = state.page.get();
    let category = state.category.get();
    if category == PET_CATEGORY {
        let state = state.clone();
        api::shop_pets(
            page,
            &keyword,
            Box::new(move |result| {
                match result {
                    Ok(resp) => {
                        state.pets.inner().set(Some(Ok(resp.pets)));
                        clamp_page_silent(&state, resp.total_pages);
                    }
                    Err(e) => {
                        state.pets.inner().set(Some(Err(e)));
                    }
                }
                promise_commit(&state);
            }),
        );
    } else {
        let state = state.clone();
        api::shop_items(
            category,
            page,
            &keyword,
            Box::new(move |result| {
                match result {
                    Ok(resp) => {
                        state.items.inner().set(Some(Ok(resp.items)));
                        clamp_page_silent(&state, resp.total_pages);
                    }
                    Err(e) => {
                        state.items.inner().set(Some(Err(e)));
                    }
                }
                promise_commit(&state);
            }),
        );
    }
}

#[cfg(target_family = "wasm")]
fn promise_commit(state: &ShopState) {
    let cid = state.component_id.get() as usize;
    tairitsu_vdom::runtime::mark_dirty_deferred(cid);
    // 统一走 request_remount 的计数器写 data-flush-pending：
    // 这里若另持一个计数器，两边都从 1 起跳，观察器按「值变化」判定
    // 时同值不派发（tooltip 首次悬停实测踩中：promise 先写 1，
    // hover 再写 1，被当成无变化吞掉）。
    crate::request_remount();
}

#[cfg(not(target_family = "wasm"))]
fn promise_commit(_state: &ShopState) {}

// ---------------------------------------------------------------------------
// 动作入口（本文件组件上的 tairitsu 原生事件处理器调用；全部走事件线程，
// 可安全 mark_dirty）
// ---------------------------------------------------------------------------

pub fn select_category(state: &ShopState, cat: Option<u32>) {
    if state.buying.get() {
        return;
    }
    state.category.set(cat);
    state.page.set(1);
    reload(state);
}

pub fn goto_page(state: &ShopState, page: u32) {
    let last = state.total_pages.get().max(1) as u32;
    let page = page.clamp(1, last);
    if page == state.page.get() {
        return;
    }
    state.page.set(page);
    reload(state);
}

fn current_list(
    state: &ShopState,
) -> Option<(
    bool,
    Vec<crate::state::ShopItem>,
    Vec<crate::state::ShopPet>,
)> {
    let is_pet = state.category.get() == PET_CATEGORY;
    if is_pet {
        match state.pets.get() {
            Some(Ok(pets)) => Some((true, Vec::new(), pets)),
            _ => None,
        }
    } else {
        match state.items.get() {
            Some(Ok(items)) => Some((false, items, Vec::new())),
            _ => None,
        }
    }
}

/// 买入道具。`app` 是整个应用的状态：买入后要刷新侧栏的金币与背包数量
/// （旧版 `do_refresh`），战斗中不许买（旧版 `use_battle_state()`）。
pub fn buy_item_by_id(state: &ShopState, app: &AppState, id: u64) {
    let Some((false, items, _)) = current_list(state) else {
        return;
    };
    let Some(item) = items.iter().find(|i| i.id == id) else {
        return;
    };
    buy_item(state, app, item);
}

/// 买入宠物。成功后另刷宠物列表（旧版 `refresh_pokemon_list`）。
pub fn buy_pet_by_id(state: &ShopState, app: &AppState, id: u64) {
    let Some((true, _, pets)) = current_list(state) else {
        return;
    };
    let Some(pet) = pets.iter().find(|p| p.id == id) else {
        return;
    };
    buy_pet(state, app, pet);
}

/// 筛选提交（回车）/清除：更新关键字并重载。
pub fn reload_from_filter(state: &ShopState, value: &str) {
    state.keyword.set(value.trim().to_string());
    state.page.set(1);
    reload(state);
}

/// 纯重挂载触发（无状态变化的 UI 切换，如筛选弹层开合）。
pub fn refresh(state: &ShopState) {
    let _ = state;
    crate::request_remount();
}

pub fn viewport_size_or_default() -> (f64, f64) {
    crate::shop_logic::viewport_size().unwrap_or((1280.0, 720.0))
}

/// tooltip 估算高度（定位用，需与 .shop-tile-tooltip 的 CSS 尺寸一致）。
const ITEM_TOOLTIP_H: f64 = 130.0;
const PET_TOOLTIP_H: f64 = 190.0;

/// 指针进入瓦片：按光标位置算出提示落点，挂到应用级的悬浮提示上
/// （`crate::hover_tip`，面板由 hikari `Popover` 承接，挂在应用根部）。落点是视口
/// 坐标，提示落在光标上方——旧版把提示画在瓦片里面，瓦片悬停时带 `transform`，
/// 固定定位于是相对瓦片落位（提示掉到瓦片下方）；旧版已把提示挪到瓦片外面
/// （`ShopItemTile` 的 `.shop-tile-cell` 包一层 `display: contents`），端口挂在
/// 根部，效果相同。`content` 每次渲染时生成正文，瓦片的数据在进入那一刻拷进闭包
/// （旧版 `ShopItemTooltip { item: item.clone() }`）。
fn tooltip_enter(
    app: &AppState,
    tooltip_h: f64,
    client_x: i32,
    client_y: i32,
    content: Rc<dyn Fn() -> VNode>,
) {
    let (win_w, win_h) = viewport_size_or_default();
    let (x, y) = shop_tooltip_position(client_x as f64, client_y as f64, tooltip_h, win_w, win_h);
    hover_tip::show(
        app,
        HoverTip {
            class: "shop-tile-tooltip",
            x,
            y,
            content,
        },
    );
}

/// 指针离开瓦片：收起提示。
fn tooltip_leave(app: &AppState) {
    hover_tip::hide(app);
}

/// promise 线程版：全部走内部值写入，不触发任何调度。
fn clamp_page_silent(state: &ShopState, total_pages: usize) {
    let last = total_pages.max(1);
    state.total_pages.inner().set(last);
    if (state.page.get() as usize) > last {
        state.page.inner().set(last as u32);
    }
}

/// 购买互斥守卫（对齐 Dioxus 版 buying）。
fn buy_guarded(state: &ShopState) -> bool {
    if state.buying.get() {
        return false;
    }
    state.buying.set(true);
    true
}

fn buy_item(state: &ShopState, app: &AppState, item: &ShopItem) {
    if !item.can_buy || crate::battle::user_in_battle(app) || !buy_guarded(state) {
        return;
    }
    let name = item.name.clone();
    let state = state.clone();
    let app = app.clone();
    api::buy_item(
        item.id,
        Box::new(move |result| {
            match result {
                Ok(resp) => toast::show(
                    ToastKind::Success,
                    format!("成功购买 {name} ×1！余额: {}", resp.remaining_money),
                ),
                Err(e) => toast::show(ToastKind::Error, format!("购买失败: {e}")),
            }
            // 成败都刷新（旧版 do_refresh 在 match 之外）。货架列表不重拉：旧版的
            // 列表资源只跟分类 / 页码 / 关键字走。
            crate::refresh::profile(&app);
            crate::refresh::bag_counts(&app);
            state.buying.inner().set(false);
            crate::request_remount();
        }),
    );
}

fn buy_pet(state: &ShopState, app: &AppState, pet: &ShopPet) {
    if !pet.can_buy || crate::battle::user_in_battle(app) || !buy_guarded(state) {
        return;
    }
    let name = pet.name.clone();
    let state = state.clone();
    let app = app.clone();
    api::buy_pet(
        pet.id,
        Box::new(move |result| {
            match result {
                Ok(resp) => {
                    let location = match resp.site {
                        1 => "首位",
                        2 => "背包",
                        _ => "仓库",
                    };
                    toast::show(
                        ToastKind::Success,
                        format!(
                            "成功购买 {name}！已放入{location}，余额: {}",
                            resp.remaining_money
                        ),
                    );
                    crate::refresh::pokemon_list(&app);
                    crate::refresh::profile(&app);
                }
                Err(e) => toast::show(ToastKind::Error, format!("购买失败: {e}")),
            }
            state.buying.inner().set(false);
            crate::request_remount();
        }),
    );
}

/// 搜索防抖：每次输入重启计时器（对齐 Dioxus 版 SEARCH_DEBOUNCE_MS）。
/// 当前未使用：筛选框走 oninput 逐字重载（InputEvent.value 已是完整值），
/// 没有防抖；保留此函数备需要时接入。
/// （TimerOps 的 WitPlatform 实现是 wasm 专属，native 编不过，一并按
/// 目标门控。）
#[cfg(target_family = "wasm")]
#[allow(dead_code)]
fn debounce_reload(state: &ShopState) {
    use std::cell::Cell;
    use std::rc::Rc;
    use tairitsu_vdom::platform::TimerOps;

    thread_local! {
        static SEARCH_TIMER: Rc<Cell<Option<i32>>> = Rc::new(Cell::new(None));
    }
    SEARCH_TIMER.with(|slot| {
        let Ok(platform) = tairitsu_web::WitPlatform::new() else {
            return;
        };
        if let Some(id) = slot.get() {
            platform.clear_timeout(id);
        }
        let state = state.clone();
        let id = platform.set_timeout(Box::new(move || reload(&state)), SEARCH_DEBOUNCE_MS);
        slot.set(Some(id));
    });
}

// ---------------------------------------------------------------------------
// 组件
// ---------------------------------------------------------------------------

#[component]
pub fn Shop(state: Box<ShopState>, app: Box<AppState>) -> VNode {
    // 外面不包 ThemeProvider：旧版没有这一层，商店页里也没有依赖主题变量的
    // hikari 组件。它渲染出来的 div.hk-theme-provider 会多占一层，还会把 hikari
    // 的字体与颜色继承给整页内容。
    //
    // `app` 是整个应用的状态：战斗遮罩、买入守卫与买后刷新都要它；商店自己的
    // 列表状态仍在 `state`。
    rsx! {
        ShopCard { state: Some(state), app: Some(app) }
    }
}

#[component]
fn ShopCard(state: Box<ShopState>, app: Box<AppState>) -> VNode {
    // 首次装载即拉取（Dioxus 版由 use_resource 首次求值触发）。
    if state.items.get().is_none() && state.pets.get().is_none() {
        reload(&state);
    }

    rsx! {
        div { class: "page-shop",
            div { class: "shop-card",
                // 战斗中整页盖一层（旧版 battle-disabled-overlay）：战斗里不能用商店。
                if crate::battle::user_in_battle(&app) {
                    ..vec![crate::battle::battle_disabled_overlay("战斗中无法使用商店")]
                }
                div { class: "shop-card-header",
                    {Icon(IconProps { name: Some(IconName::Shoppingcart), size: Some(18), class: Some("header-icon".to_string()) })}
                    span { "道具商店" }
                }
                div { class: "shop-card-body",
                    CategoryBar { state: Some(state.clone()) }
                    if state.category.get() == PET_CATEGORY {
                        PetsTab { state: Some(state.clone()), app: Some(app.clone()) }
                    } else {
                        ItemsTab { state: Some(state.clone()), app: Some(app.clone()) }
                    }
                }
            }
        }
    }
}

#[component]
fn CategoryBar(state: Box<ShopState>) -> VNode {
    let cats = categories();
    let active = state.category.get();
    let buying = state.buying.get();
    let keyword = state.keyword.get();
    let has_value = !keyword.trim().is_empty();
    let filter_open = state.filter_open.get();
    let filter_class = match (has_value, filter_open) {
        (true, true) => "shop-filter-btn has-value open",
        (true, false) => "shop-filter-btn has-value",
        (false, true) => "shop-filter-btn open",
        (false, false) => "shop-filter-btn",
    };

    rsx! {
        div { class: "shop-category-bar",
            div { class: "shop-category-group",
                for i in 0..cats.len() {
                    {
                        let state = state.clone();
                        let (cat_id, cat_name, cat_icon) = cats[i];
                        let is_pet = cat_id == PET_CATEGORY;
                        let class = if active == cat_id { "category-btn active" } else { "category-btn" };
                        let img_class = if is_pet { "cat-icon-img pet-cat-icon" } else { "cat-icon-img" };
                        let img_src = format!("{IMG_PATH}/{cat_icon}");
                        // 测试钩子：回归脚本按名字/序号定位分类按钮。
                        let cat_key = cat_id.map(|n| n.to_string()).unwrap_or_else(|| "pet".to_string());
                        rsx! {
                            { crate::button::hooked(tairitsu_macros::rsx! { Button {
                                class: (class).to_string(),
                                disabled: buying,
                                onclick: crate::button::click(move || select_category(&state, cat_id)),
                                span { class: "cat-icon",
                                    img { class: img_class, src: img_src }
                                }
                                span { "{cat_name}" }
                                                        } }, [("data-test-cat", (cat_key).to_string())]) }
                        }
                    }
                }
            }
            FilterToggle { state: Some(state.clone()), filter_class: Some(filter_class.to_string()) }
        }
    }
}

#[component]
fn FilterToggle(state: Box<ShopState>, filter_class: String) -> VNode {
    let has_value = !state.keyword.get().trim().is_empty();
    let aria_expanded = if state.filter_open.get() {
        "true"
    } else {
        "false"
    };
    let toggle_state = state.clone();
    rsx! {
        div { class: "shop-filter",
            { crate::button::hooked(tairitsu_macros::rsx! { Button {
                class: (filter_class).to_string(),
                onclick: crate::button::click(move || {
                    toggle_state.filter_open.set(!toggle_state.filter_open.get());
                    refresh(&toggle_state);
                }),
                if has_value {
                    span { class: "filter-icon filter-icon-filled",
                        svg {
                            xmlns: "http://www.w3.org/2000/svg",
                            "viewBox": "0 0 24 24",
                            width: "16",
                            height: "16",
                            fill: "currentColor",
                            dangerous_inner_html: FUNNEL_PATH,
                        }
                    }
                    span { class: "filter-value-dot" }
                } else {
                    span { class: "filter-icon filter-icon-outline",
                        svg {
                            xmlns: "http://www.w3.org/2000/svg",
                            "viewBox": "0 0 24 24",
                            width: "16",
                            height: "16",
                            fill: "none",
                            stroke: "currentColor",
                            "stroke-width": "2",
                            "stroke-linejoin": "round",
                            dangerous_inner_html: FUNNEL_PATH,
                        }
                    }
                }
                        } }, [
                ("type", "button".to_string()),
                ("title", "按名称筛选商品".to_string()),
                ("aria-label", "按名称筛选商品".to_string()),
                ("aria-haspopup", "dialog".to_string()),
                ("aria-expanded", aria_expanded.to_string()),
            ]) }
            if state.filter_open.get() {
                FilterPopover { state: Some(state) }
            }
        }
    }
}

const FUNNEL_PATH: &str = r#"<path d="M3 4.5h18l-6.8 7.6v7.4l-4.4-2.4v-5L3 4.5z" />"#;

#[component]
fn FilterPopover(state: Box<ShopState>) -> VNode {
    let keyword = state.keyword.get();
    let has_value = !keyword.trim().is_empty();
    // 处理器闭包要求 'static：四个处理器各持一份状态句柄。
    let (close_state, input_state, clear_state, escape_state) =
        (state.clone(), state.clone(), state.clone(), state);
    rsx! {
        div {
            class: "shop-filter-backdrop",
            onclick: move |_| {
                close_state.filter_open.set(false);
                refresh(&close_state);
            },
        }
        div { class: "shop-filter-popover", "role": "dialog", "aria-label": "名称筛选",
            label { class: "shop-filter-label", "for": "shop-filter-input", "按名称筛选" }
            div { class: "shop-filter-row",
                // hikari `Input` 的裸形态：`oninput` 直接给整字段值（逐字即时匹配），
                // Escape 收起面板（旧版 onkeydown）；打开即聚焦（旧版 autofocus）。
                { Input(InputProps {
                    bare: true,
                    class: "shop-filter-input".to_string(),
                    input_type: Some("search".to_string()),
                    placeholder: Some("输入名称，动态匹配".to_string()),
                    model_value: keyword,
                    autocomplete: Some("off".to_string()),
                    autofocus: true,
                    attrs: vec![("id".to_string(), "shop-filter-input".to_string())],
                    oninput: Some(tairitsu_vdom::EventHandler::new(move |value: String| {
                        reload_from_filter(&input_state, &value)
                    })),
                    onkeydown: Some(tairitsu_vdom::EventHandler::new(move |e: tairitsu_vdom::KeyboardEvent| {
                        if e.key == "Escape" {
                            // 浏览器对 type=search 的 Escape 会清空输入并补发 input，
                            // 那会把筛选词一起清掉；旧版收起面板时筛选词保留。
                            e.prevent_default();
                            escape_state.filter_open.set(false);
                            refresh(&escape_state);
                        }
                    })),
                    ..Default::default()
                }) }
                if has_value {
                    { crate::button::hooked(tairitsu_macros::rsx! { Button {
                        class: ("shop-filter-clear").to_string(),
                        onclick: crate::button::click(move || reload_from_filter(&clear_state, "")),
                        {Icon(IconProps { name: Some(IconName::X), size: Some(12), class: Some("lucide-icon".to_string()) })}
                                        } }, [
                        ("id", "shop-filter-clear".to_string()),
                        ("type", "button".to_string()),
                        ("title", "清除筛选".to_string()),
                    ]) }
                }
            }
            p { class: "shop-filter-hint", "留空显示当前分类全部商品" }
        }
    }
}

#[component]
fn ItemsTab(state: Box<ShopState>, app: Box<AppState>) -> VNode {
    let data = state.items.get();
    let keyword_empty = state.keyword.get().trim().is_empty();

    match data {
        None => rsx! { div { key: "loading", class: "shop-loading", "正在加载商品..." } },
        Some(Err(e)) => rsx! { div { key: "error", class: "error-message", "{e}" } },
        Some(Ok(items)) if items.is_empty() => {
            let msg = if keyword_empty {
                "暂无商品"
            } else {
                "没有找到匹配的商品，试试其他名称或分类"
            };
            let src = format!("{IMG_PATH}/item/box.gif");
            rsx! {
                div { class: "shop-empty",
                    img { class: "empty-icon-img", src: src }
                    p { "{msg}" }
                }
            }
        }
        Some(Ok(items)) => rsx! {
            // 网格和翻页器是兄弟节点（旧版如此），不另包一层 div——多一层会让
            // `.shop-card-body > .shop-tiles-grid` 这类子选择器不再命中。rsx 的多个
            // 根节点会展开成 Fragment。
            div { class: "shop-tiles-grid",
                for item in items.iter() {
                    { rsx! { ItemTile { state: Some(state.clone()), app: Some(app.clone()), item: Some(item.clone()) } } }
                }
            }
            Paginator { state: Some(state) }
        },
    }
}

#[component]
fn PetsTab(state: Box<ShopState>, app: Box<AppState>) -> VNode {
    let data = state.pets.get();
    let keyword_empty = state.keyword.get().trim().is_empty();

    match data {
        None => rsx! { div { key: "loading", class: "shop-loading", "正在加载宠物..." } },
        Some(Err(e)) => rsx! { div { key: "error", class: "error-message", "{e}" } },
        Some(Ok(pets)) if pets.is_empty() => {
            let msg = if keyword_empty {
                "暂无可购买的宠物"
            } else {
                "没有找到匹配的宠物，试试其他名称"
            };
            let src = format!("{IMG_PATH}/item/box.gif");
            rsx! {
                div { class: "shop-empty",
                    img { class: "empty-icon-img", src: src }
                    p { "{msg}" }
                }
            }
        }
        Some(Ok(pets)) => rsx! {
            div { class: "shop-tiles-grid",
                for pet in pets.iter() {
                    { rsx! { PetTile { state: Some(state.clone()), app: Some(app.clone()), pet: Some(pet.clone()) } } }
                }
            }
            Paginator { state: Some(state) }
        },
    }
}

/// 单个商品宫格：悬浮展示详情提示（光标上方，不遮挡价格/购买按钮；面板挂在应用
/// 根部，由 `crate::hover_tip` 承接，正文见 [`item_tooltip_content`]）。
#[component]
fn ItemTile(state: Box<ShopState>, app: Box<AppState>, item: ShopItem) -> VNode {
    let img_src = format!("{IMG_PATH}/item/{}.gif", item.image);
    let buy_class = if item.can_buy {
        "buy-btn"
    } else {
        "buy-btn disabled"
    };
    let buying = state.buying.get();
    // "{ident}" 简写会移动字段，先取出字符串（i64 也无 IntoVNodeChild 实现）。
    let price = item.price.to_string();
    let name = item.name.clone();
    let title_text = item.name.clone();
    let type_name = item.type_name.clone();
    // 提示正文：数据拷进闭包，每次渲染时重新生成。
    let tip_item = item.clone();
    let tip_content: Rc<dyn Fn() -> VNode> = Rc::new(move || item_tooltip_content(&tip_item));

    // 购买入口是整块瓦片：点到瓦片内任意位置都触发购买（按钮不单独绑定）。
    let item_id = item.id;
    // 处理器闭包要求 'static：各持一份状态句柄。
    let (click_state, leave_state) = (state.clone(), state);
    let (enter_app, move_app, leave_app, click_app) = (app.clone(), app.clone(), app.clone(), app);
    // 两个事件处理器各持一份正文闭包（Rc 不是 Copy）。
    let (tip_content, move_tip_content) = (Rc::clone(&tip_content), Rc::clone(&tip_content));
    rsx! {
        div {
            class: "shop-tile",
            onclick: move |_| buy_item_by_id(&click_state, &click_app, item_id),
            // 提示跟鼠标走：mouseenter 只在进入瞬间发一次，若只按它定位，
            // 快速划入时提示会钉在进入点（鼠标已走到瓦片另一头，提示还留在
            // 瓦片外侧——实测两版皆有）。mousemove 每帧刷新落点。
            onmouseenter: move |e: tairitsu_vdom::MouseEvent| {
                tooltip_enter(
                    &enter_app,
                    ITEM_TOOLTIP_H,
                    e.client_x,
                    e.client_y,
                    Rc::clone(&tip_content),
                )
            },
            onmousemove: move |e: tairitsu_vdom::MouseEvent| {
                tooltip_enter(
                    &move_app,
                    ITEM_TOOLTIP_H,
                    e.client_x,
                    e.client_y,
                    Rc::clone(&move_tip_content),
                )
            },
            onmouseleave: move |_| tooltip_leave(&leave_app),
            div { class: "shop-tile-icon",
                img { class: "tile-icon-img", src: img_src }
            }
            div { class: "shop-tile-name", title: title_text, "{name}" }
            div { class: "shop-tile-meta",
                span { class: "item-type-badge", "{type_name}" }
            }
            div { class: "shop-tile-foot",
                div { class: "item-price",
                    {Icon(IconProps { name: Some(IconName::Coins), size: Some(12), class: Some("price-icon".to_string()) })}
                    span { class: "price-value", "{price}" }
                }
                Button {
                    class: (buy_class).to_string(),
                    disabled: !item.can_buy || buying,
                    "购买"
                                }
            }
        }
    }
}

/// 商品提示的正文（旧版 `ShopItemTooltip` 的子节点；根节点由 `crate::hover_tip`
/// 的面板充当，带 `shop-tile-tooltip` 类）。
fn item_tooltip_content(item: &ShopItem) -> VNode {
    let effect = item.effect.clone();
    let price = item.price.to_string();
    let name = item.name.clone();
    let type_name = item.type_name.clone();
    let description = item.description.clone();
    let hp = format!("回复HP +{}", effect.addhp);
    let exp = format!("经验 +{}", effect.addexp);
    let lv = format!("等级 +{}", effect.addlv);
    let mut nodes: Vec<VNode> = Vec::with_capacity(4);
    nodes.push(rsx! {
        div { class: "tile-tooltip-header",
            span { class: "tile-tooltip-name", "{name}" }
            span { class: "item-type-badge", "{type_name}" }
        }
    });
    if !description.is_empty() {
        nodes.push(rsx! {
            p { class: "tile-tooltip-desc", "{description}" }
        });
    }
    nodes.push(rsx! {
        div { class: "tile-tooltip-stats",
            if effect.addhp != 0 { span { class: "tile-tooltip-stat", "{hp}" } }
            if effect.addexp != 0 { span { class: "tile-tooltip-stat", "{exp}" } }
            if effect.addlv != 0 { span { class: "tile-tooltip-stat", "{lv}" } }
        }
    });
    // 函数调用形式：rsx 的组件形式会补一句 `..Default::default()`，而 `IconProps` 的
    // 字段这里都给了（clippy needless_update）。
    let coin = Icon(IconProps {
        name: Some(IconName::Coins),
        size: Some(14),
        class: Some("price-icon".to_string()),
    });
    nodes.push(rsx! {
        div { class: "tile-tooltip-price",
            ..vec![coin, rsx! { span { "{price}" } }]
        }
    });
    VNode::Fragment(nodes)
}

/// 单个宠物宫格：悬浮展示六维种族值提示（面板挂在应用根部，由 `crate::hover_tip`
/// 承接，正文见 [`pet_tooltip_content`]）。
#[component]
fn PetTile(state: Box<ShopState>, app: Box<AppState>, pet: ShopPet) -> VNode {
    let img_src = format!("{IMG_PATH}/spm/{}.gif", pet.id);
    let buy_class = if pet.can_buy {
        "buy-btn"
    } else {
        "buy-btn disabled"
    };
    let buying = state.buying.get();
    let has_type2 = pet
        .type_2
        .as_deref()
        .map(|t| !t.is_empty())
        .unwrap_or(false);
    let price = pet.price.to_string();
    let name = pet.name.clone();
    let title_text = pet.name.clone();
    let type_1 = pet.type_1.clone();
    let type_2 = pet.type_2.clone().unwrap_or_default();
    // 属性标签沿用彩色类型徽章（.badge.badge-type-*）：hikari `Badge` 带着旧类名
    // （`crate::badge`），第二属性非空才出。
    let mut meta_badges: Vec<VNode> = Vec::with_capacity(2);
    meta_badges.push(crate::badge::legacy(
        format!("badge badge-type-{type_1}"),
        type_1,
    ));
    if has_type2 {
        meta_badges.push(crate::badge::legacy(
            format!("badge badge-type-{type_2}"),
            type_2,
        ));
    }
    // 提示正文：数据拷进闭包，每次渲染时重新生成。
    let tip_pet = pet.clone();
    let tip_content: Rc<dyn Fn() -> VNode> = Rc::new(move || pet_tooltip_content(&tip_pet));

    // 购买入口是整块瓦片：点到瓦片内任意位置都触发购买（按钮不单独绑定）。
    let pet_id = pet.id;
    // 处理器闭包要求 'static：各持一份状态句柄。
    let (click_state, leave_state) = (state.clone(), state);
    let (enter_app, move_app, leave_app, click_app) = (app.clone(), app.clone(), app.clone(), app);
    // 两个事件处理器各持一份正文闭包（Rc 不是 Copy）。
    let (tip_content, move_tip_content) = (Rc::clone(&tip_content), Rc::clone(&tip_content));

    rsx! {
        div {
            class: "shop-tile pet-tile",
            onclick: move |_| buy_pet_by_id(&click_state, &click_app, pet_id),
            onmouseenter: move |e: tairitsu_vdom::MouseEvent| {
                tooltip_enter(
                    &enter_app,
                    PET_TOOLTIP_H,
                    e.client_x,
                    e.client_y,
                    Rc::clone(&tip_content),
                )
            },
            // 同商品瓦片：提示跟鼠标走，不钉在进入点。
            onmousemove: move |e: tairitsu_vdom::MouseEvent| {
                tooltip_enter(
                    &move_app,
                    PET_TOOLTIP_H,
                    e.client_x,
                    e.client_y,
                    Rc::clone(&move_tip_content),
                )
            },
            onmouseleave: move |_| tooltip_leave(&leave_app),
            div { class: "shop-tile-icon",
                img { class: "tile-icon-img pet-sprite-img", src: img_src }
            }
            div { class: "shop-tile-name", title: title_text, "{name}" }
            div { class: "shop-tile-meta", ..meta_badges }
            div { class: "shop-tile-foot",
                div { class: "item-price",
                    {Icon(IconProps { name: Some(IconName::Coins), size: Some(12), class: Some("price-icon".to_string()) })}
                    span { class: "price-value", "{price}" }
                }
                Button {
                    class: (buy_class).to_string(),
                    disabled: !pet.can_buy || buying,
                    "购买"
                                }
            }
        }
    }
}

/// 宠物提示的正文（旧版 `PetTooltip` 的子节点；根节点由 `crate::hover_tip` 的面板
/// 充当，带 `shop-tile-tooltip` 类）。
fn pet_tooltip_content(pet: &ShopPet) -> VNode {
    let has_type2 = pet
        .type_2
        .as_deref()
        .map(|t| !t.is_empty())
        .unwrap_or(false);
    let price = pet.price.to_string();
    let name = pet.name.clone();
    let type_1 = pet.type_1.clone();
    let type_2 = pet.type_2.clone().unwrap_or_default();
    // 属性标签沿用彩色类型徽章（.badge.badge-type-*）：hikari `Badge` 带着旧类名
    // （`crate::badge`），第二属性非空才出。
    let mut header_badges: Vec<VNode> = Vec::with_capacity(2);
    header_badges.push(crate::badge::legacy(
        format!("badge badge-type-{type_1}"),
        type_1,
    ));
    if has_type2 {
        header_badges.push(crate::badge::legacy(
            format!("badge badge-type-{type_2}"),
            type_2,
        ));
    }
    let hp = format!("HP {}", pet.hp);
    let atk = format!("攻击 {}", pet.atk);
    let def = format!("防御 {}", pet.def);
    let spatk = format!("特攻 {}", pet.spatk);
    let spdef = format!("特防 {}", pet.spdef);
    let speed = format!("速度 {}", pet.speed);
    let mut nodes: Vec<VNode> = Vec::with_capacity(3);
    nodes.push(rsx! {
        div { class: "tile-tooltip-header",
            span { class: "tile-tooltip-name", "{name}" }
            ..header_badges
        }
    });
    nodes.push(rsx! {
        div { class: "tile-tooltip-stats pet-stats-grid",
            span { class: "tile-tooltip-stat", "{hp}" }
            span { class: "tile-tooltip-stat", "{atk}" }
            span { class: "tile-tooltip-stat", "{def}" }
            span { class: "tile-tooltip-stat", "{spatk}" }
            span { class: "tile-tooltip-stat", "{spdef}" }
            span { class: "tile-tooltip-stat", "{speed}" }
        }
    });
    // 函数调用形式：rsx 的组件形式会补一句 `..Default::default()`，而 `IconProps` 的
    // 字段这里都给了（clippy needless_update）。
    let coin = Icon(IconProps {
        name: Some(IconName::Coins),
        size: Some(14),
        class: Some("price-icon".to_string()),
    });
    nodes.push(rsx! {
        div { class: "tile-tooltip-price",
            ..vec![coin, rsx! { span { "{price}" } }]
        }
    });
    VNode::Fragment(nodes)
}

// ---------------------------------------------------------------------------
// 分页器
// ---------------------------------------------------------------------------

#[component]
fn Paginator(state: Box<ShopState>) -> VNode {
    let total = state.total_pages.get().max(1);
    let current = (state.page.get() as usize).clamp(1, total);
    let entries = windowed_entries(current, total);
    // 处理器闭包要求 'static：前后翻页各持一份状态句柄（页码在循环内克隆）。
    let (prev_state, next_state) = (state.clone(), state.clone());

    rsx! {
        div { class: "shop-pagination",
            // 旧版：上一页 / 下一页带 aria-label；图标用默认类名 `lucide-icon`。
            Button {
                class: ("pager-btn pager-nav").to_string(),
                disabled: current <= 1,
                aria_label: Some("上一页".to_string()),
                onclick: crate::button::click(move || {
                    goto_page(&prev_state, prev_state.page.get().saturating_sub(1).max(1))
                }),
                {Icon(IconProps { name: Some(IconName::ChevronLeft), size: Some(14), class: Some("lucide-icon".to_string()) })}
                        }
            for i in 0..entries.len() {
                {
                    match entries[i] {
                        PagerEntry::Page(p) => {
                            let state = state.clone();
                            let active = p == current;
                            let class = if active { "pager-btn pager-num active" } else { "pager-btn pager-num" };
                            let label = p.to_string();
                            // 旧版 `aria_current`：当前页是 "page"，其余是空串（属性仍在）。
                            let aria_current = (if active { "page" } else { "" }).to_string();
                            rsx! {
                                { crate::button::hooked(tairitsu_macros::rsx! { Button {
                                    class: (class).to_string(),
                                    disabled: total == 1,
                                    onclick: crate::button::click(move || goto_page(&state, p as u32)),
                                    "{label}"
                                                                } }, [("aria-current", aria_current)]) }
                            }
                        }
                        PagerEntry::Ellipsis => rsx! { span { class: "pager-ellipsis", "…" } },
                    }
                }
            }
            Button {
                class: ("pager-btn pager-nav").to_string(),
                disabled: current >= total,
                aria_label: Some("下一页".to_string()),
                onclick: crate::button::click(move || goto_page(&next_state, next_state.page.get() + 1)),
                {Icon(IconProps { name: Some(IconName::ChevronRight), size: Some(14), class: Some("lucide-icon".to_string()) })}
                        }
        }
    }
}
