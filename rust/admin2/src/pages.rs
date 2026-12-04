//! 后台页面：壳（侧边导航 + 忙指示 + Toast）与全局配置页。

use hikari_components::prelude::MdiIcon;
use hikari_components::{
    ButtonSize, ButtonVariant, ConfirmDialog, ConfirmDialogProps, ConfirmVariant,
};
use tairitsu_macros::{component, rsx};
use tairitsu_vdom::{EventHandler, VNode};

use crate::app_state::AppState;
use crate::state::{AdminRoute, ToastKind};

/// 首次进入装载当前页数据。
pub fn ensure_loaded(state: &AppState) {
    match state.route.get() {
        AdminRoute::GlobalConfig => {
            // 读过、正在读、或上次读失败（等用户点「重新读取配置」）都不再发。
            let cfg = state.config.clone();
            if !cfg.initialized.get() && !cfg.loading.get() && cfg.load_error.get().is_none() {
                reload_config(state);
            }
        }
        AdminRoute::PokemonData => {
            // busy 守卫与 maps 哨兵同因：loaded 要等 list 回调才落位，
            // 重挂期间反复进来会无限重复发起（活锁）。
            if state.pokemon.loaded.get().is_none() && !state.pokemon.busy.get() {
                reload_list(state, crate::state::POKEMON_SPEC, &state.pokemon);
            }
        }
        AdminRoute::ItemData => {
            if state.item.loaded.get().is_none() && !state.item.busy.get() {
                reload_list(state, crate::state::ITEM_SPEC, &state.item);
            }
        }
        AdminRoute::MapData => {
            if state.map.loaded.get().is_none() && !state.map.busy.get() {
                reload_list(state, crate::state::MAP_SPEC, &state.map);
            }
        }
        AdminRoute::UserData => {
            if state.user.loaded.get().is_none() && !state.user.busy.get() {
                reload_list(state, crate::state::USER_SPEC, &state.user);
            }
        }
        AdminRoute::EvolutionData => {
            if state.evolution.loaded.get().is_none() && !state.evolution.busy.get() {
                reload_list(state, crate::state::EVOLUTION_SPEC, &state.evolution);
            }
        }
        AdminRoute::SkillType => {
            if state.skill.loaded.get().is_none() && !state.skill.busy.get() {
                reload_list(state, crate::state::SKILL_SPEC, &state.skill);
            }
        }
        AdminRoute::EffectData => {
            if state.effect.loaded.get().is_none() && !state.effect.busy.get() {
                crate::effect_data::reload_effects(state);
            }
        }
    }
}

// ===========================================================================
// 宝可梦数据页（切片 2：列表 + 筛选 + 加载更多）
// ===========================================================================

const LIST_PAGE_SIZE: u64 = 100;

/// 属性 ID → 中文名（服务端载荷的 kind 是英文 snake_case ID）。
fn kind_name(id: &str) -> &'static str {
    match id {
        "normal" => "普通",
        "fire" => "火",
        "water" => "水",
        "grass" => "草",
        "electric" => "电",
        "ice" => "冰",
        "fighting" => "格斗",
        "poison" => "毒",
        "ground" => "地面",
        "flying" => "飞行",
        "psychic" => "超能",
        "bug" => "虫",
        "rock" => "岩石",
        "ghost" => "幽灵",
        "dragon" => "龙",
        "dark" => "恶",
        "steel" => "钢",
        "fairy" => "妖精",
        _ => "？",
    }
}

pub fn apply_list_filters_pub(
    spec: crate::state::EntitySpec,
    state: &AppState,
    ls: &crate::state::ListState,
) {
    apply_list_filters(spec, state, ls);
}

pub fn reset_list_filters_pub(
    spec: crate::state::EntitySpec,
    state: &AppState,
    ls: &crate::state::ListState,
) {
    reset_list_filters(spec, state, ls);
}

pub fn load_more_list_pub(
    state: &AppState,
    spec: crate::state::EntitySpec,
    ls: &crate::state::ListState,
) {
    load_more_list(state, spec, ls);
}

/// 列表页壳（`list_page.rs`）的「刷新」入口。
pub fn reload_list_pub(
    state: &AppState,
    spec: crate::state::EntitySpec,
    ls: &crate::state::ListState,
) {
    reload_list(state, spec, ls);
}

/// 全量重载：count + 首页（对齐 Dioxus 版 `reload_*`；切片 3 起泛型化）。
///
/// 请求期间置全局忙（Dioxus `set_busy(true/false)`）：壳铺全屏遮罩、导航禁用。
fn reload_list(state: &AppState, spec: crate::state::EntitySpec, ls: &crate::state::ListState) {
    let ls = ls.clone();
    ls.busy.inner().set(true);
    ls.filtered.inner().set(false);
    ls.err.inner().set(None);
    let entity = spec.entity;
    state.set_busy(true);
    let st = state.clone();
    crate::api::count_entity(
        entity,
        Box::new(move |total| match total {
            Ok(total) => {
                ls.total.inner().set(total);
                let ls2 = ls.clone();
                let st2 = st.clone();
                crate::api::list_entity(
                    entity,
                    0,
                    LIST_PAGE_SIZE,
                    Box::new(move |result| {
                        match result {
                            Ok(rows) => {
                                let n = rows.len() as u64;
                                ls2.rows.inner().set(rows);
                                ls2.loaded_count.inner().set(n);
                                ls2.loaded.inner().set(Some(Ok(())));
                            }
                            Err(e) => {
                                ls2.loaded.inner().set(Some(Err(e)));
                            }
                        }
                        ls2.busy.inner().set(false);
                        st2.set_busy(false);
                        crate::request_remount();
                    }),
                );
            }
            Err(e) => {
                ls.loaded.inner().set(Some(Err(e)));
                ls.busy.inner().set(false);
                st.set_busy(false);
                crate::request_remount();
            }
        }),
    );
}

/// 加载更多：filter 态不分页（对齐 Dioxus 版）。
fn load_more_list(state: &AppState, spec: crate::state::EntitySpec, ls: &crate::state::ListState) {
    if ls.busy.get() || ls.filtered.get() {
        return;
    }
    let from = ls.loaded_count.get();
    if from >= ls.total.get() {
        return;
    }
    let ls2 = ls.clone();
    ls2.busy.inner().set(true);
    state.set_busy(true);
    crate::request_remount();
    let st = state.clone();
    crate::api::list_entity(
        spec.entity,
        from,
        LIST_PAGE_SIZE,
        Box::new(move |result| {
            if let Ok(rows) = result {
                let n = rows.len() as u64;
                let mut all = ls2.rows.get();
                all.extend(rows);
                ls2.rows.inner().set(all);
                ls2.loaded_count.inner().set(from + n);
            }
            ls2.busy.inner().set(false);
            st.set_busy(false);
            crate::request_remount();
        }),
    );
}

/// 应用筛选（Dioxus `apply_*_filters`）：只有「已启用且值非空」的字段参与，
/// operator 用面板里选中的（没改过用 EntitySpec 的默认）；一个都没有回到全量列表。
fn apply_list_filters(
    spec: crate::state::EntitySpec,
    state: &AppState,
    ls: &crate::state::ListState,
) {
    if ls.busy.get() {
        return;
    }
    let id = ls.f_id.get().trim().to_string();
    let name = ls.f_name.get().trim().to_string();
    let a = ls.f_a.get().trim().to_string();
    let b = ls.f_b.get().trim().to_string();
    let use_id = ls.filter_enabled(0) && !id.is_empty();
    let use_name = ls.filter_enabled(1) && !name.is_empty();
    let use_a = ls.filter_enabled(2) && !a.is_empty();
    let use_b = ls.filter_enabled(3) && !b.is_empty();
    if !use_id && !use_name && !use_a && !use_b {
        ls.loaded.inner().set(None);
        crate::request_remount();
        reload_list(state, spec, ls);
        return;
    }
    let operator = |slot: usize, default: &'static str| -> String {
        ls.filter_operator(slot)
            .unwrap_or_else(|| default.to_string())
    };
    let mut packages: Vec<serde_json::Value> = Vec::new();
    if use_id {
        packages.push(crate::api::filter_package(
            spec.id_tag,
            &operator(0, "equal"),
            &id,
        ));
    }
    if use_name {
        packages.push(crate::api::filter_package(
            spec.name_tag,
            &operator(1, spec.name_operator),
            &name,
        ));
    }
    if use_a {
        if let Some(sa) = spec.a {
            packages.push(crate::api::filter_package(
                sa.tag,
                &operator(2, sa.operator),
                &a,
            ));
        }
    }
    if use_b {
        if let Some(sb) = spec.b {
            packages.push(crate::api::filter_package(
                sb.tag,
                &operator(3, sb.operator),
                &b,
            ));
        }
    }
    let ls2 = ls.clone();
    ls2.busy.inner().set(true);
    ls2.err.inner().set(None);
    let entity = spec.entity;
    state.set_busy(true);
    crate::request_remount();
    let st = state.clone();
    crate::api::filter_entity(
        entity,
        serde_json::to_string(&packages).unwrap_or_default(),
        Box::new(move |result| {
            match result {
                Ok(rows) => {
                    let n = rows.len() as u64;
                    ls2.rows.inner().set(rows);
                    ls2.loaded_count.inner().set(n);
                    ls2.total.inner().set(n);
                    ls2.filtered.inner().set(true);
                    ls2.loaded.inner().set(Some(Ok(())));
                }
                Err(e) => {
                    ls2.err.inner().set(Some(e));
                }
            }
            ls2.busy.inner().set(false);
            st.set_busy(false);
            crate::request_remount();
        }),
    );
}

/// 重置筛选（Dioxus `reset_*_filters`）：清空各字段的值并把开关全部关掉
/// （operator 保留用户上次的选择），再回全量列表。
fn reset_list_filters(
    spec: crate::state::EntitySpec,
    state: &AppState,
    ls: &crate::state::ListState,
) {
    ls.f_id.inner().set(String::new());
    ls.f_name.inner().set(String::new());
    ls.f_a.inner().set(String::new());
    ls.f_b.inner().set(String::new());
    ls.f_on.inner().set([false; 4]);
    ls.loaded.inner().set(None);
    crate::request_remount();
    reload_list(state, spec, ls);
}

/// 重新读取全局配置（Dioxus `reload_global_config`）：失败只记下原因并提示，
/// 不自动重试——用户点「重新读取配置」才会再发。
fn reload_config(state: &AppState) {
    let cfg = state.config.clone();
    if state.busy.get() || cfg.loading.get() {
        return;
    }
    cfg.loading.inner().set(true);
    cfg.load_error.inner().set(None);
    state.set_busy(true);
    let st = state.clone();
    crate::api::get_global_config(Box::new(move |result| {
        // 回调跑在 promise 线程：信号只写内部值，重挂必须在这里请求——
        // 发请求后同步请求重挂是没有意义的（数据还没回来）。
        match result {
            Ok(config) => {
                finish_config_load(&cfg, &config);
                crate::state::show_toast_silent(
                    &cfg,
                    ToastKind::Info,
                    "全局配置已重新加载".to_string(),
                );
            }
            Err(e) => {
                cfg.loading.inner().set(false);
                cfg.load_error.inner().set(Some(e.clone()));
                crate::state::show_toast_silent(
                    &cfg,
                    ToastKind::Error,
                    format!("读取全局配置失败: {e}"),
                );
            }
        }
        st.set_busy(false);
        crate::request_remount();
    }));
}

/// 用服务端给的配置同时刷新「已保存」与草稿（Dioxus `finish_global_config_load`）。
fn finish_config_load(cfg: &crate::state::GlobalConfigState, config: &serde_json::Value) {
    let pretty = serde_json::to_string_pretty(config).unwrap_or_default();
    cfg.saved_json.inner().set(pretty.clone());
    cfg.draft.inner().set(pretty);
    cfg.initialized.inner().set(true);
    cfg.loading.inner().set(false);
    cfg.load_error.inner().set(None);
}

/// 保存全局配置（Dioxus `save_global_config`）：忙或有未保存修改之外不
/// 发；被拒绝时草稿原样留着等重试；成功后以返回值为准（服务端会规范化）。
pub fn save_config(state: &AppState) {
    let cfg = state.config.clone();
    if state.busy.get() || !cfg.is_dirty() {
        return;
    }
    let draft = cfg.draft.get();
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&draft) else {
        let err = "配置内容不是合法 JSON".to_string();
        crate::state::show_toast_silent(&cfg, ToastKind::Error, err);
        crate::request_remount();
        return;
    };
    let serialized = parsed.to_string();
    cfg.loading.inner().set(true);
    state.set_busy(true);
    let st = state.clone();
    crate::api::set_global_config(
        serialized,
        Box::new(move |result| {
            match result {
                Ok(saved) => {
                    finish_config_load(&cfg, &saved);
                    crate::state::show_toast_silent(
                        &cfg,
                        ToastKind::Success,
                        "全局配置已保存".to_string(),
                    );
                }
                Err(e) => {
                    cfg.loading.inner().set(false);
                    crate::state::show_toast_silent(
                        &cfg,
                        ToastKind::Error,
                        format!("保存全局配置失败: {e}"),
                    );
                }
            }
            st.set_busy(false);
            crate::request_remount();
        }),
    );
}

/// 恢复已保存版本（Dioxus `reset_global_config_to_saved`）。
pub fn reset_config(state: &AppState) {
    let cfg = state.config.clone();
    if !cfg.initialized.get() || cfg.loading.get() {
        return;
    }
    let saved = cfg.saved_json.get();
    cfg.draft.inner().set(saved);
    crate::request_remount();
}

pub fn switch_route(state: &AppState, route: AdminRoute) {
    if state.route.get() == route {
        return;
    }
    state.route.inner().set(route);
    // 行操作菜单只属于它弹出的那张表，换页即收。
    state.row_menu.inner().set(None);
    crate::request_remount();
    ensure_loaded(state);
}

// ---------------------------------------------------------------------------
// 渲染
// ---------------------------------------------------------------------------

pub fn render_route(state: &AppState) -> VNode {
    ensure_loaded(state);
    Admin(AdminProps {
        state: Some(Box::new(state.clone())),
    })
}

#[component]
pub fn Admin(state: Box<AppState>) -> VNode {
    let st = state;
    let route = st.route.get();

    let content = match route {
        AdminRoute::GlobalConfig => global_config_page(&st),
        AdminRoute::PokemonData => pokemon_data_page(&st),
        AdminRoute::ItemData => item_data_page(&st),
        AdminRoute::MapData => map_data_page(&st),
        AdminRoute::UserData => user_data_page(&st),
        AdminRoute::EvolutionData => evolution_data_page(&st),
        AdminRoute::SkillType => skill_data_page(&st),
        AdminRoute::EffectData => effect_data_page(&st),
    };

    // 壳、导航、提示全归 hikari 标准件（见 shell.rs）。挂在壳的 overlays 槽的
    // 是跨页浮层：删除确认与表格的行操作菜单；各页自己的编辑器仍由页面渲染。
    let row_actions = st
        .row_menu
        .get()
        .map(|menu| row_actions(&st, &menu.key))
        .unwrap_or_default();
    let row_menu = crate::list_page::row_menu_overlay(&st, row_actions);
    let mut overlays: Vec<VNode> = vec![delete_confirm_modal(&st), row_menu];
    // 登录失效：接口回的是 Discuz 的提示页，之后哪个页面都加载不出来，给一条
    // 回去重新登录的路。
    if crate::api::session_lost() {
        overlays.push(relogin_modal());
    }
    crate::shell::render(&st, content, overlays)
}

/// 「登录已过期」：罩住整个后台，只留「重新登录」一个去处（关不掉——关掉之后
/// 是一个什么都加载不出来的页面）。重新登录就是重新载入本页：未登录时 PHP
/// 入口会先给出论坛的登录提示。
fn relogin_modal() -> VNode {
    crate::hk::modal(
        "登录已过期",
        "sm",
        || {},
        rsx! {
            p { "登录状态已失效，或当前账号没有后台权限。请重新登录后再试。" }
        },
        vec![crate::hk::HkAction::new(
            "重新登录",
            ButtonVariant::Primary,
            || {
                tairitsu_web::wit_platform::wasm_impl::bindings::tairitsu_browser::full::location::reload();
            },
        )],
    )
}

fn global_config_page(st: &AppState) -> VNode {
    let cfg = st.config.clone();
    let boot = st.shell.boot.clone();
    let busy = st.busy.get();
    let initialized = cfg.initialized.get();
    let loading = cfg.loading.get();
    let dirty = cfg.is_dirty();
    let load_error = cfg.load_error.get();

    // ---- 顶部信息卡 ----
    let plugin_version = if boot.plugin_version.is_empty() {
        "—".to_string()
    } else {
        boot.plugin_version.clone()
    };
    let dirty_label = if dirty { "是" } else { "否" };
    let cargo_version = env!("CARGO_PKG_VERSION");
    let meta = rsx! {
        div { class: "admin-card config-meta-grid",
            div { class: "meta-item",
                span { class: "meta-label", "运行模式" }
                strong { "WebAssembly" }
            }
            div { class: "meta-item",
                span { class: "meta-label", "插件版本" }
                strong { "{plugin_version}" }
            }
            div { class: "meta-item",
                span { class: "meta-label", "Cargo 版本" }
                strong { "{cargo_version}" }
            }
            div { class: "meta-item",
                span { class: "meta-label", "UI 框架" }
                strong { "tairitsu + hikari" }
            }
            div { class: "meta-item",
                span { class: "meta-label", "平台" }
                strong { "WebAssembly" }
            }
            div { class: "meta-item",
                span { class: "meta-label", "未保存更改" }
                strong { "{dirty_label}" }
            }
        }
    };

    // ---- 读取失败：一条带「重新读取配置」的横幅，不自动重试 ----
    let error_card = match load_error {
        Some(error) => {
            let reload_state = st.clone();
            rsx! {
                div { class: "admin-card", "role": "alert",
                    p { {format!("读取配置失败：{error}")} }
                    p { "请重新读取配置，成功后才能编辑或保存。" }
                    {crate::dx::btn("重新读取配置", "admin-btn--primary", busy, None, move || {
                        reload_config(&reload_state)
                    })}
                }
            }
        }
        None => VNode::empty(),
    };

    // ---- 分节表单：没成功读过一次配置前整块禁用 ----
    let form_disabled = busy || !initialized;
    let sections = config_form_sections(st);
    let form = rsx! {
        fieldset {
            class: "admin-config-grid",
            style: "border:0;margin:0;padding:0;min-width:0;",
            disabled: form_disabled,
            ..sections
        }
    };

    // ---- 底部：配置状态 + 恢复 / 保存 ----
    let status = if loading {
        "处理中"
    } else if !initialized {
        "尚未成功读取"
    } else if dirty {
        "有未保存修改"
    } else {
        "已同步"
    };
    let reset_state = st.clone();
    let save_state = st.clone();
    let dock = rsx! {
        div { class: "admin-list-bottom-dock",
            div { class: "admin-list-bottom-dock__status",
                div { class: "admin-list-bottom-dock__summary",
                    span { class: "admin-list-status-bar__item",
                        span { class: "admin-list-status-bar__label", "配置状态" }
                        strong { class: "admin-list-status-bar__value", "{status}" }
                    }
                }
            }
            div { class: "admin-list-bottom-dock__actions",
                {crate::dx::icon_button(
                    MdiIcon::SwapHorizontal,
                    "恢复已保存版本",
                    busy || !initialized || !dirty,
                    crate::dx::IconBtnSize::Default,
                    None,
                    move || reset_config(&reset_state),
                )}
                {crate::dx::icon_button(
                    MdiIcon::Check,
                    "保存配置",
                    busy || !initialized || !dirty,
                    crate::dx::IconBtnSize::Default,
                    None,
                    move || save_config(&save_state),
                )}
            }
        }
    };

    rsx! {
        section { class: "admin-page admin-config-page",
            div { class: "admin-page-header",
                div {
                    h2 { "全局配置" }
                }
            }
            {meta}
            {error_card}
            {form}
            {dock}
        }
    }
}

// ---------------------------------------------------------------------------
// 宝可梦数据页
// ---------------------------------------------------------------------------

fn json_str(v: &serde_json::Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string()
}

fn json_u64(v: &serde_json::Value, key: &str) -> u64 {
    v.get(key).and_then(|x| x.as_u64()).unwrap_or(0)
}

fn json_bool(v: &serde_json::Value, key: &str) -> bool {
    v.get(key).and_then(|x| x.as_bool()).unwrap_or(false)
}

/// 行主键：七张表的都是 `id`。
fn row_id(item: &serde_json::Value) -> String {
    json_u64(item, "id").to_string()
}

/// 「编辑 / 删除」两个行操作（行操作菜单的内容，按页键路由）。
fn edit_delete(
    st: &AppState,
    page: &'static str,
    id: &str,
    open_edit: fn(&AppState, u64),
) -> Vec<crate::hk::HkAction> {
    let edit_state = st.clone();
    let del_state = st.clone();
    let edit_id: u64 = id.parse().unwrap_or(0);
    let del_id: u64 = id.parse().unwrap_or(0);
    vec![
        crate::hk::HkAction::new("编辑", ButtonVariant::Secondary, move || {
            open_edit(&edit_state, edit_id)
        })
        .icon(MdiIcon::Pencil),
        crate::hk::HkAction::new("删除", ButtonVariant::Danger, move || {
            open_delete_confirm(&del_state, page, del_id)
        }),
    ]
}

/// 某张表某一行的操作（行操作菜单的内容）。`route` 决定是哪张表。
///
/// 六张数据表现在都是 Dioxus 版式（见 `list_page::dx_table_page`）：行自己
/// 可点击、对齐 Dioxus 没有行删除，不再经「管理」列打开这张菜单；菜单与
/// 壳上的 `row_menu_overlay` 保留给仍走 hikari 表格的页面。
pub fn route_row_actions(st: &AppState, route: AdminRoute, id: &str) -> Vec<crate::hk::HkAction> {
    match route {
        AdminRoute::PokemonData => edit_delete(st, "pk", id, open_pokemon_edit),
        AdminRoute::ItemData => edit_delete(st, "it", id, open_item_edit),
        AdminRoute::MapData => edit_delete(st, "mp", id, open_map_edit),
        _ => Vec::new(),
    }
}

/// 当前行操作菜单的内容（壳按当前页分发）。
pub fn row_actions(st: &AppState, id: &str) -> Vec<crate::hk::HkAction> {
    route_row_actions(st, st.route.get(), id)
}

/// 宠物数据页：Dioxus 版式（`table.admin-table--pokemon`，行可点击——点行
/// 打开编辑器），见 `list_page::dx_table_page`。
fn pokemon_data_page(st: &AppState) -> VNode {
    let shape = crate::list_page::DxTableShape {
        columns: &["ID", "名称", "属性", "售价", "六维概览"],
        kind: "pokemon",
        empty_hint: Some("暂无宠物数据。"),
        rows: Box::new(|st: &AppState| {
            st.pokemon
                .rows
                .get()
                .iter()
                .map(|item| pokemon_row(st, item))
                .collect::<Vec<VNode>>()
        }),
    };
    let new_state = st.clone();
    let on_new: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || open_pokemon_new(&new_state));
    let page = crate::list_page::dx_table_page(
        st,
        crate::state::POKEMON_SPEC,
        &st.pokemon,
        "pokemon",
        shape,
        Some(("新增宠物", on_new)),
    );
    rsx! {
        div {
            ..vec![page, pokemon_editor_modal(st)]
        }
    }
}

/// 宠物行（Dioxus `PokemonRow`）：`tr.admin-table-row--clickable`（点行 =
/// 打开编辑器）；ID / 名称 / 属性标签（`div.pokemon-kind-tags`，神兽多一枚
/// `--legendary`「神兽」）/ 售价（不出售时 `span.admin-text-muted`「不可出售」）/
/// 六维条。
fn pokemon_row(st: &AppState, item: &serde_json::Value) -> VNode {
    let id = json_u64(item, "id");
    let id_text = id.to_string();
    let name = json_str(item, "name");
    let kind_tags: Vec<String> = item
        .get("kind")
        .and_then(|k| k.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|k| k.as_str())
                .map(kind_name)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let legendary = json_bool(item, "is_legendary");
    let selling = json_bool(item, "is_selling");
    let cost = json_u64(item, "cost").to_string();
    let edit_state = st.clone();
    rsx! {
        tr {
            class: "admin-table-row--clickable",
            onclick: move |_: tairitsu_vdom::MouseEvent| open_pokemon_edit(&edit_state, id),
            td { "{id_text}" }
            td { "{name}" }
            td {
                div { class: "pokemon-kind-tags",
                    ..kind_tags
                        .into_iter()
                        .map(|tag| {
                            rsx! {
                                span { class: "pokemon-kind-tag", "{tag}" }
                            }
                        })
                        .collect::<Vec<VNode>>()
                    if legendary {
                        span { class: "pokemon-kind-tag pokemon-kind-tag--legendary", "神兽" }
                    }
                }
            }
            td {
                if selling {
                    "{cost}"
                } else {
                    span { class: "admin-text-muted", "不可出售" }
                }
            }
            td {
                {pokemon_stat_grid(item)}
            }
        }
    }
}

/// 六维条（Dioxus `PokemonStatGrid`）：`div.pokemon-stat-grid` 里六格
/// `div.pokemon-stat-item.pokemon-stat-item--{key}`，title「{LABEL}: {value} / 255」，
/// 填充条宽 `min(v, 255) / 255`。键序 hp / atk / def / spat / spdef / spd。
fn pokemon_stat_grid(item: &serde_json::Value) -> VNode {
    let stat = item.get("initial_statistic").cloned().unwrap_or_default();
    // 服务端载荷是 PokemonAttributes 的字段名；别名兜底老载荷。
    let sv = |key: &str, alias: &str| -> u64 {
        stat.get(key)
            .or_else(|| item.get(key))
            .and_then(|x| x.as_u64())
            .or_else(|| {
                stat.get(alias)
                    .or_else(|| item.get(alias))
                    .and_then(|x| x.as_u64())
            })
            .unwrap_or(0)
    };
    let entries: [(&'static str, u64, &'static str); 6] = [
        ("HP", sv("hit_points", "hp"), "hp"),
        ("ATK", sv("attack", "atk"), "atk"),
        ("DEF", sv("defense", "def"), "def"),
        ("SPA", sv("special_attack", "spatk"), "spat"),
        ("SPD", sv("special_defense", "spdef"), "spdef"),
        ("SPE", sv("speed", "spd"), "spd"),
    ];
    let cells: Vec<VNode> = entries
        .into_iter()
        .map(|(label, value, key)| {
            let item_class = format!("pokemon-stat-item pokemon-stat-item--{key}");
            let fill_class = format!("pokemon-stat-item__fill pokemon-stat-item__fill--{key}");
            let title = format!("{label}: {value} / 255");
            let style = format!("width: {:.2}%", (value.min(255) as f32 / 255.0) * 100.0);
            rsx! {
                div {
                    class: item_class.as_str(),
                    title: title.as_str(),
                    span { class: "pokemon-stat-item__label", "{label}" }
                    div { class: "pokemon-stat-item__track",
                        div {
                            class: fill_class.as_str(),
                            style: style.as_str(),
                        }
                    }
                }
            }
        })
        .collect();
    rsx! {
        div { class: "pokemon-stat-grid", ..cells }
    }
}

/// 道具数据页：Dioxus 版式（`table.admin-table--item`，行可点击——点行打开
/// 编辑器），见 `list_page::dx_table_page`。
fn item_data_page(st: &AppState) -> VNode {
    let shape = crate::list_page::DxTableShape {
        columns: &["ID", "名称", "类型", "价格", "出售", "描述"],
        kind: "item",
        empty_hint: Some("暂无道具数据。"),
        rows: Box::new(|st: &AppState| {
            st.item
                .rows
                .get()
                .iter()
                .map(|item| item_row(st, item))
                .collect::<Vec<VNode>>()
        }),
    };
    let new_state = st.clone();
    let on_new: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || open_item_new(&new_state));
    let page = crate::list_page::dx_table_page(
        st,
        crate::state::ITEM_SPEC,
        &st.item,
        "item",
        shape,
        Some(("新增道具", on_new)),
    );
    rsx! {
        div {
            ..vec![page, item_editor_modal(st)]
        }
    }
}

/// 道具行（Dioxus `ItemRow`）：`tr.admin-table-row--clickable`（点行 = 打开
/// 编辑器）；ID / 名称 / 类型标签 / 价格 / 是否出售 / 描述。
fn item_row(st: &AppState, item: &serde_json::Value) -> VNode {
    let id = json_u64(item, "id");
    let id_text = id.to_string();
    let name = json_str(item, "name");
    let tag_label = item_tag_label(item.get("tag").unwrap_or(&serde_json::Value::Null));
    let price = json_u64(item, "price").to_string();
    let selling = if json_bool(item, "is_selling") {
        "是"
    } else {
        "否"
    };
    let description = json_str(item, "description");
    let edit_state = st.clone();
    rsx! {
        tr {
            class: "admin-table-row--clickable",
            onclick: move |_: tairitsu_vdom::MouseEvent| open_item_edit(&edit_state, id),
            td { "{id_text}" }
            td { "{name}" }
            td { "{tag_label}" }
            td { "{price}" }
            td { "{selling}" }
            td { "{description}" }
        }
    }
}

/// 道具类型的展示文案（Dioxus `item_tag_label`）。载荷是外部标记的枚举：
/// 单元变体是裸字符串（`"drug"`），带值的变体是单键对象（`{"ball":5}`、
/// `{"armor":"head"}`、`{"special":"…"}`）；装备部位按 Dioxus 的 Display 译成中文。
fn item_tag_label(tag: &serde_json::Value) -> String {
    let (key, value): (String, Option<&serde_json::Value>) = match tag.as_object() {
        Some(obj) => match obj.iter().next() {
            Some((key, value)) => (key.clone(), Some(value)),
            None => return String::new(),
        },
        None => match tag.as_str() {
            Some(key) => (key.to_string(), None),
            None => return String::new(),
        },
    };
    let text = match value {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    match key.as_str() {
        "drug" => "药品".to_string(),
        "ball" => format!("宠物球 #{text}"),
        "evolution" => format!("升级素材 #{text}"),
        "enhance" => "强化道具".to_string(),
        "armor" => {
            let site = match text.as_str() {
                "head" => "头部",
                "necklace" => "饰品",
                "weapon" => "武器",
                "armor" => "衣服",
                other => other,
            };
            format!("装备 {site}")
        }
        "special" => format!("特殊物品 {text}"),
        other => other.to_string(),
    }
}

/// 地形单字符 → 中文名（载荷 area_type 为 "l"/"g"/… 单字符）。
fn area_name(code: &str) -> &'static str {
    match code {
        "l" => "平原",
        "g" => "草丛",
        "p" => "水池",
        "s" => "海洋",
        "b" => "海底",
        "m" => "山谷",
        "c" => "山洞",
        "d" => "沙漠",
        "f" => "工厂",
        "t" => "基地",
        "v" => "市镇",
        "n" => "道馆",
        "h" => "天空",
        "o" => "深海",
        "k" => "熔岩",
        _ => "？",
    }
}

/// 地图设定页：Dioxus 版式（`table.admin-table--map`，行可点击——点行打开
/// 编辑器），见 `list_page::dx_table_page`。
fn map_data_page(st: &AppState) -> VNode {
    let shape = crate::list_page::DxTableShape {
        columns: &[
            "ID",
            "名称",
            "地形类型",
            "启用",
            "最低等级",
            "最高等级",
            "品质门槛",
            "经验",
        ],
        kind: "map",
        empty_hint: Some("暂无地图数据。"),
        rows: Box::new(|st: &AppState| {
            st.map
                .rows
                .get()
                .iter()
                .map(|item| map_row(st, item))
                .collect::<Vec<VNode>>()
        }),
    };
    let new_state = st.clone();
    let on_new: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || open_map_new(&new_state));
    let page = crate::list_page::dx_table_page(
        st,
        crate::state::MAP_SPEC,
        &st.map,
        "map",
        shape,
        Some(("新增地图", on_new)),
    );
    rsx! {
        div {
            ..vec![page, map_editor_modal(st)]
        }
    }
}

/// 地图行（Dioxus `MapRow`）：`tr.admin-table-row--clickable`（点行 = 打开
/// 编辑器）；ID / 名称 / 地形 / 是否启用 / 最低等级 / 最高等级 / 品质门槛
/// （`{档位}+`，0 为「—」）/ 经验（boss 模式没有经验，记 0）。
fn map_row(st: &AppState, item: &serde_json::Value) -> VNode {
    let id = json_u64(item, "id");
    let id_text = id.to_string();
    let name = json_str(item, "name");
    let area = area_name(&json_str(item, "area_type")).to_string();
    let enabled = if json_bool(item, "is_enabled") {
        "是"
    } else {
        "否"
    };
    let min_level = json_u64(item, "min_level").to_string();
    let max_level = json_u64(item, "max_level").to_string();
    let min_quality = json_u64(item, "min_quality");
    let quality = if min_quality > 0 {
        format!("{}+", quality_grade(min_quality as u8))
    } else {
        "—".to_string()
    };
    // mode 是扁平字符串 "wild" / "boss" / "hybrid"；Dioxus 的
    // MapMode::get_experience 对 boss 模式给 None → 0。
    let experience = if json_str(item, "mode") == "boss" {
        0
    } else {
        json_u64(item, "experience")
    }
    .to_string();
    let edit_state = st.clone();
    rsx! {
        tr {
            class: "admin-table-row--clickable",
            onclick: move |_: tairitsu_vdom::MouseEvent| open_map_edit(&edit_state, id),
            td { "{id_text}" }
            td { "{name}" }
            td { "{area}" }
            td { "{enabled}" }
            td { "{min_level}" }
            td { "{max_level}" }
            td { "{quality}" }
            td { "{experience}" }
        }
    }
}

/// 品质档位 → 名称（`_utils::functions::quality_grade`：1-8 = E..SS+，9 =
/// UnKnow；0 或越界为空串）。活动地图的「品质门槛」列用。
fn quality_grade(rank: u8) -> &'static str {
    const GRADES: [&str; 8] = ["E", "D", "C", "B", "A", "S", "SS", "SS+"];
    match rank {
        9 => "UnKnow",
        1..=8 => GRADES[(rank - 1) as usize],
        _ => "",
    }
}

/// 用户数据页：Dioxus 版式（可点击的用户行 + 下钻弹窗），见 `user_data.rs`。
fn user_data_page(st: &AppState) -> VNode {
    crate::user_data::page(st)
}

/// 进化链数据页：Dioxus 版式，行可点击（点行 = 打开编辑器）。
fn evolution_data_page(st: &AppState) -> VNode {
    let shape = crate::list_page::DxTableShape {
        columns: &["ID", "来源", "目标", "规则", "优先级"],
        kind: "evolution",
        empty_hint: None,
        rows: Box::new(|st: &AppState| {
            st.evolution
                .rows
                .get()
                .iter()
                .map(|item| {
                    let id = json_u64(item, "id");
                    let cells: Vec<String> = evolution_cells(item);
                    let edit_state = st.clone();
                    rsx! {
                        tr {
                            class: "admin-table-row--clickable",
                            onclick: move |_: tairitsu_vdom::MouseEvent| {
                                open_evolution_edit(&edit_state, id)
                            },
                            ..cells
                                .into_iter()
                                .map(|text| {
                                    rsx! {
                                        td { "{text}" }
                                    }
                                })
                                .collect::<Vec<VNode>>()
                        }
                    }
                })
                .collect::<Vec<VNode>>()
        }),
    };
    let new_state = st.clone();
    let on_new: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || open_evolution_new(&new_state));
    let page = crate::list_page::dx_table_page(
        st,
        crate::state::EVOLUTION_SPEC,
        &st.evolution,
        "evolution",
        shape,
        Some(("新增规则", on_new)),
    );
    rsx! {
        div {
            ..vec![page, evolution_editor_modal(st)]
        }
    }
}

/// 进化链行：ID / 来源 / 目标 / 规则 / 优先级（Dioxus `EvolutionRow`）。
///
/// 来源 / 目标是「名称 (#id)」，名字为空时只剩 `#id`；规则列是
/// `evolution_rule_label` 把 `condition` 翻译成的一句话，与 Dioxus 版逐字相同。
fn evolution_cells(item: &serde_json::Value) -> Vec<String> {
    let id = row_id(item);
    let source_id = json_u64(item, "source_id");
    let target_id = json_u64(item, "target_id");
    let source_name = json_str(item, "source_name");
    let target_name = json_str(item, "target_name");
    let source = if source_name.is_empty() {
        format!("#{source_id}")
    } else {
        format!("{source_name} (#{source_id})")
    };
    let target = if target_name.is_empty() {
        format!("#{target_id}")
    } else {
        format!("{target_name} (#{target_id})")
    };
    let rule = evolution_rule_label(item.get("condition"));
    let priority = json_u64(item, "priority").to_string();
    vec![id, source, target, rule, priority]
}

/// Dioxus `evolution_rule_label` 的镜像：按 `EvolutionLimitType`（untagged，
/// 按字段名判别）的形状把条件翻成一句话。文案与 Dioxus 版逐字相同。
fn evolution_rule_label(condition: Option<&serde_json::Value>) -> String {
    let Some(c) = condition else {
        return String::new();
    };
    let obj = c.as_object();
    let get = |k: &str| obj.and_then(|o| o.get(k));
    if let Some(v) = get("min_level").and_then(serde_json::Value::as_u64) {
        return format!("最低等级 Lv.{v}");
    }
    if let Some(v) = get("use_item").and_then(serde_json::Value::as_u64) {
        let name = get("item_name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        return if name.is_empty() {
            format!("使用道具 #{v}")
        } else {
            format!("使用道具: {name}")
        };
    }
    if let Some(v) = get("min_intimacy").and_then(serde_json::Value::as_u64) {
        return format!("亲密度达到 {v}");
    }
    if let Some(v) = get("compare_attack_and_defense").and_then(serde_json::Value::as_str) {
        return match v {
            "equal" => "攻击和防御相等",
            "greater" => "攻击大于防御",
            "less" => "攻击小于防御",
            _ => "",
        }
        .to_string();
    }
    if let Some(v) = get("random").and_then(serde_json::Value::as_f64) {
        return format!("随机概率 {:.0}%", v * 100.0);
    }
    // PokemonSex 以 snake_case 序列化（male / female / unknown）。
    if let Some(v) = get("sex").and_then(serde_json::Value::as_str) {
        return match v {
            "male" => "雄性",
            "female" => "雌性",
            _ => "未知性别",
        }
        .to_string();
    }
    if let Some(v) = get("is_bag_have_chairs").and_then(serde_json::Value::as_bool) {
        return if v {
            "背包有空位"
        } else {
            "背包没有空位"
        }
        .to_string();
    }
    String::new()
}

/// 技能数据页：Dioxus 版式（行可点击；名称是一个 `skill-edit-{id}` 按钮）。
fn skill_data_page(st: &AppState) -> VNode {
    let shape = crate::list_page::DxTableShape {
        columns: &["ID", "名称", "最低等级", "充能次数", "可用种族数"],
        kind: "skill",
        empty_hint: None,
        rows: Box::new(|st: &AppState| {
            st.skill
                .rows
                .get()
                .iter()
                .map(|item| {
                    let id = json_u64(item, "id");
                    let name = json_str(item, "name");
                    let level = json_u64(item, "min_level_limit").to_string();
                    let uses = json_u64(item, "use_times_limit").to_string();
                    let species_count = item
                        .get("available_pokemons")
                        .and_then(|l| l.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0)
                        .to_string();
                    let edit_state = st.clone();
                    let name_edit_state = st.clone();
                    let id_text = id.to_string();
                    let row_testid = format!("skill-row-{id}");
                    let edit_testid = format!("skill-edit-{id}");
                    let edit_label = format!("编辑技能 {id}");
                    rsx! {
                        tr {
                            class: "admin-table-row--clickable",
                            "data-testid": row_testid.as_str(),
                            onclick: move |_: tairitsu_vdom::MouseEvent| {
                                open_skill_edit(&edit_state, id)
                            },
                            td { "{id_text}" }
                            td {
                                button {
                                    class: "admin-btn",
                                    "type": "button",
                                    "data-testid": edit_testid.as_str(),
                                    "aria-label": edit_label.as_str(),
                                    onclick: move |event: tairitsu_vdom::MouseEvent| {
                                        event.stop_propagation();
                                        open_skill_edit(&name_edit_state, id)
                                    },
                                    "{name}"
                                }
                            }
                            td { "{level}" }
                            td { "{uses}" }
                            td { "{species_count}" }
                        }
                    }
                })
                .collect::<Vec<VNode>>()
        }),
    };
    let new_state = st.clone();
    let on_new: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || open_skill_new(&new_state));
    let page = crate::list_page::dx_table_page(
        st,
        crate::state::SKILL_SPEC,
        &st.skill,
        "skill",
        shape,
        Some(("新增技能", on_new)),
    );
    rsx! {
        div {
            ..vec![page, skill_editor_modal(st)]
        }
    }
}

/// 效果数据页：Dioxus 版式（类型化参数编辑器 + 带 testid 的行操作），
/// 见 `effect_data.rs`。
fn effect_data_page(st: &AppState) -> VNode {
    crate::effect_data::page(st)
}

// ---------------------------------------------------------------------------
// 编辑器保存的公共收尾
// ---------------------------------------------------------------------------

/// 编辑器保存成功后的收尾（对齐 Dioxus 各页 `save_*_payload`）：关弹窗，
/// 把服务端返回的记录就地写回列表（新增插到最前、总数 +1，编辑原位替换），
/// 不整表重载；提示文案由调用方按 Dioxus 的句子给。
pub fn finish_entity_save(
    ls: &crate::state::ListState,
    is_new: bool,
    saved: serde_json::Value,
    new_text: impl Fn(u64) -> String,
    edit_text: impl Fn(u64) -> String,
) {
    let mut rows = ls.rows.get();
    let id = json_u64(&saved, "id");
    if is_new {
        rows.insert(0, saved);
        ls.total.inner().set(ls.total.get() + 1);
        ls.loaded_count.inner().set(ls.loaded_count.get() + 1);
        crate::state::push_toast(ToastKind::Success, new_text(id));
    } else if let Some(pos) = rows.iter().position(|row| json_u64(row, "id") == id) {
        rows[pos] = saved;
        crate::state::push_toast(ToastKind::Success, edit_text(id));
    }
    ls.rows.inner().set(rows);
}

/// 编辑器保存失败：弹窗留着、草稿不动，错误既写在弹窗里也弹一条错误提示
/// （浏览器回归按 `.admin-toast--error` 读服务端给的原因）。
pub fn entity_save_failed(error_text: &str) {
    crate::state::push_toast(ToastKind::Error, error_text.to_string());
}

// ---------------------------------------------------------------------------
// 宝可梦编辑弹窗（切片 8）
// ---------------------------------------------------------------------------

const STAT_KEYS: [&str; 6] = [
    "hit_points",
    "attack",
    "defense",
    "special_attack",
    "special_defense",
    "speed",
];
const STAT_LABELS: [&str; 6] = ["HP", "攻击", "防御", "特攻", "特防", "速度"];

/// 打开新增弹窗（默认骨架）。
pub fn open_pokemon_new(state: &AppState) {
    let ed = state.pokemon_editor.clone();
    ed.editing_id.inner().set(None);
    ed.name.inner().set(String::new());
    ed.description.inner().set(String::new());
    ed.cost.inner().set("0".to_string());
    ed.is_selling.inner().set(false);
    ed.stat
        .inner()
        .set(std::array::from_fn(|_| "50".to_string()));
    ed.base
        .inner()
        .set(std::array::from_fn(|_| "0".to_string()));
    ed.kind1.inner().set("普通".to_string());
    ed.kind2.inner().set(String::new());
    ed.is_legendary.inner().set(false);
    // 表单未覆盖字段的默认值：服务端要求这些键存在。
    ed.extra_json.inner().set(
        serde_json::json!({
            "sex_weight": 0.5,
            "map_ids": [],
            "evolution_info_ids": [],
            "capture_weight": 0,
            "meet_weight": 0,
            "birth_order": 0,
            "strength_weight": 0,
            "drop_money_range": [0, 0]
        })
        .to_string(),
    );
    ed.err.inner().set(None);
    ed.open.inner().set(true);
    crate::request_remount();
}

/// 打开编辑弹窗（从当前行数据填充表单）。
pub fn open_pokemon_edit(state: &AppState, id: u64) {
    let ed = state.pokemon_editor.clone();
    let row = state
        .pokemon
        .rows
        .get()
        .into_iter()
        .find(|r| json_u64(r, "id") == id);
    let Some(row) = row else { return };
    ed.editing_id.inner().set(Some(id));
    ed.name.inner().set(json_str(&row, "name"));
    ed.description.inner().set(json_str(&row, "description"));
    ed.cost.inner().set(json_u64(&row, "cost").to_string());
    ed.is_selling.inner().set(json_bool(&row, "is_selling"));
    let stat = row.get("initial_statistic").cloned().unwrap_or_default();
    let base = row.get("initial_base_points").cloned().unwrap_or_default();
    ed.stat.inner().set(std::array::from_fn(|i| {
        stat.get(STAT_KEYS[i])
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .to_string()
    }));
    ed.base.inner().set(std::array::from_fn(|i| {
        base.get(STAT_KEYS[i])
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .to_string()
    }));
    // kind: ["fire", null] → 中文名（kind_name 反向查表）
    let kinds: Vec<&str> = row
        .get("kind")
        .and_then(|k| k.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
        .unwrap_or_default();
    let to_cn = |code: &str| -> String {
        let name = kind_name(code);
        if name == "？" {
            String::new()
        } else {
            name.to_string()
        }
    };
    ed.kind1
        .inner()
        .set(kinds.first().map(|k| to_cn(k)).unwrap_or_default());
    ed.kind2
        .inner()
        .set(kinds.get(1).map(|k| to_cn(k)).unwrap_or_default());
    ed.is_legendary.inner().set(json_bool(&row, "is_legendary"));
    // 未覆盖字段原样保留（避免保存时丢数据）。
    let extra = serde_json::json!({
        "sex_weight": row.get("sex_weight").cloned().unwrap_or(serde_json::Value::Null),
        "map_ids": row.get("map_ids").cloned().unwrap_or(serde_json::json!([])),
        "evolution_info_ids": row.get("evolution_info_ids").cloned().unwrap_or(serde_json::json!([])),
        "capture_weight": json_u64(&row, "capture_weight"),
        "meet_weight": json_u64(&row, "meet_weight"),
        "birth_order": json_u64(&row, "birth_order"),
        "strength_weight": json_u64(&row, "strength_weight"),
        "drop_money_range": row.get("drop_money_range").cloned().unwrap_or(serde_json::json!([0, 0])),
    });
    ed.extra_json
        .inner()
        .set(serde_json::to_string_pretty(&extra).unwrap_or_default());
    ed.err.inner().set(None);
    ed.open.inner().set(true);
    crate::request_remount();
}

pub fn close_pokemon_editor(state: &AppState) {
    state.pokemon_editor.open.inner().set(false);
    crate::request_remount();
}

/// 切换编辑器的两个布尔开关（出售中 / 神兽）。
pub fn toggle_pokemon_editor_flag(state: &AppState, which: &str) {
    let ed = state.pokemon_editor.clone();
    match which {
        "selling" => ed.is_selling.inner().set(!ed.is_selling.get()),
        "legendary" => ed.is_legendary.inner().set(!ed.is_legendary.get()),
        _ => {}
    }
    crate::request_remount();
}

/// 表单字段变更（key 见编辑器的 `data-test-adm-pkf`）。数组字段用
/// `stat:i` / `base:i` 形式。
pub fn set_pokemon_editor_field(state: &AppState, key: &str, value: &str, checked: bool) {
    let ed = state.pokemon_editor.clone();
    match key {
        "name" => ed.name.inner().set(value.to_string()),
        "description" => ed.description.inner().set(value.to_string()),
        "cost" => ed.cost.inner().set(value.to_string()),
        "selling" => ed.is_selling.inner().set(checked),
        "kind1" => ed.kind1.inner().set(value.to_string()),
        "kind2" => ed.kind2.inner().set(value.to_string()),
        "legendary" => ed.is_legendary.inner().set(checked),
        "extra" => ed.extra_json.inner().set(value.to_string()),
        _ => {
            if let Some((group, idx)) = key.split_once(':') {
                if let Ok(i) = idx.parse::<usize>() {
                    if i < 6 {
                        if group == "stat" {
                            let mut arr = ed.stat.get();
                            arr[i] = value.to_string();
                            ed.stat.inner().set(arr);
                        } else if group == "base" {
                            let mut arr = ed.base.get();
                            arr[i] = value.to_string();
                            ed.base.inner().set(arr);
                        }
                    }
                }
            }
        }
    }
    crate::request_remount();
}

/// 提交：组装完整 PokemonType JSON → set/insert。
pub fn submit_pokemon_editor(state: &AppState) {
    let ed = state.pokemon_editor.clone();
    if ed.saving.get() {
        return;
    }
    let name = ed.name.get().trim().to_string();
    if name.is_empty() {
        ed.err.inner().set(Some("名称不能为空".to_string()));
        crate::request_remount();
        return;
    }
    // extra JSON 必须合法（承载表单未覆盖字段）。
    let extra: serde_json::Value = match serde_json::from_str(&ed.extra_json.get()) {
        Ok(v) => v,
        Err(e) => {
            ed.err.inner().set(Some(format!("扩展字段 JSON 无效：{e}")));
            crate::request_remount();
            return;
        }
    };
    let stat = ed.stat.get();
    let base = ed.base.get();
    let parse_num = |s: &str| s.trim().parse::<u64>().unwrap_or(0);
    // 个体值 0-255、努力值 0-3（服务端硬校验）。
    if stat.iter().any(|s| parse_num(s) > 255) {
        ed.err
            .inner()
            .set(Some("初始个体值必须在 0-255".to_string()));
        crate::request_remount();
        return;
    }
    if base.iter().any(|s| parse_num(s) > 3) {
        ed.err.inner().set(Some("初始努力值必须在 0-3".to_string()));
        crate::request_remount();
        return;
    }
    let kind_code = |cn: &str| -> serde_json::Value {
        match reverse_kind_name(cn.trim()) {
            Some(code) => serde_json::json!(code),
            None => serde_json::Value::Null,
        }
    };
    let kind2 = kind_code(&ed.kind2.get());
    // 属性 1 必填：服务端会把 null 写进 xs 列（translate_kind_id_to_chinese_kind
    // 的 default 分支返回 null），落库后该宠物无法按属性筛选。
    if kind_code(&ed.kind1.get()).is_null() {
        ed.err.inner().set(Some(
            "属性 1 必须是合法中文属性名（如 火/水/电）".to_string(),
        ));
        crate::request_remount();
        return;
    }
    let mut payload = serde_json::json!({
        "name": name,
        "description": ed.description.get(),
        "cost": parse_num(&ed.cost.get()),
        "is_selling": ed.is_selling.get(),
        "initial_statistic": {
            STAT_KEYS[0]: parse_num(&stat[0]),
            STAT_KEYS[1]: parse_num(&stat[1]),
            STAT_KEYS[2]: parse_num(&stat[2]),
            STAT_KEYS[3]: parse_num(&stat[3]),
            STAT_KEYS[4]: parse_num(&stat[4]),
            STAT_KEYS[5]: parse_num(&stat[5]),
        },
        "initial_base_points": {
            STAT_KEYS[0]: parse_num(&base[0]),
            STAT_KEYS[1]: parse_num(&base[1]),
            STAT_KEYS[2]: parse_num(&base[2]),
            STAT_KEYS[3]: parse_num(&base[3]),
            STAT_KEYS[4]: parse_num(&base[4]),
            STAT_KEYS[5]: parse_num(&base[5]),
        },
        "kind": [kind_code(&ed.kind1.get()), kind2],
        "is_legendary": ed.is_legendary.get(),
    });
    let Some(extra_obj) = extra.as_object() else {
        ed.err
            .inner()
            .set(Some("扩展字段必须是一个 JSON 对象".to_string()));
        crate::request_remount();
        return;
    };
    if let Some(dst) = payload.as_object_mut() {
        for (k, v) in extra_obj {
            dst.insert(k.clone(), v.clone());
        }
        // 服务端会无条件读这些键（foreach / 下标），缺一个就落 PHP 警告。
        for (k, default) in [
            ("sex_weight", serde_json::Value::Null),
            ("map_ids", serde_json::json!([])),
            ("evolution_info_ids", serde_json::json!([])),
            ("capture_weight", serde_json::json!(0)),
            ("meet_weight", serde_json::json!(0)),
            ("birth_order", serde_json::json!(0)),
            ("strength_weight", serde_json::json!(0)),
            ("drop_money_range", serde_json::json!([0, 0])),
        ] {
            dst.entry(k.to_string()).or_insert(default);
        }
    }
    let editing = ed.editing_id.get();
    let is_new = editing.is_none();
    if state.busy.get() {
        return;
    }
    if let Some(id) = editing {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("id".to_string(), serde_json::json!(id));
        }
    }
    let body = payload.to_string();
    ed.saving.inner().set(true);
    ed.err.inner().set(None);
    state.set_busy(true);
    crate::request_remount();
    let st = state.clone();
    let on_done: Box<dyn FnOnce(Result<serde_json::Value, String>)> = Box::new(move |result| {
        let ed = st.pokemon_editor.clone();
        match result {
            Ok(saved) => {
                ed.open.inner().set(false);
                ed.saving.inner().set(false);
                finish_entity_save(
                    &st.pokemon,
                    is_new,
                    saved,
                    |id| format!("已新增宠物 #{id}"),
                    |id| format!("宠物 #{id} 已更新"),
                );
                st.set_busy(false);
                crate::request_remount();
            }
            Err(e) => {
                ed.saving.inner().set(false);
                ed.err.inner().set(Some(format!("保存失败：{e}")));
                entity_save_failed(&format!("保存宠物失败: {e}"));
                st.set_busy(false);
                crate::request_remount();
            }
        }
    });
    if editing.is_some() {
        crate::api::set_entity("pokemon_type", body, on_done);
    } else {
        crate::api::insert_entity("pokemon_type", body, on_done);
    }
}

/// 宠物编辑器六维格子的 DOM 键与字段名：两栏都在循环里生成，`hk::text_field`
/// 靠键拼出稳定的 id。
const PK_STAT_KEYS: [&str; 6] = [
    "pk-stat-0",
    "pk-stat-1",
    "pk-stat-2",
    "pk-stat-3",
    "pk-stat-4",
    "pk-stat-5",
];
const PK_STAT_FIELDS: [&str; 6] = ["stat:0", "stat:1", "stat:2", "stat:3", "stat:4", "stat:5"];
const PK_BASE_KEYS: [&str; 6] = [
    "pk-base-0",
    "pk-base-1",
    "pk-base-2",
    "pk-base-3",
    "pk-base-4",
    "pk-base-5",
];
const PK_BASE_FIELDS: [&str; 6] = ["base:0", "base:1", "base:2", "base:3", "base:4", "base:5"];

/// `hk::text_field` 的 `Setter` 形状适配：文本字段不带勾选态。
fn set_pokemon_editor_text(state: &AppState, key: &str, value: &str) {
    set_pokemon_editor_field(state, key, value, false);
}

/// 编辑弹窗渲染（未打开时为空 VNode）。字段全部是 hikari 控件：Input、
/// Switch、Textarea，外壳是 `hk::modal`。布尔两项原先是「商店出售：是/否」
/// 双态按钮——那时读不到 checkbox 的勾选态；现在走 Switch 的 `on_change`。
fn pokemon_editor_modal(st: &AppState) -> VNode {
    let ed = st.pokemon_editor.clone();
    if !ed.open.get() {
        return VNode::empty();
    }
    let editing = ed.editing_id.get();
    let title = match editing {
        Some(id) => format!("编辑宠物 #{id}"),
        None => "新增宠物".to_string(),
    };
    let saving = ed.saving.get();
    let err = ed.err.get();
    let stat = ed.stat.get();
    let base = ed.base.get();
    // Dioxus 的 save_text：新增是「创建记录」，编辑是「保存修改」；提交中只禁用不改文案。
    let save_label = if editing.is_some() {
        "保存修改"
    } else {
        "创建记录"
    };

    let set: crate::hk::Setter = set_pokemon_editor_text;
    let mut stat_inputs: Vec<VNode> = Vec::new();
    let mut base_inputs: Vec<VNode> = Vec::new();
    for i in 0..6 {
        stat_inputs.push(crate::hk::text_field(
            st,
            set,
            PK_STAT_KEYS[i],
            PK_STAT_FIELDS[i],
            STAT_LABELS[i],
            stat[i].clone(),
            "number",
        ));
        base_inputs.push(crate::hk::text_field(
            st,
            set,
            PK_BASE_KEYS[i],
            PK_BASE_FIELDS[i],
            STAT_LABELS[i],
            base[i].clone(),
            "number",
        ));
    }

    let err_block = match err {
        Some(e) => rsx! { p { class: "adm-editor-error", "{e}" } },
        None => VNode::empty(),
    };

    // 各处理器各持一份状态句柄（闭包要求 'static）。
    let overlay_close_state = st.clone();
    let cancel_close_state = st.clone();
    let save_state = st.clone();
    let selling_state = st.clone();
    let legendary_state = st.clone();

    let cancel = crate::hk::HkAction::new("取消", ButtonVariant::Secondary, move || {
        close_pokemon_editor(&cancel_close_state)
    })
    .disabled(saving);
    let save = crate::hk::HkAction::new(save_label, ButtonVariant::Primary, move || {
        submit_pokemon_editor(&save_state)
    })
    .disabled(saving);

    // 开关的标签由 FormField 出，Switch 自己那份留空——两处都给会在同一格里
    // 画两遍（与全局配置页同一写法）。
    let selling = crate::hk::switch(ed.is_selling.get(), "", move || {
        toggle_pokemon_editor_flag(&selling_state, "selling")
    });
    let legendary = crate::hk::switch(ed.is_legendary.get(), "", move || {
        toggle_pokemon_editor_flag(&legendary_state, "legendary")
    });
    let fields: Vec<VNode> = vec![
        crate::hk::text_field(st, set, "pk-name", "name", "名称", ed.name.get(), "text"),
        crate::hk::text_field(st, set, "pk-cost", "cost", "售价", ed.cost.get(), "number"),
        crate::hk::text_field(
            st,
            set,
            "pk-kind1",
            "kind1",
            "属性 1（中文，如 火）",
            ed.kind1.get(),
            "text",
        ),
        crate::hk::text_field(
            st,
            set,
            "pk-kind2",
            "kind2",
            "属性 2（可空）",
            ed.kind2.get(),
            "text",
        ),
        crate::hk::form_field("商店出售", None, selling),
        crate::hk::form_field("神兽", None, legendary),
    ];
    let body: Vec<VNode> = vec![
        rsx! {
            div { class: "adm-editor-grid", ..fields }
        },
        crate::hk::textarea_field(
            st,
            set,
            "pk-description",
            "description",
            "描述",
            ed.description.get(),
            2,
        ),
        rsx! {
            div { class: "adm-editor-section-title", "初始个体值（0-255）" }
        },
        rsx! {
            div { class: "adm-editor-grid", ..stat_inputs }
        },
        rsx! {
            div { class: "adm-editor-section-title", "初始努力值（0-3）" }
        },
        rsx! {
            div { class: "adm-editor-grid", ..base_inputs }
        },
        crate::hk::textarea_field(
            st,
            set,
            "pk-extra",
            "extra",
            "扩展字段 JSON（sex_weight / map_ids / evolution_info_ids / capture_weight / meet_weight / birth_order / strength_weight / drop_money_range）",
            ed.extra_json.get(),
            8,
        ),
        err_block,
    ];
    crate::hk::modal(
        &title,
        "lg",
        move || close_pokemon_editor(&overlay_close_state),
        rsx! {
            div {
                class: "adm-editor-body",
                "data-test-adm-pk-modal": "1",
                ..body
            }
        },
        vec![cancel, save],
    )
}

// ---------------------------------------------------------------------------
// 物品编辑弹窗（切片 9）
// ---------------------------------------------------------------------------

/// effects 的 11 个字段，顺序与表单渲染/提交一致。
const ITEM_EFFECT_KEYS: [&str; 11] = [
    "add_hit_points",
    "add_experience",
    "add_level",
    "add_intimacy",
    "attribute_add_hit_points",
    "attribute_add_attack",
    "attribute_add_defense",
    "attribute_add_special_attack",
    "attribute_add_special_defense",
    "attribute_add_speed",
    "capture",
];

const ITEM_EFFECT_LABELS: [&str; 11] = [
    "恢复 HP",
    "增加经验",
    "增加等级",
    "增加好感",
    "HP+",
    "攻击+",
    "防御+",
    "特攻+",
    "特防+",
    "速度+",
    "捕获率修正",
];

/// 类型 → (中文名, 附加值输入框提示)。药品无附加值，其余四种都要。
fn item_tag_kinds() -> [(&'static str, &'static str, Option<&'static str>); 5] {
    [
        ("drug", "药品", None),
        ("ball", "宠物球", Some("宠物球 ID")),
        ("evolution", "升级素材", Some("进化素材 ID")),
        ("armor", "装备", Some("部位：head/necklace/weapon/armor")),
        ("special", "特殊物品", Some("特殊物品标识文本")),
    ]
}

/// 从当前行载荷还原 (tag_kind, tag_value)。
fn item_tag_parts(item: &serde_json::Value) -> (String, String) {
    let Some(obj) = item.get("tag").and_then(|t| t.as_object()) else {
        return ("drug".to_string(), String::new());
    };
    let Some((key, value)) = obj.iter().next() else {
        return ("drug".to_string(), String::new());
    };
    let text = match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    (key.clone(), text)
}

/// 把表单里的 (tag_kind, tag_value) 还原成服务端要的 tag 对象。
/// 药品发 `{"drug":null}`（translator 认这个形态，也认裸 "drug"）。
fn item_tag_payload(kind: &str, value: &str) -> serde_json::Value {
    match kind {
        "ball" => serde_json::json!({ "ball": value.trim().parse::<u64>().unwrap_or(0) }),
        "evolution" => serde_json::json!({ "evolution": value.trim().parse::<u64>().unwrap_or(0) }),
        "special" => serde_json::json!({ "special": value }),
        "armor" => {
            let site = match value.trim() {
                "head" | "necklace" | "weapon" | "armor" => value.trim().to_string(),
                _ => "head".to_string(),
            };
            serde_json::json!({ "armor": site })
        }
        _ => serde_json::json!({ "drug": serde_json::Value::Null }),
    }
}

pub fn open_item_new(state: &AppState) {
    let ed = state.item_editor.clone();
    ed.editing_id.inner().set(None);
    ed.name.inner().set(String::new());
    ed.img_name.inner().set(String::new());
    ed.description.inner().set(String::new());
    ed.price.inner().set("0".to_string());
    ed.is_selling.inner().set(false);
    ed.tag_kind.inner().set("drug".to_string());
    ed.tag_value.inner().set(String::new());
    ed.min_level.inner().set("0".to_string());
    ed.kind_require.inner().set(String::new());
    ed.effects
        .inner()
        .set(std::array::from_fn(|_| "0".to_string()));
    ed.err.inner().set(None);
    ed.open.inner().set(true);
    crate::request_remount();
}

pub fn open_item_edit(state: &AppState, id: u64) {
    let ed = state.item_editor.clone();
    let row = state
        .item
        .rows
        .get()
        .into_iter()
        .find(|r| json_u64(r, "id") == id);
    let Some(row) = row else { return };
    ed.editing_id.inner().set(Some(id));
    ed.name.inner().set(json_str(&row, "name"));
    ed.img_name.inner().set(json_str(&row, "img_name"));
    ed.description.inner().set(json_str(&row, "description"));
    ed.price.inner().set(json_u64(&row, "price").to_string());
    ed.is_selling.inner().set(json_bool(&row, "is_selling"));
    let (kind, value) = item_tag_parts(&row);
    ed.tag_kind.inner().set(kind);
    ed.tag_value.inner().set(value);
    let limits = row.get("limits").cloned().unwrap_or_default();
    ed.min_level.inner().set(
        limits
            .get("min_level")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .to_string(),
    );
    // kind_require 是英文 id（服务端 translate_chinese_kind_to_kind_id 的产物）
    let kind_req = limits
        .get("kind_require")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let cn = kind_name(kind_req);
    ed.kind_require.inner().set(if cn == "？" {
        String::new()
    } else {
        cn.to_string()
    });
    let effects = row.get("effects").cloned().unwrap_or_default();
    ed.effects.inner().set(std::array::from_fn(|i| {
        effects
            .get(ITEM_EFFECT_KEYS[i])
            .and_then(|v| v.as_i64())
            .unwrap_or(0)
            .to_string()
    }));
    ed.err.inner().set(None);
    ed.open.inner().set(true);
    crate::request_remount();
}

pub fn close_item_editor(state: &AppState) {
    state.item_editor.open.inner().set(false);
    crate::request_remount();
}

pub fn set_item_editor_field(state: &AppState, key: &str, value: &str) {
    let ed = state.item_editor.clone();
    match key {
        "name" => ed.name.inner().set(value.to_string()),
        "img_name" => ed.img_name.inner().set(value.to_string()),
        "description" => ed.description.inner().set(value.to_string()),
        "price" => ed.price.inner().set(value.to_string()),
        "tag_kind" => ed.tag_kind.inner().set(value.to_string()),
        "tag_value" => ed.tag_value.inner().set(value.to_string()),
        "min_level" => ed.min_level.inner().set(value.to_string()),
        "kind_require" => ed.kind_require.inner().set(value.to_string()),
        _ => {
            if let Some(idx) = key.strip_prefix("effect:") {
                if let Ok(i) = idx.parse::<usize>() {
                    if i < 11 {
                        let mut arr = ed.effects.get();
                        arr[i] = value.to_string();
                        ed.effects.inner().set(arr);
                    }
                }
            }
        }
    }
    crate::request_remount();
}

pub fn toggle_item_editor_selling(state: &AppState) {
    let ed = state.item_editor.clone();
    ed.is_selling.inner().set(!ed.is_selling.get());
    crate::request_remount();
}

pub fn submit_item_editor(state: &AppState) {
    let ed = state.item_editor.clone();
    if ed.saving.get() {
        return;
    }
    let name = ed.name.get().trim().to_string();
    if name.is_empty() {
        ed.err.inner().set(Some("名称不能为空".to_string()));
        crate::request_remount();
        return;
    }
    // 非药品类型必须有可解析的附加值：服务端 translator 对缺键直接报错退出，
    // 提前拦住能给出更清楚的原因。
    let tag_kind = ed.tag_kind.get();
    let tag_value = ed.tag_value.get();
    if (tag_kind == "ball" || tag_kind == "evolution") && tag_value.trim().parse::<u64>().is_err() {
        ed.err
            .inner()
            .set(Some("该类型需要一个非负整数 ID".to_string()));
        crate::request_remount();
        return;
    }
    if tag_kind == "armor" && !matches!(tag_value.trim(), "head" | "necklace" | "weapon" | "armor")
    {
        ed.err.inner().set(Some(
            "装备部位必须是 head/necklace/weapon/armor".to_string(),
        ));
        crate::request_remount();
        return;
    }
    // 种族限制：服务端拿英文 id 写库，非法中文名会被翻成 null 再写成空串。
    let kind_req = ed.kind_require.get();
    let kind_req_trim = kind_req.trim();
    let kind_payload = if kind_req_trim.is_empty() {
        serde_json::Value::Null
    } else {
        let code = reverse_kind_name(kind_req_trim);
        if code.is_none() {
            ed.err
                .inner()
                .set(Some(format!("种族限制「{kind_req_trim}」不是合法属性名")));
            crate::request_remount();
            return;
        }
        serde_json::json!(code.unwrap())
    };
    let effects = ed.effects.get();
    let parse_i64 = |s: &str| s.trim().parse::<i64>().unwrap_or(0);
    let mut effects_payload = serde_json::Map::new();
    for i in 0..11 {
        effects_payload.insert(
            ITEM_EFFECT_KEYS[i].to_string(),
            serde_json::json!(parse_i64(&effects[i])),
        );
    }
    let mut payload = serde_json::json!({
        "name": name,
        "img_name": ed.img_name.get(),
        "description": ed.description.get(),
        "price": ed.price.get().trim().parse::<u64>().unwrap_or(0),
        "is_selling": ed.is_selling.get(),
        "tag": item_tag_payload(&tag_kind, &tag_value),
        "limits": {
            "min_level": ed.min_level.get().trim().parse::<u64>().unwrap_or(0),
            "kind_require": kind_payload,
        },
        "effects": serde_json::Value::Object(effects_payload),
    });
    let editing = ed.editing_id.get();
    let is_new = editing.is_none();
    if state.busy.get() {
        return;
    }
    if let Some(id) = editing {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("id".to_string(), serde_json::json!(id));
        }
    }
    let body = payload.to_string();
    ed.saving.inner().set(true);
    ed.err.inner().set(None);
    state.set_busy(true);
    crate::request_remount();
    let st = state.clone();
    let on_done: Box<dyn FnOnce(Result<serde_json::Value, String>)> = Box::new(move |result| {
        let ed = st.item_editor.clone();
        match result {
            Ok(saved) => {
                ed.open.inner().set(false);
                ed.saving.inner().set(false);
                finish_entity_save(
                    &st.item,
                    is_new,
                    saved,
                    |id| format!("已新增道具 #{id}"),
                    |id| format!("道具 #{id} 已更新"),
                );
                st.set_busy(false);
                crate::request_remount();
            }
            Err(e) => {
                ed.saving.inner().set(false);
                ed.err.inner().set(Some(format!("保存失败：{e}")));
                entity_save_failed(&format!("保存道具失败: {e}"));
                st.set_busy(false);
                crate::request_remount();
            }
        }
    });
    if editing.is_some() {
        crate::api::set_entity("item_type", body, on_done);
    } else {
        crate::api::insert_entity("item_type", body, on_done);
    }
}

/// 中文属性名 → 英文 id（kind_name 的反向；供筛选/表单复用）。
fn reverse_kind_name(cn: &str) -> Option<&'static str> {
    const CODES: [&str; 18] = [
        "normal", "fire", "water", "grass", "electric", "ice", "fighting", "poison", "ground",
        "flying", "psychic", "bug", "rock", "ghost", "dragon", "dark", "steel", "fairy",
    ];
    CODES.into_iter().find(|c| kind_name(c) == cn)
}

fn item_editor_modal(st: &AppState) -> VNode {
    let ed = st.item_editor.clone();
    if !ed.open.get() {
        return VNode::empty();
    }
    let editing = ed.editing_id.get();
    let title = match editing {
        Some(id) => format!("编辑物品 #{id}"),
        None => "新增物品".to_string(),
    };
    let saving = ed.saving.get();
    let err = ed.err.get();
    let effects = ed.effects.get();
    let tag_kind = ed.tag_kind.get();
    let tag_value = ed.tag_value.get();
    // Dioxus 的 save_text：新增是「创建记录」，编辑是「保存修改」；提交中只禁用不改文案。
    let save_label = if editing.is_some() {
        "保存修改"
    } else {
        "创建记录"
    };

    let set: crate::hk::Setter = set_item_editor_field;
    let kind_options: Vec<(String, String)> = item_tag_kinds()
        .into_iter()
        .map(|(code, label, _)| ((*code).to_string(), (*label).to_string()))
        .collect();
    // 附加值输入框（药品没有）。它的标签就是该类型那句提示。
    let extra_label = item_tag_kinds()
        .into_iter()
        .find(|(code, _, _)| *code == tag_kind)
        .and_then(|(_, _, hint)| hint)
        .unwrap_or("");
    let tag_extra = if tag_kind == "drug" {
        rsx! { p { class: "adm-editor-hint", "药品无附加配置" } }
    } else {
        crate::hk::text_field(
            st,
            set,
            "it-tag-value",
            "tag_value",
            extra_label,
            tag_value,
            "text",
        )
    };

    let mut effect_inputs: Vec<VNode> = Vec::new();
    for (i, effect) in effects.iter().enumerate() {
        effect_inputs.push(crate::hk::text_field(
            st,
            set,
            &format!("it-effect-{i}"),
            &format!("effect:{i}"),
            ITEM_EFFECT_LABELS[i],
            effect.clone(),
            "number",
        ));
    }

    let err_block = match err {
        Some(e) => rsx! { p { class: "adm-editor-error", "{e}" } },
        None => VNode::empty(),
    };
    let img_name = ed.img_name.get();
    let img_src = format!("source/plugin/pokemon/images/item/{img_name}.gif");
    let preview = if img_name.trim().is_empty() {
        VNode::empty()
    } else {
        let alt = img_name.clone();
        rsx! {
            img {
                class: "adm-editor-sprite",
                src: img_src,
                alt: alt
            }
        }
    };

    // 各处理器各持一份状态句柄（闭包要求 'static）。
    let overlay_state = st.clone();
    let cancel_state = st.clone();
    let save_state = st.clone();
    let toggle_state = st.clone();

    let cancel = crate::hk::HkAction::new("取消", ButtonVariant::Secondary, move || {
        close_item_editor(&cancel_state)
    })
    .disabled(saving);
    let save = crate::hk::HkAction::new(save_label, ButtonVariant::Primary, move || {
        submit_item_editor(&save_state)
    })
    .disabled(saving);

    // 开关的标签由 FormField 出，Switch 自己那份留空（同一格里只画一遍）。
    let selling = crate::hk::switch(ed.is_selling.get(), "", move || {
        toggle_item_editor_selling(&toggle_state)
    });
    let fields: Vec<VNode> = vec![
        crate::hk::text_field_ph(
            st,
            set,
            "it-name",
            "name",
            "名称",
            ed.name.get(),
            "text",
            Some("道具名称"),
        ),
        crate::hk::text_field(
            st,
            set,
            "it-img-name",
            "img_name",
            "图片文件名（不含扩展名）",
            img_name.clone(),
            "text",
        ),
        crate::hk::text_field(
            st,
            set,
            "it-price",
            "price",
            "价格",
            ed.price.get(),
            "number",
        ),
        crate::hk::text_field(
            st,
            set,
            "it-min-level",
            "min_level",
            "最低等级",
            ed.min_level.get(),
            "number",
        ),
        crate::hk::text_field(
            st,
            set,
            "it-kind-require",
            "kind_require",
            "种族限制（中文名，可空）",
            ed.kind_require.get(),
            "text",
        ),
        crate::hk::form_field("可购买", None, selling),
    ];
    let tag_row: Vec<VNode> = vec![
        crate::hk::select_field(
            st,
            set,
            "it-tag-kind",
            "tag_kind",
            "类型",
            kind_options,
            tag_kind,
        ),
        tag_extra,
    ];
    let body: Vec<VNode> = vec![
        rsx! {
            div { class: "adm-editor-grid", ..fields }
        },
        rsx! {
            div { class: "adm-editor-grid", ..tag_row }
        },
        crate::hk::textarea_field(
            st,
            set,
            "it-description",
            "description",
            "描述",
            ed.description.get(),
            2,
        ),
        rsx! {
            div { class: "adm-editor-section-title", "效果" }
        },
        rsx! {
            div { class: "adm-editor-grid", ..effect_inputs }
        },
        preview,
        err_block,
    ];
    crate::hk::modal(
        &title,
        "lg",
        move || close_item_editor(&overlay_state),
        rsx! {
            div {
                class: "adm-editor-body",
                "data-test-adm-it-modal": "1",
                ..body
            }
        },
        vec![cancel, save],
    )
}

// ---------------------------------------------------------------------------
// 地图编辑弹窗（切片 10）
// ---------------------------------------------------------------------------

/// 地形码 → (英文全名, 中文名)。英文全名是服务端 translate_map_alpha_to_full_name
/// 的输出，反过来也是筛选接受的输入。
const AREA_TYPES: [(&str, &str, &str); 15] = [
    ("l", "plain", "平原"),
    ("g", "grass", "草丛"),
    ("p", "water", "水池"),
    ("s", "sea", "海洋"),
    ("b", "sea_bottom", "海底"),
    ("m", "mountain", "山谷"),
    ("c", "cave", "山洞"),
    ("d", "sand", "沙漠"),
    ("f", "factory", "工厂"),
    ("t", "base", "基地"),
    ("v", "town", "市镇"),
    ("n", "gym", "道馆"),
    ("h", "sky", "天空"),
    ("o", "deep_sea", "深海"),
    ("k", "lava", "熔岩"),
];

pub fn open_map_new(state: &AppState) {
    let ed = state.map_editor.clone();
    ed.editing_id.inner().set(None);
    ed.name.inner().set(String::new());
    ed.area_type.inner().set("l".to_string());
    ed.is_enabled.inner().set(true);
    ed.min_level.inner().set("1".to_string());
    ed.max_level.inner().set("10".to_string());
    ed.min_quality.inner().set("0".to_string());
    ed.mode.inner().set("wild".to_string());
    ed.experience.inner().set("0".to_string());
    ed.experience_increase_times.inner().set("0".to_string());
    ed.bosses_json.inner().set("[]".to_string());
    ed.err.inner().set(None);
    ed.wild.inner().set(Vec::new());
    ed.wild_err.inner().set(None);
    ed.wild_query.inner().set(String::new());
    ed.wild_results.inner().set(Vec::new());
    ed.open.inner().set(true);
    crate::request_remount();
}

pub fn open_map_edit(state: &AppState, id: u64) {
    let ed = state.map_editor.clone();
    let row = state
        .map
        .rows
        .get()
        .into_iter()
        .find(|r| json_u64(r, "id") == id);
    let Some(row) = row else { return };
    ed.editing_id.inner().set(Some(id));
    ed.name.inner().set(json_str(&row, "name"));
    ed.area_type.inner().set(json_str(&row, "area_type"));
    ed.is_enabled.inner().set(json_bool(&row, "is_enabled"));
    ed.min_level
        .inner()
        .set(json_u64(&row, "min_level").to_string());
    ed.max_level
        .inner()
        .set(json_u64(&row, "max_level").to_string());
    ed.min_quality
        .inner()
        .set(json_u64(&row, "min_quality").to_string());
    let mode = json_str(&row, "mode");
    ed.mode.inner().set(if mode.is_empty() {
        "wild".to_string()
    } else {
        mode
    });
    // boss 模式的 experience 在库里是 -1，载荷里已经归零，这里直接用载荷值。
    ed.experience
        .inner()
        .set(json_u64(&row, "experience").to_string());
    ed.experience_increase_times
        .inner()
        .set(json_u64(&row, "experience_increase_times").to_string());
    let bosses = row.get("bosses").cloned().unwrap_or(serde_json::json!([]));
    ed.bosses_json
        .inner()
        .set(serde_json::to_string_pretty(&bosses).unwrap_or_else(|_| "[]".to_string()));
    ed.err.inner().set(None);
    ed.wild.inner().set(Vec::new());
    ed.wild_err.inner().set(None);
    ed.wild_query.inner().set(String::new());
    ed.wild_results.inner().set(Vec::new());
    ed.open.inner().set(true);
    load_wild(state, id);
    crate::request_remount();
}

// -- 地图野怪管理（切片 18，direct_actions） ----------------------------------

fn load_wild(state: &AppState, map_id: u64) {
    let ed = state.map_editor.clone();
    if ed.wild_loading.get() {
        return;
    }
    ed.wild_loading.inner().set(true);
    ed.wild_err.inner().set(None);
    crate::request_remount();
    let st = state.clone();
    crate::api::wild_list(
        map_id,
        Box::new(move |result: Result<Vec<serde_json::Value>, String>| {
            let ed = st.map_editor.clone();
            match result {
                Ok(rows) => {
                    let wild: Vec<(u64, String)> = rows
                        .iter()
                        .map(|r| (json_u64(r, "id"), json_str(r, "name")))
                        .collect();
                    ed.wild.inner().set(wild);
                }
                Err(e) => {
                    ed.wild_err
                        .inner()
                        .set(Some(format!("野怪列表加载失败：{e}")));
                }
            }
            ed.wild_loading.inner().set(false);
            crate::request_remount();
        }),
    );
}

pub fn wild_search(state: &AppState) {
    let ed = state.map_editor.clone();
    if ed.wild_searching.get() {
        return;
    }
    let query = ed.wild_query.get().trim().to_string();
    if query.is_empty() {
        ed.wild_results.inner().set(Vec::new());
        crate::request_remount();
        return;
    }
    let packages = vec![crate::api::filter_package("名称", "contains", &query)];
    let filters = serde_json::Value::Array(packages).to_string();
    ed.wild_searching.inner().set(true);
    ed.wild_err.inner().set(None);
    crate::request_remount();
    let st = state.clone();
    crate::api::filter_entity(
        "pokemon_type",
        filters,
        Box::new(move |result: Result<Vec<serde_json::Value>, String>| {
            let ed = st.map_editor.clone();
            match result {
                Ok(items) => {
                    let rows: Vec<(u64, String)> = items
                        .iter()
                        .map(|it| (json_u64(it, "id"), json_str(it, "name")))
                        .collect();
                    ed.wild_results.inner().set(rows);
                }
                Err(e) => {
                    ed.wild_results.inner().set(Vec::new());
                    ed.wild_err.inner().set(Some(format!("搜索失败：{e}")));
                }
            }
            ed.wild_searching.inner().set(false);
            crate::request_remount();
        }),
    );
}

fn wild_apply(state: &AppState, result: Result<(), String>, map_id: u64) {
    let ed = state.map_editor.clone();
    match result {
        Ok(()) => load_wild(state, map_id),
        Err(e) => {
            ed.wild_err.inner().set(Some(format!("野怪操作失败：{e}")));
            crate::request_remount();
        }
    }
}

pub fn wild_add(state: &AppState, pokemon_type_id: u64) {
    let map_id = match state.map_editor.editing_id.get() {
        Some(id) => id,
        None => return,
    };
    let st = state.clone();
    crate::api::wild_add(
        map_id,
        pokemon_type_id,
        Box::new(move |result: Result<(), String>| {
            wild_apply(&st, result, map_id);
        }),
    );
}

pub fn wild_remove(state: &AppState, pokemon_type_id: u64) {
    let map_id = match state.map_editor.editing_id.get() {
        Some(id) => id,
        None => return,
    };
    let st = state.clone();
    crate::api::wild_remove(
        map_id,
        pokemon_type_id,
        Box::new(move |result: Result<(), String>| {
            wild_apply(&st, result, map_id);
        }),
    );
}

// ---------------------------------------------------------------------------
// Boss 管理（UX 对等 A）：bosses_json 的结构化编辑，对齐 Dioxus 二级弹窗。
// ---------------------------------------------------------------------------

/// 解析 bosses_json 为对象数组（容错：坏 JSON / 非数组都返回空表）。
fn boss_entries(ed: &crate::state::MapEditorState) -> Vec<serde_json::Value> {
    serde_json::from_str::<Vec<serde_json::Value>>(&ed.bosses_json.get()).unwrap_or_default()
}

/// 打开 Boss 二级弹窗。idx=Some(i) 预填 bosses_json[i]，None 用 Dioxus 默认
/// （等级 50 / 六维 0 / 倍率 1.5）。
pub fn boss_modal_open(state: &AppState, idx: Option<usize>) {
    let ed = state.map_editor.clone();
    let entries = boss_entries(&ed);
    match idx {
        Some(i) if i < entries.len() => {
            let e = &entries[i];
            let attrs = e
                .get("attributes")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let iv_keys = [
                "hit_points",
                "attack",
                "defense",
                "special_attack",
                "special_defense",
                "speed",
            ];
            let ivs: [String; 6] = std::array::from_fn(|k| {
                let raw = attrs.get(iv_keys[k]).and_then(|v| v.as_u64()).unwrap_or(0);
                raw.to_string()
            });
            let mult = e
                .get("boss_multiplier")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.5);
            ed.boss_editing_idx.inner().set(Some(i));
            ed.boss_species_id
                .inner()
                .set(json_u64(e, "pokemon_type_id"));
            ed.boss_species_name
                .inner()
                .set(json_str(e, "pokemon_name"));
            ed.boss_level.inner().set(json_u64(e, "level").to_string());
            ed.boss_ivs.inner().set(ivs);
            ed.boss_mult.inner().set(format!("{mult:.1}"));
        }
        _ => {
            ed.boss_editing_idx.inner().set(None);
            ed.boss_species_id.inner().set(0);
            ed.boss_species_name.inner().set(String::new());
            ed.boss_level.inner().set("50".to_string());
            ed.boss_ivs
                .inner()
                .set(std::array::from_fn(|_| "0".to_string()));
            ed.boss_mult.inner().set("1.5".to_string());
        }
    }
    ed.boss_query.inner().set(String::new());
    ed.boss_results.inner().set(Vec::new());
    ed.boss_err.inner().set(None);
    ed.boss_open.inner().set(true);
    crate::request_remount();
}

/// Boss 物种搜索（与野怪搜索同一 filter_pokemon_type contains 通道）。
pub fn boss_search(state: &AppState) {
    let ed = state.map_editor.clone();
    if ed.boss_searching.get() {
        return;
    }
    let query = ed.boss_query.get().trim().to_string();
    if query.is_empty() {
        ed.boss_results.inner().set(Vec::new());
        crate::request_remount();
        return;
    }
    let packages = vec![crate::api::filter_package("名称", "contains", &query)];
    let filters = serde_json::Value::Array(packages).to_string();
    ed.boss_searching.inner().set(true);
    crate::request_remount();
    let st = state.clone();
    crate::api::filter_entity(
        "pokemon_type",
        filters,
        Box::new(move |result: Result<Vec<serde_json::Value>, String>| {
            let ed = st.map_editor.clone();
            match result {
                Ok(items) => {
                    let rows: Vec<(u64, String)> = items
                        .iter()
                        .map(|it| (json_u64(it, "id"), json_str(it, "name")))
                        .collect();
                    ed.boss_results.inner().set(rows);
                }
                Err(e) => {
                    ed.boss_err.inner().set(Some(format!("物种搜索失败：{e}")));
                }
            }
            ed.boss_searching.inner().set(false);
            crate::request_remount();
        }),
    );
}

/// 从搜索结果选中物种。
pub fn boss_pick(state: &AppState, pokemon_type_id: u64, name: &str) {
    let ed = state.map_editor.clone();
    ed.boss_species_id.inner().set(pokemon_type_id);
    ed.boss_species_name.inner().set(name.to_string());
    ed.boss_results.inner().set(Vec::new());
    ed.boss_query.inner().set(String::new());
    crate::request_remount();
}

/// Boss 表单字段写入。
pub fn set_boss_field(state: &AppState, key: &str, value: &str) {
    let ed = state.map_editor.clone();
    match key {
        "query" => ed.boss_query.inner().set(value.to_string()),
        "level" => ed.boss_level.inner().set(value.to_string()),
        "mult" => ed.boss_mult.inner().set(value.to_string()),
        k if k.starts_with("iv:") => {
            if let Ok(i) = k[3..].parse::<usize>() {
                if i < 6 {
                    let mut ivs = ed.boss_ivs.get();
                    ivs[i] = value.to_string();
                    ed.boss_ivs.inner().set(ivs);
                }
            }
        }
        _ => {}
    }
    crate::request_remount();
}

/// 校验并落盘：写回 bosses_json（替换 idx 或追加），关闭二级弹窗。
/// 校验规则对齐 Dioxus：物种必选、等级 ≥1、个体值 0-255、倍率 1.0-5.0。
pub fn boss_save(state: &AppState) {
    let ed = state.map_editor.clone();
    let species_id = ed.boss_species_id.get();
    if species_id == 0 {
        ed.boss_err
            .inner()
            .set(Some("请先搜索并选择一个物种".into()));
        crate::request_remount();
        return;
    }
    let level: Result<u64, _> = ed.boss_level.get().trim().parse();
    let level = match level {
        Ok(v) if v >= 1 => v,
        _ => {
            ed.boss_err
                .inner()
                .set(Some("等级必须是 ≥1 的整数（可超过 100）".into()));
            crate::request_remount();
            return;
        }
    };
    let iv_keys = [
        "hit_points",
        "attack",
        "defense",
        "special_attack",
        "special_defense",
        "speed",
    ];
    let mut ivs = [0u64; 6];
    for (i, raw) in ed.boss_ivs.get().iter().enumerate() {
        match raw.trim().parse::<u64>() {
            Ok(v) if v <= 255 => ivs[i] = v,
            _ => {
                ed.boss_err
                    .inner()
                    .set(Some("个体值必须是 0-255 的整数".into()));
                crate::request_remount();
                return;
            }
        }
    }
    let mult: Result<f64, _> = ed.boss_mult.get().trim().parse();
    let mult = match mult {
        Ok(v) if (1.0..=5.0).contains(&v) => (v * 10.0).round() / 10.0,
        _ => {
            ed.boss_err
                .inner()
                .set(Some("属性倍率必须在 1.0 - 5.0 之间（步进 0.1）".into()));
            crate::request_remount();
            return;
        }
    };
    let name = ed.boss_species_name.get();
    let entry = serde_json::json!({
        "pokemon_type_id": species_id,
        "pokemon_name": name,
        "level": level,
        "attributes": {
            iv_keys[0]: ivs[0],
            iv_keys[1]: ivs[1],
            iv_keys[2]: ivs[2],
            iv_keys[3]: ivs[3],
            iv_keys[4]: ivs[4],
            iv_keys[5]: ivs[5],
        },
        "boss_multiplier": mult,
    });
    let mut entries = boss_entries(&ed);
    match ed.boss_editing_idx.get() {
        Some(i) if i < entries.len() => entries[i] = entry,
        _ => entries.push(entry),
    }
    ed.bosses_json
        .inner()
        .set(serde_json::Value::Array(entries).to_string());
    ed.boss_open.inner().set(false);
    crate::request_remount();
}

/// 删除 bosses_json[i]。
pub fn boss_remove(state: &AppState, idx: usize) {
    let ed = state.map_editor.clone();
    let mut entries = boss_entries(&ed);
    if idx < entries.len() {
        entries.remove(idx);
        ed.bosses_json
            .inner()
            .set(serde_json::Value::Array(entries).to_string());
    }
    crate::request_remount();
}

pub fn close_boss_modal(state: &AppState) {
    state.map_editor.boss_open.inner().set(false);
    crate::request_remount();
}

pub fn close_map_editor(state: &AppState) {
    state.map_editor.open.inner().set(false);
    crate::request_remount();
}

pub fn set_map_editor_field(state: &AppState, key: &str, value: &str) {
    let ed = state.map_editor.clone();
    match key {
        "name" => ed.name.inner().set(value.to_string()),
        "area_type" => ed.area_type.inner().set(value.to_string()),
        "min_level" => ed.min_level.inner().set(value.to_string()),
        "max_level" => ed.max_level.inner().set(value.to_string()),
        "min_quality" => ed.min_quality.inner().set(value.to_string()),
        "mode" => ed.mode.inner().set(value.to_string()),
        "experience" => ed.experience.inner().set(value.to_string()),
        "increase_times" => ed.experience_increase_times.inner().set(value.to_string()),
        "bosses" => ed.bosses_json.inner().set(value.to_string()),
        "wild_query" => ed.wild_query.inner().set(value.to_string()),
        _ => {}
    }
    crate::request_remount();
}

pub fn toggle_map_editor_enabled(state: &AppState) {
    let ed = state.map_editor.clone();
    ed.is_enabled.inner().set(!ed.is_enabled.get());
    crate::request_remount();
}

pub fn submit_map_editor(state: &AppState) {
    let ed = state.map_editor.clone();
    if ed.saving.get() {
        return;
    }
    let name = ed.name.get().trim().to_string();
    if name.is_empty() {
        ed.err.inner().set(Some("名称不能为空".to_string()));
        crate::request_remount();
        return;
    }
    // 服务端硬校验：地形码必须已知、1 ≤ min ≤ max ≤ 255、品质门槛 0-8。
    let code = ed.area_type.get();
    if !AREA_TYPES.iter().any(|(c, _, _)| *c == code) {
        ed.err.inner().set(Some("地形类型无效".to_string()));
        crate::request_remount();
        return;
    }
    let parse = |s: &str| s.trim().parse::<u64>().unwrap_or(0);
    let min_level = parse(&ed.min_level.get());
    let max_level = parse(&ed.max_level.get());
    if min_level < 1 {
        ed.err
            .inner()
            .set(Some("最低等级必须高于或等于 1 级".to_string()));
        crate::request_remount();
        return;
    }
    if max_level > 255 {
        ed.err
            .inner()
            .set(Some("最高等级必须低于或等于 255 级".to_string()));
        crate::request_remount();
        return;
    }
    if min_level > max_level {
        ed.err
            .inner()
            .set(Some("最低等级不得高于最高等级".to_string()));
        crate::request_remount();
        return;
    }
    let min_quality = parse(&ed.min_quality.get());
    if min_quality > 8 {
        ed.err
            .inner()
            .set(Some("品质门槛必须在 0-8 之间".to_string()));
        crate::request_remount();
        return;
    }
    let mode = ed.mode.get();
    // bosses 只在 boss/hybrid 下参与提交：野生模式不读它，也就不能因为
    // 用户先前在 Boss 模式里留下的半截 JSON 拦住一次合法的野生保存。
    let needs_bosses = mode == "boss" || mode == "hybrid";
    let bosses: serde_json::Value = if needs_bosses {
        match serde_json::from_str(&ed.bosses_json.get()) {
            Ok(v) => v,
            Err(e) => {
                ed.err
                    .inner()
                    .set(Some(format!("Boss 配置 JSON 无效：{e}")));
                crate::request_remount();
                return;
            }
        }
    } else {
        serde_json::json!([])
    };
    if needs_bosses && !bosses.is_array() {
        ed.err
            .inner()
            .set(Some("Boss 配置必须是一个数组".to_string()));
        crate::request_remount();
        return;
    }
    if needs_bosses && bosses.as_array().is_some_and(|a| a.is_empty()) {
        ed.err.inner().set(Some(format!(
            "{mode} 模式至少需要一个 Boss（否则服务端会把它当成野生模式）"
        )));
        crate::request_remount();
        return;
    }
    let mut payload = serde_json::json!({
        "name": name,
        "area_type": code,
        "is_enabled": ed.is_enabled.get(),
        "min_level": min_level,
        "max_level": max_level,
        "min_quality": min_quality,
        "mode": mode,
    });
    if let Some(obj) = payload.as_object_mut() {
        // 服务端按 mode 决定读哪些键：wild 读 experience/倍率，boss/hybrid
        // 读 bosses（hybrid 还读 experience）。全给上最省事，服务端只取
        // 它要的那几个。
        obj.insert(
            "experience".to_string(),
            serde_json::json!(parse(&ed.experience.get())),
        );
        obj.insert(
            "experience_increase_times".to_string(),
            serde_json::json!(parse(&ed.experience_increase_times.get())),
        );
        obj.insert("bosses".to_string(), bosses);
    }
    let editing = ed.editing_id.get();
    let is_new = editing.is_none();
    if state.busy.get() {
        return;
    }
    if let Some(id) = editing {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("id".to_string(), serde_json::json!(id));
        }
    }
    let body = payload.to_string();
    ed.saving.inner().set(true);
    ed.err.inner().set(None);
    state.set_busy(true);
    crate::request_remount();
    let st = state.clone();
    let on_done: Box<dyn FnOnce(Result<serde_json::Value, String>)> = Box::new(move |result| {
        let ed = st.map_editor.clone();
        match result {
            Ok(saved) => {
                ed.open.inner().set(false);
                ed.saving.inner().set(false);
                finish_entity_save(
                    &st.map,
                    is_new,
                    saved,
                    |id| format!("已新增地图 #{id}"),
                    |id| format!("地图 #{id} 已更新"),
                );
                st.set_busy(false);
                crate::request_remount();
            }
            Err(e) => {
                ed.saving.inner().set(false);
                ed.err.inner().set(Some(format!("保存失败：{e}")));
                entity_save_failed(&format!("保存地图失败: {e}"));
                st.set_busy(false);
                crate::request_remount();
            }
        }
    });
    if editing.is_some() {
        crate::api::set_entity("map_info", body, on_done);
    } else {
        crate::api::insert_entity("map_info", body, on_done);
    }
}

/// 地图编辑器地形下拉的选项：地形码 → 「中文名（英文全名）」。
fn map_area_options() -> Vec<(String, String)> {
    AREA_TYPES
        .iter()
        .map(|(code, full, cn)| ((*code).to_string(), format!("{cn}（{full}）")))
        .collect()
}

/// 地图编辑器模式下拉的选项。
fn map_mode_options() -> Vec<(String, String)> {
    [("wild", "野生"), ("boss", "Boss"), ("hybrid", "混合")]
        .iter()
        .map(|(code, label)| ((*code).to_string(), (*label).to_string()))
        .collect()
}

/// 地图编辑弹窗（含 Boss 二级弹窗与已保存地图的野生宠物管理）。
fn map_editor_modal(st: &AppState) -> VNode {
    let ed = st.map_editor.clone();
    if !ed.open.get() {
        return VNode::empty();
    }
    let editing = ed.editing_id.get();
    let title = match editing {
        Some(id) => format!("编辑地图 #{id}"),
        None => "新增地图".to_string(),
    };
    let saving = ed.saving.get();
    let err = ed.err.get();
    let mode = ed.mode.get();
    let area_type = ed.area_type.get();
    // Dioxus 的 save_text：新增是「创建记录」，编辑是「保存修改」；提交中只禁用不改文案。
    let save_label = if editing.is_some() {
        "保存修改"
    } else {
        "创建记录"
    };

    let set: crate::hk::Setter = set_map_editor_field;

    // -- 野生模式只显示两个倍率；boss/hybrid 显示 Boss 列表 --
    let mode_extras: Vec<VNode> = if mode == "wild" || mode == "hybrid" {
        vec![crate::hk::text_field(
            st,
            set,
            "mp-experience",
            "experience",
            "经验值",
            ed.experience.get(),
            "number",
        )]
    } else {
        Vec::new()
    };
    let rate_fields: Vec<VNode> = if mode == "wild" {
        vec![crate::hk::text_field(
            st,
            set,
            "mp-increase-times",
            "increase_times",
            "经验倍率",
            ed.experience_increase_times.get(),
            "number",
        )]
    } else {
        Vec::new()
    };

    // -- Boss 挑战区（boss/hybrid）--
    let boss_section: Vec<VNode> = if mode == "wild" {
        Vec::new()
    } else {
        let mut boss_rows: Vec<VNode> = Vec::new();
        let boss_entries: Vec<serde_json::Value> =
            serde_json::from_str(&ed.bosses_json.get()).unwrap_or_default();
        for (i, e) in boss_entries.iter().enumerate() {
            let index = i.to_string();
            let edit_state = st.clone();
            let del_state = st.clone();
            let edit_idx = i;
            let del_idx = i;
            let name = json_str(e, "pokemon_name");
            let lv_text = format!("Lv.{}", json_u64(e, "level"));
            let mult_text = format!(
                "{:.1}x",
                e.get("boss_multiplier")
                    .and_then(|m| m.as_f64())
                    .unwrap_or(1.5)
            );
            let edit = crate::hk::button(
                "编辑",
                ButtonVariant::Secondary,
                ButtonSize::Xs,
                false,
                move || boss_modal_open(&edit_state, Some(edit_idx)),
            );
            let del = crate::hk::button(
                "删除",
                ButtonVariant::Ghost,
                ButtonSize::Xs,
                false,
                move || boss_remove(&del_state, del_idx),
            );
            let kids: Vec<VNode> = vec![
                rsx! { span { class: "adm-boss-row-name", "{name}" } },
                rsx! { span { class: "adm-boss-row-level", "{lv_text}" } },
                rsx! { span { class: "adm-boss-row-mult", "{mult_text}" } },
                rsx! { span { class: "adm-boss-row-actions", ..vec![edit, del] } },
            ];
            boss_rows.push(rsx! {
                div { class: "adm-boss-row", "data-boss-index": index, ..kids }
            });
        }
        let boss_list_block = if boss_rows.is_empty() {
            rsx! {
                div { class: "adm-boss-list",
                    p { class: "adm-editor-hint", "暂无 Boss，点击右侧按钮添加。" }
                }
            }
        } else {
            rsx! {
                div { class: "adm-boss-list", ..boss_rows }
            }
        };

        // 二级弹窗本体（仅 boss_open 时渲染）。
        let boss_modal = if ed.boss_open.get() {
            let boss_title = if ed.boss_editing_idx.get().is_some() {
                "编辑 Boss".to_string()
            } else {
                "添加 Boss".to_string()
            };
            let mut result_chips: Vec<VNode> = Vec::new();
            for (pid, name) in ed.boss_results.get().into_iter() {
                let label = format!("{name} #{pid}");
                let pick_state = st.clone();
                let pick_name = name.clone();
                result_chips.push(crate::hk::button(
                    label.as_str(),
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    ed.boss_searching.get(),
                    move || boss_pick(&pick_state, pid, &pick_name),
                ));
            }
            let search_block = if ed.boss_searching.get() {
                rsx! { p { class: "adm-editor-hint", "搜索中..." } }
            } else if result_chips.is_empty() {
                VNode::empty()
            } else {
                rsx! {
                    div { class: "adm-grant-results", ..result_chips }
                }
            };
            let picked = if ed.boss_species_id.get() != 0 {
                format!(
                    "已选：{} #{}",
                    ed.boss_species_name.get(),
                    ed.boss_species_id.get()
                )
            } else {
                "尚未选择物种（搜索后点选）".to_string()
            };
            let mut iv_fields: Vec<VNode> = Vec::new();
            let iv_labels = ["HP", "攻击", "防御", "特攻", "特防", "速度"];
            for (i, lab) in iv_labels.iter().enumerate() {
                iv_fields.push(crate::hk::text_field(
                    st,
                    set_boss_field,
                    &format!("boss-iv-{i}"),
                    &format!("iv:{i}"),
                    lab,
                    ed.boss_ivs.get()[i].clone(),
                    "number",
                ));
            }
            let boss_err_block = match ed.boss_err.get() {
                Some(e) => rsx! { p { class: "adm-editor-error", "{e}" } },
                None => VNode::empty(),
            };
            let overlay_state = st.clone();
            let cancel_state = st.clone();
            let save_state = st.clone();
            let search_state = st.clone();
            let cancel = crate::hk::HkAction::new("取消", ButtonVariant::Secondary, move || {
                close_boss_modal(&cancel_state)
            });
            let save = crate::hk::HkAction::new("保存", ButtonVariant::Primary, move || {
                boss_save(&save_state)
            });
            let search = crate::hk::button(
                "搜索",
                ButtonVariant::Secondary,
                ButtonSize::Sm,
                ed.boss_searching.get(),
                move || boss_search(&search_state),
            );
            let query = crate::hk::text_field(
                st,
                set_boss_field,
                "boss-query",
                "query",
                "",
                ed.boss_query.get(),
                "text",
            );
            let search_row: Vec<VNode> = vec![query, search];
            let two: Vec<VNode> = vec![
                crate::hk::text_field(
                    st,
                    set_boss_field,
                    "boss-level",
                    "level",
                    "等级（可超过 100）",
                    ed.boss_level.get(),
                    "number",
                ),
                crate::hk::text_field(
                    st,
                    set_boss_field,
                    "boss-mult",
                    "mult",
                    "属性倍率（1.0 = 无加成）",
                    ed.boss_mult.get(),
                    "number",
                ),
            ];
            let body: Vec<VNode> = vec![
                rsx! { div { class: "adm-editor-grid", ..search_row } },
                search_block,
                rsx! { p { class: "adm-grant-picked", "{picked}" } },
                rsx! { div { class: "adm-editor-grid adm-boss-fields", ..two } },
                rsx! { div { class: "adm-editor-section-title", "个体值（0-255）" } },
                rsx! { div { class: "adm-editor-grid adm-boss-ivs", ..iv_fields } },
                boss_err_block,
            ];
            crate::hk::modal(
                &boss_title,
                "md",
                move || close_boss_modal(&overlay_state),
                rsx! {
                    div {
                        class: "adm-editor-body",
                        "data-test-adm-boss-modal": "1",
                        ..body
                    }
                },
                vec![cancel, save],
            )
        } else {
            VNode::empty()
        };

        let add_state = st.clone();
        let add = crate::hk::button(
            "＋ 添加 Boss",
            ButtonVariant::Secondary,
            ButtonSize::Xs,
            false,
            move || boss_modal_open(&add_state, None),
        );
        let header: Vec<VNode> = vec![
            rsx! { span { class: "adm-editor-section-title", "Boss 挑战" } },
            add,
        ];
        vec![
            rsx! { div { class: "adm-editor-field adm-editor-wide", ..header } },
            boss_list_block,
            boss_modal,
        ]
    };

    // -- 野怪管理区（仅已保存地图）--
    let wild_section = {
        let mut chips: Vec<VNode> = Vec::new();
        for (pid, name) in ed.wild.get().into_iter() {
            let label = format!("{name} #{pid}");
            let remove_state = st.clone();
            let remove = crate::hk::button(
                "×",
                ButtonVariant::Ghost,
                ButtonSize::Xs,
                ed.wild_loading.get(),
                move || wild_remove(&remove_state, pid),
            );
            chips.push(rsx! {
                span { class: "adm-wild-chip", "{label}", ..vec![remove] }
            });
        }
        let wild_list_block = if ed.wild_loading.get() {
            rsx! { p { class: "adm-editor-hint", "野怪加载中..." } }
        } else if chips.is_empty() {
            rsx! { p { class: "adm-editor-hint", "该地图暂无野怪。" } }
        } else {
            rsx! { div { class: "adm-grant-results", ..chips } }
        };
        let mut result_chips: Vec<VNode> = Vec::new();
        for (pid, name) in ed.wild_results.get().into_iter() {
            let label = format!("{name} #{pid}");
            let pick_state = st.clone();
            result_chips.push(crate::hk::button(
                label.as_str(),
                ButtonVariant::Secondary,
                ButtonSize::Sm,
                ed.wild_searching.get(),
                move || wild_add(&pick_state, pid),
            ));
        }
        let search_block = if ed.wild_searching.get() {
            rsx! { p { class: "adm-editor-hint", "搜索中..." } }
        } else if result_chips.is_empty() {
            VNode::empty()
        } else {
            rsx! { div { class: "adm-grant-results", ..result_chips } }
        };
        match editing {
            Some(_) => {
                let search_state = st.clone();
                let search = crate::hk::button(
                    "搜索",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    ed.wild_searching.get(),
                    move || wild_search(&search_state),
                );
                let query = crate::hk::text_field(
                    st,
                    set,
                    "mp-wild-query",
                    "wild_query",
                    "",
                    ed.wild_query.get(),
                    "text",
                );
                let row: Vec<VNode> = vec![query, search];
                vec![
                    rsx! { div { class: "adm-editor-section-title", "野生宠物" } },
                    wild_list_block,
                    rsx! { div { class: "adm-editor-grid", ..row } },
                    search_block,
                ]
            }
            None => vec![rsx! { p { class: "adm-editor-hint", "保存地图后即可管理野生宠物。" } }],
        }
    };

    let err_block = match err {
        Some(e) => rsx! { p { class: "adm-editor-error", "{e}" } },
        None => VNode::empty(),
    };

    // 各处理器各持一份状态句柄（闭包要求 'static）。
    let overlay_state = st.clone();
    let cancel_state = st.clone();
    let save_state = st.clone();
    let enabled_state = st.clone();

    let cancel = crate::hk::HkAction::new("取消", ButtonVariant::Secondary, move || {
        close_map_editor(&cancel_state)
    })
    .disabled(saving);
    let save = crate::hk::HkAction::new(save_label, ButtonVariant::Primary, move || {
        submit_map_editor(&save_state)
    })
    .disabled(saving);
    let enabled = crate::hk::switch(ed.is_enabled.get(), "", move || {
        toggle_map_editor_enabled(&enabled_state)
    });

    let fields: Vec<VNode> = vec![
        crate::hk::text_field_ph(
            st,
            set,
            "mp-name",
            "name",
            "名称",
            ed.name.get(),
            "text",
            Some("地图名称"),
        ),
        crate::hk::select_field(
            st,
            set,
            "mp-area-type",
            "area_type",
            "地形类型",
            map_area_options(),
            area_type,
        ),
        crate::hk::select_field(st, set, "mp-mode", "mode", "模式", map_mode_options(), mode),
        crate::hk::text_field(
            st,
            set,
            "mp-min-level",
            "min_level",
            "最低等级",
            ed.min_level.get(),
            "number",
        ),
        crate::hk::text_field(
            st,
            set,
            "mp-max-level",
            "max_level",
            "最高等级",
            ed.max_level.get(),
            "number",
        ),
        crate::hk::text_field(
            st,
            set,
            "mp-min-quality",
            "min_quality",
            "品质门槛（0-8，0=不限制）",
            ed.min_quality.get(),
            "number",
        ),
        crate::hk::form_field("启用", None, enabled),
    ];

    let mut body: Vec<VNode> = vec![rsx! { div { class: "adm-editor-grid", ..fields } }];
    if !mode_extras.is_empty() || !rate_fields.is_empty() {
        let mut rates = mode_extras;
        rates.extend(rate_fields);
        body.push(rsx! { div { class: "adm-editor-grid", ..rates } });
    }
    body.extend(boss_section);
    body.extend(wild_section);
    body.push(err_block);

    crate::hk::modal(
        &title,
        "lg",
        move || close_map_editor(&overlay_state),
        rsx! {
            div {
                class: "adm-editor-body",
                "data-test-adm-mp-modal": "1",
                ..body
            }
        },
        vec![cancel, save],
    )
}

// ---------------------------------------------------------------------------
// 技能编辑弹窗（切片 11）
// ---------------------------------------------------------------------------

/// 服务端唯一接受的三种技能类别（translate_skill_type_obj_to_raw）。
const SKILL_CATEGORIES: [(&str, &str); 3] = [
    ("physical_damage", "物攻"),
    ("special_damage", "特攻"),
    ("others", "其他"),
];

/// 从载荷里读出 (category, element 中文, power)。
/// effect 形态是 {"physical_damage": ["fire", 40]}。
fn skill_effect_parts(item: &serde_json::Value) -> (String, String, u64) {
    let Some(obj) = item.get("effect").and_then(|e| e.as_object()) else {
        return ("others".to_string(), String::new(), 0);
    };
    let Some((cat, value)) = obj.iter().next() else {
        return ("others".to_string(), String::new(), 0);
    };
    let Some(arr) = value.as_array() else {
        return (cat.clone(), String::new(), 0);
    };
    let elem_code = arr.first().and_then(|v| v.as_str()).unwrap_or("");
    let cn = kind_name(elem_code);
    let element = if cn == "？" {
        String::new()
    } else {
        cn.to_string()
    };
    let power = arr.get(1).and_then(|v| v.as_u64()).unwrap_or(0);
    (cat.clone(), element, power)
}

pub fn open_skill_new(state: &AppState) {
    let ed = state.skill_editor.clone();
    ed.editing_id.inner().set(None);
    ed.name.inner().set(String::new());
    ed.description.inner().set(String::new());
    ed.min_level_limit.inner().set("0".to_string());
    ed.use_times_limit.inner().set("0".to_string());
    ed.category.inner().set("physical_damage".to_string());
    ed.element.inner().set("普通".to_string());
    ed.power.inner().set("0".to_string());
    ed.available.inner().set(String::new());
    ed.effect_id.inner().set("0".to_string());
    ed.err.inner().set(None);
    ed.open.inner().set(true);
    load_effect_templates(state);
    crate::request_remount();
}

pub fn open_skill_edit(state: &AppState, id: u64) {
    let ed = state.skill_editor.clone();
    let row = state
        .skill
        .rows
        .get()
        .into_iter()
        .find(|r| json_u64(r, "id") == id);
    let Some(row) = row else { return };
    ed.editing_id.inner().set(Some(id));
    ed.name.inner().set(json_str(&row, "name"));
    ed.description.inner().set(json_str(&row, "description"));
    ed.min_level_limit
        .inner()
        .set(json_u64(&row, "min_level_limit").to_string());
    ed.use_times_limit
        .inner()
        .set(json_u64(&row, "use_times_limit").to_string());
    let (cat, element, power) = skill_effect_parts(&row);
    ed.category.inner().set(cat);
    ed.element.inner().set(element);
    ed.power.inner().set(power.to_string());
    let ids: Vec<String> = row
        .get("available_pokemons")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_u64())
                .map(|n| n.to_string())
                .collect()
        })
        .unwrap_or_default();
    ed.available.inner().set(ids.join(","));
    ed.effect_id
        .inner()
        .set(json_u64(&row, "effect_id").to_string());
    // chip 选择器复位 + 既有 id 的名称后台解析（UX 对等 B）。
    ed.species_query.inner().set(String::new());
    ed.species_results.inner().set(Vec::new());
    ed.species_searching.inner().set(false);
    let unresolved: Vec<u64> = ids
        .iter()
        .filter_map(|t| t.parse::<u64>().ok())
        .filter(|id| !ed.species_names.get().contains_key(id))
        .take(40)
        .collect();
    if !unresolved.is_empty() {
        resolve_species_names(state.clone(), unresolved);
    }
    ed.err.inner().set(None);
    ed.open.inner().set(true);
    load_effect_templates(state);
    crate::request_remount();
}

/// 后台逐个解析物种名称（ID equal 精确查；每完成一个写缓存并重渲染）。
/// 串行发起避免几十个并发请求；逐个落地让 chip 渐进显示名称。
fn resolve_species_names(state: AppState, mut rest: Vec<u64>) {
    let Some(id) = rest.first().copied() else {
        return;
    };
    rest.remove(0);
    let packages = vec![crate::api::filter_package("ID", "equal", &id.to_string())];
    let filters = serde_json::Value::Array(packages).to_string();
    let st = state.clone();
    crate::api::filter_entity(
        "pokemon_type",
        filters,
        Box::new(move |result: Result<Vec<serde_json::Value>, String>| {
            let ed = st.skill_editor.clone();
            if let Ok(items) = &result {
                if let Some(first) = items.first() {
                    let name = json_str(first, "name");
                    let mut names = ed.species_names.get();
                    names.insert(id, name);
                    ed.species_names.inner().set(names);
                    crate::request_remount();
                }
            }
            if !rest.is_empty() {
                resolve_species_names(st.clone(), rest);
            }
        }),
    );
}

/// 可学种族 chip：搜索（名称 contains，与野怪/Boss 同通道）。
pub fn skill_species_search(state: &AppState) {
    let ed = state.skill_editor.clone();
    if ed.species_searching.get() {
        return;
    }
    let query = ed.species_query.get().trim().to_string();
    if query.is_empty() {
        ed.species_results.inner().set(Vec::new());
        crate::request_remount();
        return;
    }
    let packages = vec![crate::api::filter_package("名称", "contains", &query)];
    let filters = serde_json::Value::Array(packages).to_string();
    ed.species_searching.inner().set(true);
    crate::request_remount();
    let st = state.clone();
    crate::api::filter_entity(
        "pokemon_type",
        filters,
        Box::new(move |result: Result<Vec<serde_json::Value>, String>| {
            let ed = st.skill_editor.clone();
            match result {
                Ok(items) => {
                    let rows: Vec<(u64, String)> = items
                        .iter()
                        .map(|it| (json_u64(it, "id"), json_str(it, "name")))
                        .collect();
                    ed.species_results.inner().set(rows);
                }
                Err(e) => {
                    ed.err.inner().set(Some(format!("物种搜索失败：{e}")));
                }
            }
            ed.species_searching.inner().set(false);
            crate::request_remount();
        }),
    );
}

/// 可学种族 chip：点选添加（写 available 串 + 名称缓存，排序去重）。
pub fn skill_species_pick(state: &AppState, id: u64, name: &str) {
    let ed = state.skill_editor.clone();
    let mut ids: Vec<u64> = ed
        .available
        .get()
        .split([',', '，', ' ', '\n'])
        .filter_map(|t| t.trim().parse::<u64>().ok())
        .collect();
    if !ids.contains(&id) {
        ids.push(id);
        ids.sort();
        ids.dedup();
        ed.available.inner().set(
            ids.iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    let mut names = ed.species_names.get();
    names.insert(id, name.to_string());
    ed.species_names.inner().set(names);
    ed.species_results.inner().set(Vec::new());
    ed.species_query.inner().set(String::new());
    crate::request_remount();
}

/// 可学种族 chip：移除一个 id。
pub fn skill_species_remove(state: &AppState, id: u64) {
    let ed = state.skill_editor.clone();
    let ids: Vec<u64> = ed
        .available
        .get()
        .split([',', '，', ' ', '\n'])
        .filter_map(|t| t.trim().parse::<u64>().ok())
        .filter(|n| *n != id)
        .collect();
    ed.available.inner().set(
        ids.iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(","),
    );
    crate::request_remount();
}

/// 技能编辑器的可学种族 chip 区（已选 chips + 搜索行 + 结果行）。
fn skill_species_block(st: &AppState) -> VNode {
    let ed = st.skill_editor.clone();
    let ids: Vec<u64> = ed
        .available
        .get()
        .split([',', '，', ' ', '\n'])
        .filter_map(|t| t.trim().parse::<u64>().ok())
        .collect();
    let mut chips: Vec<VNode> = Vec::new();
    for id in ids.iter() {
        let names = ed.species_names.get();
        let label = match names.get(id) {
            Some(n) => format!("{n} #{id}"),
            None => format!("#{id}"),
        };
        let remove_state = st.clone();
        let remove_id = *id;
        let remove = crate::hk::button(
            "×",
            ButtonVariant::Ghost,
            ButtonSize::Xs,
            false,
            move || skill_species_remove(&remove_state, remove_id),
        );
        chips.push(rsx! {
            span { class: "adm-wild-chip",
                "{label}"
                ..vec![remove]
            }
        });
    }
    let chips_block = if chips.is_empty() {
        rsx! { p { class: "adm-editor-hint", "暂无可学种族，搜索后点选添加。" } }
    } else {
        rsx! {
            div { class: "adm-grant-results", ..chips }
        }
    };
    let searching = ed.species_searching.get();
    let mut result_chips: Vec<VNode> = Vec::new();
    for (pid, name) in ed.species_results.get().into_iter() {
        let label = format!("{name} #{pid}");
        let pick_state = st.clone();
        let pick = crate::hk::button(
            label.as_str(),
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            searching,
            move || skill_species_pick(&pick_state, pid, &name),
        );
        result_chips.push(pick);
    }
    let search_block = if searching {
        rsx! { p { class: "adm-editor-hint", "搜索中..." } }
    } else if result_chips.is_empty() {
        VNode::empty()
    } else {
        rsx! {
            div { class: "adm-grant-results", ..result_chips }
        }
    };
    let search_state = st.clone();
    let search = crate::hk::button(
        "搜索",
        ButtonVariant::Secondary,
        ButtonSize::Sm,
        searching,
        move || skill_species_search(&search_state),
    );
    let query = crate::hk::text_field(
        st,
        set_skill_editor_field,
        "sk-species-query",
        "species_query",
        "",
        ed.species_query.get(),
        "text",
    );
    let row: Vec<VNode> = vec![query, search];
    let row = rsx! {
        div { class: "adm-editor-grid", ..row }
    };
    let mut kids: Vec<VNode> = vec![chips_block, row, search_block];
    kids.retain(|node| !matches!(node, VNode::Text(text) if text.text.is_empty()));
    rsx! {
        div { class: "adm-species-picker", ..kids }
    }
}

/// 打开编辑器时拉一遍效果模板（Dioxus `use_resource(list_all_effect_data)`）。
/// 结果留在编辑器状态里：None = 加载中，Some(Err) = 加载失败。
pub fn load_effect_templates(state: &AppState) {
    let st = state.clone();
    state.skill_editor.effect_templates.inner().set(None);
    crate::api::list_all_effect_data(Box::new(move |result| {
        st.skill_editor.effect_templates.inner().set(Some(result));
        crate::request_remount();
    }));
}

pub fn close_skill_editor(state: &AppState) {
    state.skill_editor.open.inner().set(false);
    crate::request_remount();
}

pub fn set_skill_editor_field(state: &AppState, key: &str, value: &str) {
    let ed = state.skill_editor.clone();
    match key {
        "name" => ed.name.inner().set(value.to_string()),
        "description" => ed.description.inner().set(value.to_string()),
        "min_level_limit" => ed.min_level_limit.inner().set(value.to_string()),
        "use_times_limit" => ed.use_times_limit.inner().set(value.to_string()),
        "category" => ed.category.inner().set(value.to_string()),
        "element" => ed.element.inner().set(value.to_string()),
        "power" => ed.power.inner().set(value.to_string()),
        "available" => ed.available.inner().set(value.to_string()),
        "species_query" => ed.species_query.inner().set(value.to_string()),
        "effect_id" => ed.effect_id.inner().set(value.to_string()),
        _ => {}
    }
    crate::request_remount();
}

/// 解除效果绑定（`skill-effect-unbind`）。
pub fn unbind_skill_effect(state: &AppState) {
    state.skill_editor.effect_id.inner().set("0".to_string());
    crate::request_remount();
}

/// 保存技能（Dioxus `save_skill_payload`）：忙时不发；成功关弹窗并把返回值
/// 就地写回列表；失败弹窗留着、错误同时写进 `skill-error` 与提示栈。
pub fn submit_skill_editor(state: &AppState) {
    let ed = state.skill_editor.clone();
    if ed.saving.get() || state.busy.get() {
        return;
    }
    let name = ed.name.get().trim().to_string();
    if name.is_empty() {
        ed.err.inner().set(Some("名称不能为空".to_string()));
        crate::request_remount();
        return;
    }
    // 元素走中文 → 英文 → 服务端再翻回中文；非法值会导致服务端整条拒绝，
    // 所以先自己拦下来。
    let element_cn = ed.element.get();
    let element_cn = element_cn.trim();
    let Some(element_code) = reverse_kind_name(element_cn) else {
        ed.err
            .inner()
            .set(Some(format!("属性「{element_cn}」不是合法属性名")));
        crate::request_remount();
        return;
    };
    let category = ed.category.get();
    if !SKILL_CATEGORIES.iter().any(|(c, _)| *c == category) {
        ed.err.inner().set(Some("技能类别无效".to_string()));
        crate::request_remount();
        return;
    }
    // 可学种族：逗号分隔 ID，服务端会排序去重后写 "k,1,2,k"。
    let mut ids: Vec<u64> = Vec::new();
    for part in ed.available.get().split([',', '，', ' ', '\n']) {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        match t.parse::<u64>() {
            Ok(n) => ids.push(n),
            Err(_) => {
                ed.err.inner().set(Some(format!("种族 ID「{t}」不是数字")));
                crate::request_remount();
                return;
            }
        }
    }
    let parse = |s: &str| s.trim().parse::<u64>().unwrap_or(0);
    let effect = serde_json::json!({ category: [element_code, parse(&ed.power.get())] });
    let mut payload = serde_json::json!({
        "name": name,
        "description": ed.description.get(),
        "min_level_limit": parse(&ed.min_level_limit.get()),
        "use_times_limit": parse(&ed.use_times_limit.get()),
        "available_pokemons": ids,
        "effect": effect,
        "effect_id": parse(&ed.effect_id.get()),
    });
    let editing = ed.editing_id.get();
    let is_new = editing.is_none();
    if let Some(id) = editing {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("id".to_string(), serde_json::json!(id));
        }
    }
    let body = payload.to_string();
    ed.saving.inner().set(true);
    ed.err.inner().set(None);
    state.set_busy(true);
    let st = state.clone();
    let on_done: Box<dyn FnOnce(Result<serde_json::Value, String>)> = Box::new(move |result| {
        let ed = st.skill_editor.clone();
        match result {
            Ok(saved) => {
                ed.open.inner().set(false);
                ed.saving.inner().set(false);
                finish_entity_save(
                    &st.skill,
                    is_new,
                    saved,
                    |id| format!("技能 #{id} 已创建"),
                    |id| format!("技能 #{id} 已更新"),
                );
            }
            Err(e) => {
                ed.saving.inner().set(false);
                ed.err.inner().set(Some(format!("保存技能失败：{e}")));
                entity_save_failed(&format!("保存技能失败: {e}"));
            }
        }
        st.set_busy(false);
        crate::request_remount();
    });
    if editing.is_some() {
        crate::api::set_entity("skill_type", body, on_done);
    } else {
        crate::api::insert_entity("skill_type", body, on_done);
    }
}

/// 技能编辑弹窗（Dioxus `SkillTypeEditorModal`）：基本信息 / 使用限制 /
/// 可用宠物 / 技能效果 / 附加效果模板。
fn skill_editor_modal(st: &AppState) -> VNode {
    let ed = st.skill_editor.clone();
    if !ed.open.get() {
        return VNode::empty();
    }
    let editing = ed.editing_id.get();
    let title = match editing {
        Some(id) => format!("编辑技能 #{id}"),
        None => "新增技能".to_string(),
    };
    let busy = st.busy.get();
    let err = ed.err.get();
    let category = ed.category.get();
    let save_label = if editing.is_some() {
        "保存修改"
    } else {
        "创建记录"
    };

    // ---- 附加效果模板的绑定检查（Dioxus SkillTypeEditorModal 同一套）----
    let templates = ed.effect_templates.get();
    let selected_effect_id: u64 = ed.effect_id.get().trim().parse().unwrap_or(0);
    let current_power: u64 = ed.power.get().trim().parse().unwrap_or(0);
    let selected_template = templates
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .and_then(|items| {
            items
                .iter()
                .find(|effect| json_u64(effect, "id") == selected_effect_id)
        });
    // 绑定是否被改动过：与打开编辑器时那一行的 effect_id / 威力比。
    let (original_effect_id, original_power) = match editing {
        Some(id) => st
            .skill
            .rows
            .get()
            .into_iter()
            .find(|row| json_u64(row, "id") == id)
            .map(|row| (json_u64(&row, "effect_id"), skill_effect_parts(&row).2))
            .unwrap_or((0, 0)),
        None => (0, 0),
    };
    let binding_changed =
        selected_effect_id != original_effect_id || current_power != original_power;
    // 改动过的绑定要过运行时检查（不过就拦下保存）；没改过的既有绑定只提醒。
    let binding_error: Option<String> = if selected_effect_id > 0 && binding_changed {
        match &templates {
            None => Some("正在加载效果，请稍候".to_string()),
            Some(Err(_)) => Some("请先重新加载效果列表，或解除绑定".to_string()),
            Some(Ok(_)) => match selected_template {
                Some(effect) => {
                    crate::effect_data::binding_error(effect, current_power).map(str::to_string)
                }
                None => Some("所选效果不存在，请重新选择".to_string()),
            },
        }
    } else {
        None
    };
    let existing_warning: Option<String> = if selected_effect_id > 0 && !binding_changed {
        match selected_template {
            Some(effect) => {
                crate::effect_data::binding_error(effect, current_power).map(|reason| {
                    format!("已有绑定已保留：{reason}。可在效果管理中修正，或解除绑定。")
                })
            }
            None => Some(format!(
                "已有绑定 #{selected_effect_id} 已保留；未能加载该模板，请核对后再更换。"
            )),
        }
    } else {
        None
    };

    // ---- 基本信息 ----
    let name_state = st.clone();
    let name_value = ed.name.get();
    let name_field = rsx! {
        div { class: "admin-field",
            label { class: "admin-field__label", "名称" }
            input {
                class: "admin-input",
                id: "skill-name",
                "data-testid": "skill-name",
                "type": "text",
                placeholder: "技能名称",
                value: name_value.as_str(),
                disabled: busy,
                oninput: move |event: tairitsu_vdom::InputEvent| {
                    set_skill_editor_field(&name_state, "name", &event.value)
                },
            }
        }
    };
    let desc_state = st.clone();
    let desc_value = ed.description.get();
    let basic = crate::dx::form_section(
        "基本信息",
        vec![
            crate::dx::row(
                vec![
                    crate::dx::col(
                        4,
                        vec![crate::dx::number_input(
                            "ID",
                            editing.unwrap_or(0),
                            Some(0),
                            None,
                            None,
                            None,
                            true,
                            |_v| {},
                        )],
                    ),
                    crate::dx::col(8, vec![name_field]),
                ],
                "12px",
            ),
            crate::dx::textarea_input(
                "描述",
                &desc_value,
                "技能描述",
                2,
                None,
                busy,
                move |v| set_skill_editor_field(&desc_state, "description", &v),
            ),
        ],
    );

    // ---- 使用限制 ----
    let set: crate::hk::Setter = set_skill_editor_field;
    let limits = crate::dx::form_section(
        "使用限制",
        vec![crate::dx::row2(
            crate::hk::text_field(
                st,
                set,
                "sk-min-level",
                "min_level_limit",
                "最低等级",
                ed.min_level_limit.get(),
                "number",
            ),
            crate::hk::text_field(
                st,
                set,
                "sk-use-times",
                "use_times_limit",
                "充能次数（0 = 无限）",
                ed.use_times_limit.get(),
                "number",
            ),
        )],
    );

    // ---- 可用宠物（搜索 + chip 列表）----
    let species = skill_species_block(st);
    let species_section = crate::dx::form_section(
        "可用宠物",
        vec![rsx! {
            div { ..vec![species] }
        }],
    );

    // ---- 技能效果 ----
    let cat_options: Vec<(String, String)> = SKILL_CATEGORIES
        .iter()
        .map(|(code, label)| ((*code).to_string(), (*label).to_string()))
        .collect();
    let effect_section = crate::dx::form_section(
        "技能效果",
        vec![crate::dx::row(
            vec![
                crate::hk::select_field(
                    st,
                    set,
                    "sk-category",
                    "category",
                    "类别",
                    cat_options,
                    category,
                ),
                crate::hk::text_field(
                    st,
                    set,
                    "sk-element",
                    "element",
                    "属性（中文，如 火）",
                    ed.element.get(),
                    "text",
                ),
                crate::hk::text_field(
                    st,
                    set,
                    "sk-power",
                    "power",
                    "威力",
                    ed.power.get(),
                    "number",
                ),
            ],
            "8px",
        )],
    );

    // ---- 附加效果模板 ----
    let mut option_nodes: Vec<VNode> = Vec::new();
    option_nodes.push(rsx! {
        option { value: "0", selected: selected_effect_id == 0, "不绑定附加效果" }
    });
    if selected_effect_id > 0 && selected_template.is_none() {
        let text = format!("已有绑定 #{selected_effect_id}（保留）");
        option_nodes.push(rsx! {
            option { value: "{selected_effect_id}", selected: true, "{text}" }
        });
    }
    if let Some(Ok(items)) = &templates {
        for effect in items {
            let effect_id = json_u64(effect, "id");
            let code = json_str(effect, "code");
            let usage = crate::effect_data::effect_usage(effect);
            let text = format!("#{effect_id} {code} — {usage}");
            let disabled = effect_id != selected_effect_id
                && crate::effect_data::binding_error(effect, current_power).is_some();
            let selected = effect_id == selected_effect_id;
            let value_text = effect_id.to_string();
            option_nodes.push(rsx! {
                option { value: value_text.as_str(), selected: selected, disabled: disabled, "{text}" }
            });
        }
    }
    let effect_value = selected_effect_id.to_string();
    let bind_state = st.clone();
    let select_node = rsx! {
        div { class: "admin-field",
            label { class: "admin-field__label", "绑定效果" }
            select {
                class: "admin-input",
                id: "skill-effect-id",
                "data-testid": "skill-effect-id",
                disabled: busy,
                value: effect_value.as_str(),
                onchange: move |event: tairitsu_vdom::ChangeEvent| {
                    set_skill_editor_field(&bind_state, "effect_id", &event.value)
                },
                ..option_nodes
            }
        }
    };
    let template_nodes: Vec<VNode> = vec![
        select_node,
        rsx! {
            p { class: "admin-field__help", "威力为 0 的能力变化技使用「出招后」；伤害技的能力变化和异常状态使用「命中后」。" }
        },
    ];
    let mut template_nodes = template_nodes;
    if let Some(Err(message)) = &templates {
        let message = message.clone();
        template_nodes.push(rsx! {
            p { "role": "alert", "data-testid": "skill-effect-load-error", {message} }
        });
    }
    if let Some(message) = &binding_error {
        let message = message.clone();
        template_nodes.push(rsx! {
            p { "role": "alert", "data-testid": "skill-effect-error", "{message}" }
        });
    }
    if let Some(message) = &existing_warning {
        let message = message.clone();
        template_nodes.push(rsx! {
            p { "role": "status", "data-testid": "skill-effect-warning", "{message}" }
        });
    }
    let refresh_state = st.clone();
    let unbind_state = st.clone();
    template_nodes.push(rsx! {
        div { class: "admin-actions",
            {crate::dx::btn("刷新效果列表", "", busy, Some("skill-effect-refresh"), move || {
                load_effect_templates(&refresh_state)
            })}
            {crate::dx::btn("解除绑定", "", busy || selected_effect_id == 0, Some("skill-effect-unbind"), move || {
                unbind_skill_effect(&unbind_state)
            })}
        }
    });
    let template_section = crate::dx::form_section("附加效果模板", template_nodes);

    // ---- 错误 + 操作 ----
    let err_node = match err {
        Some(message) => rsx! {
            p { "role": "alert", "data-testid": "skill-error", "{message}" }
        },
        None => VNode::empty(),
    };
    let cancel_state = st.clone();
    let save_state = st.clone();
    let close_target = st.clone();
    let actions = crate::dx::form_actions(
        Vec::new(),
        vec![
            crate::dx::btn("取消", "", busy, None, move || {
                close_skill_editor(&cancel_state)
            }),
            crate::dx::btn(
                save_label,
                "admin-btn--primary",
                busy || binding_error.is_some(),
                Some("skill-save"),
                move || submit_skill_editor(&save_state),
            ),
        ],
    );

    let body = rsx! {
        div { class: "admin-form-editor",
            ..vec![basic, limits, species_section, effect_section, template_section, err_node, actions]
        }
    };
    crate::dx::action_modal(
        &title,
        true,
        std::rc::Rc::new(move || {
            if !busy {
                close_skill_editor(&close_target)
            }
        }),
        body,
    )
}

// 进化链编辑弹窗（切片 12）
// ---------------------------------------------------------------------------

/// 条件类型 → (码, 中文, 值输入提示, 值域种类)。
/// 值域种类决定提交时的类型转换：
/// - "num"：整数
/// - "float"：小数（random）
/// - "enum"：只能取固定取值（comp_atk_def / sex / chairs）
const EVO_COND_KINDS: [(&str, &str, &str, &str); 7] = [
    ("level", "等级达到", "等级（整数）", "num"),
    ("item", "使用道具", "道具 ID（整数）", "num"),
    ("good", "亲密度达到", "亲密度（整数）", "num"),
    ("comp_atk_def", "攻防比较", "greater / less / equal", "enum"),
    ("random", "随机概率", "概率（0-1 小数，如 0.25）", "float"),
    ("sex", "性别", "male / female / unknown", "enum"),
    ("chairs", "背包有空位", "true / false", "enum"),
];

/// 从载荷的 condition 单键对象还原 (cond_kind, cond_value)。
fn evo_condition_parts(item: &serde_json::Value) -> (String, String) {
    let Some(cond) = item.get("condition").and_then(|c| c.as_object()) else {
        return ("level".to_string(), "0".to_string());
    };
    // 服务端 translator 的判定顺序：哪个键在就用哪个。
    if let Some(v) = cond.get("min_level") {
        return ("level".to_string(), v.to_string());
    }
    if let Some(v) = cond.get("use_item") {
        return ("item".to_string(), v.to_string());
    }
    if let Some(v) = cond.get("min_intimacy") {
        return ("good".to_string(), v.to_string());
    }
    if let Some(v) = cond
        .get("compare_attack_and_defense")
        .and_then(|v| v.as_str())
    {
        return ("comp_atk_def".to_string(), v.to_string());
    }
    if let Some(v) = cond.get("random") {
        return ("random".to_string(), v.to_string());
    }
    if let Some(v) = cond.get("sex").and_then(|v| v.as_str()) {
        return ("sex".to_string(), v.to_string());
    }
    if let Some(v) = cond.get("is_bag_have_chairs").and_then(|v| v.as_bool()) {
        return (
            "chairs".to_string(),
            if v { "true" } else { "false" }.to_string(),
        );
    }
    ("level".to_string(), "0".to_string())
}

pub fn open_evolution_new(state: &AppState) {
    let ed = state.evolution_editor.clone();
    ed.editing_id.inner().set(None);
    ed.source_id.inner().set(String::new());
    ed.target_id.inner().set(String::new());
    ed.priority.inner().set("0".to_string());
    ed.cond_kind.inner().set("level".to_string());
    ed.cond_value.inner().set("0".to_string());
    ed.err.inner().set(None);
    ed.open.inner().set(true);
    crate::request_remount();
}

pub fn open_evolution_edit(state: &AppState, id: u64) {
    let ed = state.evolution_editor.clone();
    let row = state
        .evolution
        .rows
        .get()
        .into_iter()
        .find(|r| json_u64(r, "id") == id);
    let Some(row) = row else { return };
    ed.editing_id.inner().set(Some(id));
    ed.source_id
        .inner()
        .set(json_u64(&row, "source_id").to_string());
    ed.target_id
        .inner()
        .set(json_u64(&row, "target_id").to_string());
    ed.priority
        .inner()
        .set(json_u64(&row, "priority").to_string());
    let (kind, value) = evo_condition_parts(&row);
    ed.cond_kind.inner().set(kind);
    ed.cond_value.inner().set(value);
    ed.err.inner().set(None);
    ed.open.inner().set(true);
    crate::request_remount();
}

pub fn close_evolution_editor(state: &AppState) {
    state.evolution_editor.open.inner().set(false);
    crate::request_remount();
}

pub fn set_evolution_editor_field(state: &AppState, key: &str, value: &str) {
    let ed = state.evolution_editor.clone();
    match key {
        "source_id" => ed.source_id.inner().set(value.to_string()),
        "target_id" => ed.target_id.inner().set(value.to_string()),
        "priority" => ed.priority.inner().set(value.to_string()),
        "cond_kind" => ed.cond_kind.inner().set(value.to_string()),
        "cond_value" => ed.cond_value.inner().set(value.to_string()),
        _ => {}
    }
    crate::request_remount();
}

pub fn submit_evolution_editor(state: &AppState) {
    let ed = state.evolution_editor.clone();
    if ed.saving.get() {
        return;
    }
    let parse = |s: &str| s.trim().parse::<u64>().unwrap_or(0);
    let source_id = parse(&ed.source_id.get());
    let target_id = parse(&ed.target_id.get());
    // 孤儿行（from/to 为 0）是历史遗留，新建/编辑都必须给真实宠物 ID：
    // 服务端不校验，写 0 只会造出又一条查不到名字的记录。
    if source_id == 0 || target_id == 0 {
        ed.err
            .inner()
            .set(Some("进化来源与目标必须是有效的宠物 ID".to_string()));
        crate::request_remount();
        return;
    }
    if source_id == target_id {
        ed.err
            .inner()
            .set(Some("进化来源与目标不能是同一只宠物".to_string()));
        crate::request_remount();
        return;
    }
    let kind = ed.cond_kind.get();
    let value = ed.cond_value.get();
    let value = value.trim();
    let Some((_, _, _, value_kind)) = EVO_COND_KINDS.iter().find(|(c, _, _, _)| *c == kind) else {
        ed.err.inner().set(Some("条件类型无效".to_string()));
        crate::request_remount();
        return;
    };
    let condition = match *value_kind {
        "enum" => {
            let allowed: &[&str] = match kind.as_str() {
                "comp_atk_def" => &["greater", "less", "equal"],
                "sex" => &["male", "female", "unknown"],
                _ => &["true", "false"],
            };
            if !allowed.contains(&value) {
                ed.err.inner().set(Some(format!(
                    "该条件的取值必须是 {} 之一",
                    allowed.join(" / ")
                )));
                crate::request_remount();
                return;
            }
            // 服务端的键名与「条件类型」不是同名：compare_attack_and_defense
            // 与 is_bag_have_chairs 才是它认的键。
            match kind.as_str() {
                "comp_atk_def" => serde_json::json!({ "compare_attack_and_defense": value }),
                "sex" => serde_json::json!({ "sex": value }),
                _ => serde_json::json!({ "is_bag_have_chairs": value == "true" }),
            }
        }
        "float" => match value.parse::<f64>() {
            Ok(n) => serde_json::json!({ "random": n }),
            Err(_) => {
                ed.err
                    .inner()
                    .set(Some("概率必须是小数（如 0.25）".to_string()));
                crate::request_remount();
                return;
            }
        },
        _ => {
            // 数值条件的服务端键名同样不同：level→min_level、
            // item→use_item、good→min_intimacy。
            let key = match kind.as_str() {
                "item" => "use_item",
                "good" => "min_intimacy",
                _ => "min_level",
            };
            match value.parse::<u64>() {
                Ok(n) => serde_json::json!({ key: n }),
                Err(_) => {
                    ed.err.inner().set(Some("该条件的值必须是整数".to_string()));
                    crate::request_remount();
                    return;
                }
            }
        }
    };
    let mut payload = serde_json::json!({
        "source_id": source_id,
        "target_id": target_id,
        "priority": parse(&ed.priority.get()),
        "condition": condition,
    });
    let editing = ed.editing_id.get();
    let is_new = editing.is_none();
    if state.busy.get() {
        return;
    }
    if let Some(id) = editing {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("id".to_string(), serde_json::json!(id));
        }
    }
    let body = payload.to_string();
    ed.saving.inner().set(true);
    ed.err.inner().set(None);
    state.set_busy(true);
    crate::request_remount();
    let st = state.clone();
    let on_done: Box<dyn FnOnce(Result<serde_json::Value, String>)> = Box::new(move |result| {
        let ed = st.evolution_editor.clone();
        match result {
            Ok(saved) => {
                ed.open.inner().set(false);
                ed.saving.inner().set(false);
                finish_entity_save(
                    &st.evolution,
                    is_new,
                    saved,
                    |id| format!("进化规则 #{id} 已创建"),
                    |id| format!("进化规则 #{id} 已更新"),
                );
                st.set_busy(false);
                crate::request_remount();
            }
            Err(e) => {
                ed.saving.inner().set(false);
                ed.err.inner().set(Some(format!("保存失败：{e}")));
                entity_save_failed(&format!("保存进化规则失败: {e}"));
                st.set_busy(false);
                crate::request_remount();
            }
        }
    });
    if editing.is_some() {
        crate::api::set_entity("evolution_info", body, on_done);
    } else {
        crate::api::insert_entity("evolution_info", body, on_done);
    }
}

fn evolution_editor_modal(st: &AppState) -> VNode {
    let ed = st.evolution_editor.clone();
    if !ed.open.get() {
        return VNode::empty();
    }
    let editing = ed.editing_id.get();
    let title = match editing {
        Some(id) => format!("编辑进化链 #{id}"),
        None => "新增进化链".to_string(),
    };
    let saving = ed.saving.get();
    let err = ed.err.get();
    let cond_kind = ed.cond_kind.get();
    // Dioxus 的 save_text：新增是「创建记录」，编辑是「保存修改」；提交中只禁用不改文案。
    let save_label = if editing.is_some() {
        "保存修改"
    } else {
        "创建记录"
    };

    let kind_options: Vec<(String, String)> = EVO_COND_KINDS
        .iter()
        .map(|(code, label, _, _)| ((*code).to_string(), (*label).to_string()))
        .collect();
    // 条件值那一格的标签随条件类型变（每种条件各有一句提示）。
    let cond_label = EVO_COND_KINDS
        .iter()
        .find(|(c, _, _, _)| *c == cond_kind)
        .map(|(_, _, hint, _)| *hint)
        .unwrap_or("");

    let err_block = match err {
        Some(e) => rsx! { p { class: "adm-editor-error", "{e}" } },
        None => VNode::empty(),
    };

    let close_state = st.clone();
    let cancel_state = st.clone();
    let save_state = st.clone();
    let cancel = crate::hk::HkAction::new("取消", ButtonVariant::Secondary, move || {
        close_evolution_editor(&cancel_state)
    })
    .disabled(saving);
    let save = crate::hk::HkAction::new(save_label, ButtonVariant::Primary, move || {
        submit_evolution_editor(&save_state)
    })
    .disabled(saving);
    let set = set_evolution_editor_field;
    let fields: Vec<VNode> = vec![
        crate::hk::text_field(
            st,
            set,
            "ev-source-id",
            "source_id",
            "进化来源（宠物 ID）",
            ed.source_id.get(),
            "number",
        ),
        crate::hk::text_field(
            st,
            set,
            "ev-target-id",
            "target_id",
            "进化目标（宠物 ID）",
            ed.target_id.get(),
            "number",
        ),
        crate::hk::text_field(
            st,
            set,
            "ev-priority",
            "priority",
            "优先级",
            ed.priority.get(),
            "number",
        ),
        crate::hk::select_field(
            st,
            set,
            "ev-cond-kind",
            "cond_kind",
            "条件类型",
            kind_options,
            cond_kind,
        ),
        crate::hk::text_field(
            st,
            set,
            "ev-cond-value",
            "cond_value",
            cond_label,
            ed.cond_value.get(),
            "text",
        ),
    ];
    crate::hk::modal(
        &title,
        "lg",
        move || close_evolution_editor(&close_state),
        rsx! {
            div {
                class: "adm-editor-body",
                "data-test-adm-ev-modal": "1",
                div { class: "adm-editor-grid", ..fields }
                ..vec![err_block]
            }
        },
        vec![cancel, save],
    )
}

// ---------------------------------------------------------------------------
// 全局配置分节表单（切片 14）
// ---------------------------------------------------------------------------

/// 配置字段的类型。表单按类型渲染对应控件。
#[derive(Clone, Copy, PartialEq)]
enum CfgKind {
    Bool,
    Num,
    Text,
    /// 分节标题（不是字段）。
    Section(&'static str),
}

/// (键, 标签, 类型, 说明)。键就是 `pm_config.key`；顺序即渲染顺序。
///
/// 只列表单建模的键——不在表里的键在保存时原样保留（Dioxus 版用强类型
/// `GlobalConfigType` 反序列化，`is_enable_pvp` / `pvp_xp_multiple` /
/// `cancel_pvp_price` / `skill_rules_json` 这些 DB 里真实存在的键会被
/// 悄悄丢掉；按实际键读写避开了这个问题）。
const CONFIG_FIELDS: &[(&str, &str, CfgKind, &str)] = &[
    ("", "基础设定", CfgKind::Section("基础设定"), ""),
    ("is_open", "是否开放", CfgKind::Bool, "控制插件全局开关。"),
    ("ann_title", "页眉公告标题", CfgKind::Text, ""),
    // 第四项是 hint；placeholder 由 config_placeholder 单独给（Dioxus 同：hint 为空）。
    ("ann_url", "页眉公告链接", CfgKind::Text, ""),
    ("", "亲密度设定", CfgKind::Section("亲密度设定"), ""),
    (
        "intimacy_increase_per_hour",
        "每小时亲密度增加量",
        CfgKind::Num,
        "设置为 0 时随机增加 1-10，会影响 PK 状态及部分进化。",
    ),
    (
        "intimacy_increase_per_earn_xp",
        "每次获得经验亲密度增加量",
        CfgKind::Num,
        "关闭宠物蛋模式时也不应设置为 0。",
    ),
    (
        "intimacy_increase_multiple",
        "亲密度增加倍率",
        CfgKind::Num,
        "若填 0，宠物蛋无法通过正常孵化。",
    ),
    ("", "治疗设定", CfgKind::Section("治疗设定"), ""),
    (
        "revive_time",
        "宠物复活所需时间",
        CfgKind::Num,
        "单位：分钟。",
    ),
    ("medical_price", "宠物单次治疗费用", CfgKind::Num, ""),
    (
        "posts_count_for_wakeup",
        "宠物复活所需回帖数量",
        CfgKind::Num,
        "",
    ),
    ("", "捕捉设定", CfgKind::Section("捕捉设定"), ""),
    ("is_enable_catch", "是否开放捕捉", CfgKind::Bool, ""),
    (
        "catch_price_in_catch_area",
        "捕捉区域进入费用",
        CfgKind::Num,
        "",
    ),
    (
        "pve_catch_xp_multiple",
        "捕捉经验倍率",
        CfgKind::Num,
        "填 0 采用地图经验倍数设置。",
    ),
    (
        "pve_catch_level",
        "可捕捉等级",
        CfgKind::Num,
        "填 0 采用各个宠物自己的设置。",
    ),
    ("", "PVE 设定", CfgKind::Section("PVE 设定"), ""),
    (
        "is_enable_earn_xp_on_pve",
        "是否开放战斗获得经验",
        CfgKind::Bool,
        "关闭后无法获得战斗经验。",
    ),
    ("drop_money_on_pve", "是否掉落金钱", CfgKind::Bool, ""),
    (
        "drop_money_config_by_global",
        "金钱掉落配置来源",
        CfgKind::Bool,
        "",
    ),
    (
        "drop_money_percent_min_on_pve",
        "金钱掉落下限（全局）",
        CfgKind::Num,
        "以全局配置为准时生效",
    ),
    (
        "drop_money_percent_max_on_pve",
        "金钱掉落上限（全局）",
        CfgKind::Num,
        "",
    ),
    (
        "drop_money_level_gap",
        "等级差距上限",
        CfgKind::Num,
        "宠物比野怪高出超过此等级数时不掉落宠物币（经验照常获得）。填 0 表示不限制。",
    ),
    (
        "drop_money_daily_limit",
        "每日宠物币上限",
        CfgKind::Num,
        "每名玩家每天（站点时区）在 PVE 战斗中最多获得的宠物币，超出部分不发放。填 0 表示不限制。",
    ),
    ("", "PVP 设定", CfgKind::Section("PVP 设定"), ""),
    ("is_enable_pvp", "是否开放 PVP", CfgKind::Bool, ""),
    (
        "is_enable_earn_xp_on_pvp",
        "PVP 是否获得经验",
        CfgKind::Bool,
        "",
    ),
    ("pvp_xp_multiple", "PVP 经验倍率", CfgKind::Num, ""),
    ("cancel_pvp_price", "取消 PVP 费用", CfgKind::Num, ""),
    ("", "宠物蛋设定", CfgKind::Section("宠物蛋设定"), ""),
    ("is_enable_egg", "是否开放宠物蛋直接领取", CfgKind::Bool, ""),
    ("is_enable_buy_egg", "是否允许购买宠物蛋", CfgKind::Bool, ""),
    (
        "is_enable_buy_pokemon",
        "是否允许购买宠物",
        CfgKind::Bool,
        "",
    ),
    (
        "is_enable_multiple_eggs",
        "是否允许持有多个宠物蛋",
        CfgKind::Bool,
        "仅对免费领取有效。",
    ),
    ("egg_price", "宠物蛋购买费用", CfgKind::Num, ""),
    (
        "hatch_egg_intimacy",
        "孵化所需最低亲密度",
        CfgKind::Num,
        "最大 255；小于 50 则直接孵化",
    ),
];

/// 单个配置值的显示文本（布尔用 "1"/"" 与 DB 一致）。
fn config_value_text(config: &serde_json::Value, key: &str) -> String {
    match config.get(key) {
        Some(serde_json::Value::Bool(b)) => {
            if *b {
                "1".to_string()
            } else {
                String::new()
            }
        }
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn config_value_bool(config: &serde_json::Value, key: &str) -> bool {
    match config.get(key) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(serde_json::Value::String(s)) => {
            matches!(
                s.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        }
        _ => false,
    }
}

/// 改一个配置值并重建 draft 文本（dirty 判定依赖 draft 与 saved 的差异）。
pub fn set_config_field(state: &AppState, key: &str, value: &str, checked: bool) {
    let cfg = state.config.clone();
    let Ok(mut parsed) = serde_json::from_str::<serde_json::Value>(&cfg.draft.get()) else {
        return;
    };
    let Some(obj) = parsed.as_object_mut() else {
        return;
    };
    let is_bool = matches!(obj.get(key), Some(serde_json::Value::Bool(_)));
    if is_bool
        || CONFIG_FIELDS
            .iter()
            .any(|(k, _, kind, _)| *k == key && *kind == CfgKind::Bool)
    {
        // 布尔沿用 DB 的 "1"/"" 文本形态：服务端 data_type 是 string 的
        // 键也只认这种写法。
        obj.insert(
            key.to_string(),
            serde_json::Value::String(if checked { "1" } else { "" }.to_string()),
        );
    } else {
        obj.insert(
            key.to_string(),
            serde_json::Value::String(value.to_string()),
        );
    }
    cfg.draft
        .inner()
        .set(serde_json::to_string_pretty(&parsed).unwrap_or_default());
    crate::request_remount();
}

pub fn toggle_config_bool(state: &AppState, key: &str) {
    let cfg = state.config.clone();
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&cfg.draft.get()) else {
        return;
    };
    let next = !config_value_bool(&parsed, key);
    set_config_field(state, key, if next { "1" } else { "" }, next);
}

pub fn toggle_config_raw_mode(state: &AppState) {
    let cf = state.config_form.clone();
    cf.raw_mode.inner().set(!cf.raw_mode.get());
    crate::request_remount();
}

// -- 新闻公告列表编辑器 ------------------------------------------------------

fn announcements_of(config: &serde_json::Value) -> Vec<serde_json::Value> {
    match config.get("news_announcements") {
        Some(serde_json::Value::Array(items)) => items.clone(),
        // 服务端可能把 JSON 存成字符串（DB 里就是 "[]"）。
        Some(serde_json::Value::String(s)) => {
            serde_json::from_str::<Vec<serde_json::Value>>(s).unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

fn write_announcements(state: &AppState, items: Vec<serde_json::Value>) {
    let cfg = state.config.clone();
    let Ok(mut parsed) = serde_json::from_str::<serde_json::Value>(&cfg.draft.get()) else {
        return;
    };
    if let Some(obj) = parsed.as_object_mut() {
        // 写成紧凑 JSON 字符串：DB 里这一列是 string，服务端按字符串接收。
        obj.insert(
            "news_announcements".to_string(),
            serde_json::Value::String(
                serde_json::to_string(&items).unwrap_or_else(|_| "[]".into()),
            ),
        );
    }
    cfg.draft
        .inner()
        .set(serde_json::to_string_pretty(&parsed).unwrap_or_default());
    crate::request_remount();
}

pub fn open_announcement(state: &AppState, index: Option<usize>) {
    let cf = state.config_form.clone();
    let cfg = state.config.clone();
    let items = match serde_json::from_str::<serde_json::Value>(&cfg.draft.get()) {
        Ok(v) => announcements_of(&v),
        Err(_) => Vec::new(),
    };
    match index {
        Some(i) => {
            let item = items.get(i).cloned().unwrap_or_default();
            cf.ann_title.inner().set(json_str(&item, "title"));
            cf.ann_url.inner().set(json_str(&item, "url"));
        }
        None => {
            cf.ann_title.inner().set(String::new());
            cf.ann_url.inner().set(String::new());
        }
    }
    cf.ann_editing.inner().set(index);
    cf.ann_open.inner().set(true);
    crate::request_remount();
}

pub fn close_announcement(state: &AppState) {
    let cf = state.config_form.clone();
    cf.ann_open.inner().set(false);
    crate::request_remount();
}

pub fn set_announcement_field(state: &AppState, key: &str, value: &str) {
    let cf = state.config_form.clone();
    match key {
        "title" => cf.ann_title.inner().set(value.to_string()),
        "url" => cf.ann_url.inner().set(value.to_string()),
        _ => {}
    }
    crate::request_remount();
}

pub fn save_announcement(state: &AppState) {
    let cf = state.config_form.clone();
    let cfg = state.config.clone();
    let title = cf.ann_title.get().trim().to_string();
    if title.is_empty() {
        crate::state::show_toast_silent(&cfg, ToastKind::Error, "公告标题不能为空".to_string());
        crate::request_remount();
        return;
    }
    let Ok(draft) = serde_json::from_str::<serde_json::Value>(&cfg.draft.get()) else {
        return;
    };
    let mut items = announcements_of(&draft);
    let entry = serde_json::json!({ "title": title, "url": cf.ann_url.get().trim() });
    match cf.ann_editing.get() {
        Some(i) if i < items.len() => items[i] = entry,
        Some(_) => items.push(entry),
        None => {
            // Dioxus 版上限 6 条，这里保持一致。
            if items.len() >= 6 {
                crate::state::show_toast_silent(
                    &cfg,
                    ToastKind::Error,
                    "最多只能配置 6 条公告".to_string(),
                );
                crate::request_remount();
                return;
            }
            items.push(entry);
        }
    }
    write_announcements(state, items);
    cf.ann_open.inner().set(false);
    crate::request_remount();
}

pub fn remove_announcement(state: &AppState, index: usize) {
    let cfg = state.config.clone();
    let Ok(draft) = serde_json::from_str::<serde_json::Value>(&cfg.draft.get()) else {
        return;
    };
    let mut items = announcements_of(&draft);
    if index < items.len() {
        items.remove(index);
        write_announcements(state, items);
    }
}

/// 配置页里布尔字段的两个按钮文案（Dioxus `BoolField` 的 true/false label）。
fn config_bool_labels(key: &str) -> (&'static str, &'static str) {
    match key {
        "drop_money_on_pve" => ("掉落", "不掉落"),
        "drop_money_config_by_global" => ("以全局配置为准", "以宠物各自设置为准"),
        "is_enable_buy_egg" | "is_enable_buy_pokemon" => ("是", "否"),
        "is_enable_multiple_eggs" => ("允许", "不允许"),
        _ => ("开放", "关闭"),
    }
}

/// 数字字段的后缀（Dioxus `NumberField` 的 `suffix`）：只有复活时间带「分钟」。
fn config_number_suffix(key: &str) -> &'static str {
    match key {
        "revive_time" => "分钟",
        _ => "",
    }
}

/// 配置页文本字段的占位文字（Dioxus `TextField` 的 placeholder；浏览器回归
/// 按 `getByPlaceholder('输入公告标题')` 找公告标题）。
fn config_placeholder(key: &str) -> &'static str {
    match key {
        "ann_title" => "输入公告标题",
        "ann_url" => "https://...",
        _ => "",
    }
}

/// 全局配置的分节表单（Dioxus `Section` + `TextField` / `NumberField` /
/// `BoolField` / `NewsAnnouncementsField`）。
///
/// 字段值从草稿 JSON 读，改动经 [`set_config_field`] 写回；表单本身不知道
/// 禁用与否——外层 `fieldset` 统一禁用。
fn config_form_sections(st: &AppState) -> Vec<VNode> {
    let cfg = st.config.clone();
    let cf = st.config_form.clone();
    // 还没成功读过一次配置时草稿是空的：字段照样画出来（值取默认），整块由
    // 外层 fieldset 禁用（Dioxus 同）；只有真正读到了坏 JSON 才给提示。
    let draft_text = cfg.draft.get();
    let config: serde_json::Value = match serde_json::from_str(&draft_text) {
        Ok(config) => config,
        Err(_) if draft_text.trim().is_empty() && !cfg.initialized.get() => {
            serde_json::json!({})
        }
        Err(_) => {
            return vec![rsx! {
                p { class: "admin-empty-hint", "配置内容不是合法 JSON。" }
            }];
        }
    };

    let mut sections: Vec<VNode> = Vec::new();
    let mut current_title: Option<&'static str> = None;
    let mut body: Vec<VNode> = Vec::new();

    macro_rules! flush_section {
        () => {
            if let Some(title) = current_title.take() {
                let nodes: Vec<VNode> = std::mem::take(&mut body);
                sections.push(config_section(title, nodes));
            }
        };
    }

    for (key, label, kind, hint) in CONFIG_FIELDS {
        let label: &str = label;
        let hint: &str = hint;
        if let CfgKind::Section(title) = kind {
            flush_section!();
            current_title = Some(title);
            // 基础设定里，公告链接之后紧跟新闻公告列表（Dioxus 同序）。
            continue;
        }
        let k = key.to_string();
        match kind {
            CfgKind::Bool => {
                let on = config_value_bool(&config, key);
                let (true_label, false_label) = config_bool_labels(key);
                let toggle_state = st.clone();
                let toggle_key = k.clone();
                body.push(crate::dx::bool_input(
                    label,
                    on,
                    true_label,
                    false_label,
                    hint,
                    false,
                    move |next| {
                        set_config_field(
                            &toggle_state,
                            &toggle_key,
                            if next { "1" } else { "" },
                            next,
                        )
                    },
                ));
            }
            CfgKind::Num | CfgKind::Text => {
                let value = config_value_text(&config, key);
                let is_num = *kind == CfgKind::Num;
                let field_state = st.clone();
                let field_key = k.clone();
                let control: VNode = if is_num {
                    // Dioxus NumberField：min/max 取 u64 边界，可带后缀（「分钟」）。
                    let suffix = config_number_suffix(key);
                    rsx! {
                        div { class: "field-input-row",
                            input {
                                class: "admin-input",
                                "type": "number",
                                min: "0",
                                max: "18446744073709551615",
                                value: value.as_str(),
                                oninput: move |event: tairitsu_vdom::InputEvent| {
                                    if let Ok(num) = event.value.trim().parse::<u64>() {
                                        set_config_field(&field_state, &field_key, &num.to_string(), false);
                                    }
                                },
                            }
                            if !suffix.is_empty() {
                                span { class: "field-suffix", "{suffix}" }
                            }
                        }
                    }
                } else {
                    let placeholder = config_placeholder(key);
                    rsx! {
                        input {
                            class: "admin-input",
                            "type": "text",
                            value: value.as_str(),
                            placeholder: placeholder,
                            oninput: move |event: tairitsu_vdom::InputEvent| {
                                set_config_field(&field_state, &field_key, &event.value, false);
                            },
                        }
                    }
                };
                let hint_node = match config_field_hint(hint) {
                    Some(node) => node,
                    None => VNode::empty(),
                };
                // Dioxus 的 TextField / NumberField 都渲染非空 hint。
                let nodes: Vec<VNode> = vec![
                    rsx! { span { class: "field-label", "{label}" } },
                    hint_node,
                    control,
                ];
                body.push(rsx! {
                    label { class: "config-field", ..nodes }
                });
            }
            CfgKind::Section(_) => {}
        }
        if *key == "ann_url" {
            body.push(news_announcements_field(st, &config));
        }
    }
    flush_section!();

    // 未建模的键原样列出，避免用户以为它们不存在。
    let mut extra_rows: Vec<VNode> = Vec::new();
    let modeled: Vec<&str> = CONFIG_FIELDS.iter().map(|(k, _, _, _)| *k).collect();
    if let Some(obj) = config.as_object() {
        for (k, v) in obj {
            if modeled.contains(&k.as_str()) || k == "news_announcements" || k == "version" {
                continue;
            }
            let text = match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            extra_rows.push(rsx! {
                div { class: "config-field",
                    span { class: "field-label", "{k}" }
                    span { class: "field-hint", "{text}" }
                }
            });
        }
    }
    if !extra_rows.is_empty() {
        sections.push(config_section("其他键（只读，原样保留）", extra_rows));
    }

    // 公告编辑弹窗（Dioxus NewsAnnouncementsField 的 modal form）。
    if cf.ann_open.get() {
        let editing = cf.ann_editing.get();
        let title = match editing {
            Some(i) => format!("编辑公告 #{}", i + 1),
            None => "新增公告".to_string(),
        };
        let close_state = st.clone();
        let cancel_state = st.clone();
        let save_state = st.clone();
        let title_field = st.clone();
        let url_field = st.clone();
        let ann_title = cf.ann_title.get();
        let ann_url = cf.ann_url.get();
        let form = rsx! {
            div { class: "admin-news-announcements__modal-form",
                div { class: "admin-field",
                    label { class: "admin-field__label", "公告标题" }
                    input {
                        class: "admin-input",
                        "type": "text",
                        value: ann_title.as_str(),
                        placeholder: "输入公告标题",
                        oninput: move |event: tairitsu_vdom::InputEvent| {
                            set_announcement_field(&title_field, "title", &event.value)
                        },
                    }
                }
                div { class: "admin-field",
                    label { class: "admin-field__label", "链接地址（可选）" }
                    input {
                        class: "admin-input",
                        "type": "text",
                        value: ann_url.as_str(),
                        placeholder: "https://...",
                        oninput: move |event: tairitsu_vdom::InputEvent| {
                            set_announcement_field(&url_field, "url", &event.value)
                        },
                    }
                }
                div { class: "admin-actions",
                    {crate::dx::btn("取消", "", false, None, move || close_announcement(&cancel_state))}
                    {crate::dx::btn("保存", "admin-btn--primary", false, None, move || save_announcement(&save_state))}
                }
            }
        };
        sections.push(crate::dx::action_modal(
            &title,
            false,
            std::rc::Rc::new(move || close_announcement(&close_state)),
            form,
        ));
    }
    sections
}

fn config_field_hint(hint: &str) -> Option<VNode> {
    if hint.is_empty() {
        return None;
    }
    let hint = hint.to_string();
    Some(rsx! {
        span { class: "field-hint", "{hint}" }
    })
}

/// Dioxus `Section`：`details.admin-card.admin-section[open]`。
fn config_section(title: &str, children: Vec<VNode>) -> VNode {
    let title = title.to_string();
    rsx! {
        details { class: "admin-card admin-section", open: true,
            summary { class: "section-summary", "{title}" }
            div { class: "section-body", ..children }
        }
    }
}

/// 新闻公告列表（Dioxus `NewsAnnouncementsField`）：条目 + 编辑 / 删除 +
/// 「新增公告」。
fn news_announcements_field(st: &AppState, config: &serde_json::Value) -> VNode {
    let items = announcements_of(config);
    let mut item_nodes: Vec<VNode> = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let title = json_str(item, "title");
        let url = json_str(item, "url");
        let edit_state = st.clone();
        let del_state = st.clone();
        item_nodes.push(rsx! {
            div { class: "admin-news-announcements__item",
                div { class: "admin-news-announcements__item-content",
                    div { class: "admin-news-announcements__item-title", "{title}" }
                    div { class: "admin-news-announcements__item-url", "{url}" }
                }
                div { class: "admin-news-announcements__item-actions",
                    {crate::dx::btn("编辑", "admin-btn--small", false, None, move || {
                        open_announcement(&edit_state, Some(idx))
                    })}
                    {crate::dx::btn("删除", "admin-btn--small admin-btn--danger", false, None, move || {
                        remove_announcement(&del_state, idx)
                    })}
                }
            }
        });
    }
    let empty = if items.is_empty() {
        rsx! {
            div { class: "admin-news-announcements__empty", "暂无公告，点击下方按钮添加" }
        }
    } else {
        VNode::empty()
    };
    let new_state = st.clone();
    rsx! {
        div { class: "admin-news-announcements",
            label { class: "field-label", "首页新闻公告列表" }
            div { class: "admin-news-announcements__list", ..item_nodes }
            {empty}
            {crate::dx::btn("新增公告", "admin-btn--primary", false, None, move || {
                open_announcement(&new_state, None)
            })}
        }
    }
}

// ---------------------------------------------------------------------------
// 行删除确认弹窗（切片 15）
// ---------------------------------------------------------------------------

/// 页键 → (实体名, delete 端点实体, 列表状态, 列表 SPEC)。us 不在列：用户行没有删除。
fn delete_target(
    st: &AppState,
    page: &str,
) -> Option<(
    &'static str,
    &'static str,
    crate::state::ListState,
    crate::state::EntitySpec,
)> {
    match page {
        "pk" => Some((
            "宠物",
            "pokemon_type",
            st.pokemon.clone(),
            crate::state::POKEMON_SPEC,
        )),
        "it" => Some((
            "物品",
            "item_type",
            st.item.clone(),
            crate::state::ITEM_SPEC,
        )),
        "mp" => Some(("地图", "map_info", st.map.clone(), crate::state::MAP_SPEC)),
        "ev" => Some((
            "进化链",
            "evolution_info",
            st.evolution.clone(),
            crate::state::EVOLUTION_SPEC,
        )),
        "sk" => Some((
            "技能",
            "skill_type",
            st.skill.clone(),
            crate::state::SKILL_SPEC,
        )),
        "ef" => Some((
            "效果",
            "effect_data",
            st.effect.clone(),
            crate::state::EFFECT_SPEC,
        )),
        _ => None,
    }
}

/// 行名展示键：各实体列表里最像「名字」的字段。
fn delete_row_label(item: &serde_json::Value, page: &str) -> String {
    match page {
        "pk" | "it" | "sk" => json_str(item, "name"),
        "mp" => json_str(item, "name"),
        "ef" => json_str(item, "code"),
        "ev" => {
            let s = json_str(item, "source_name");
            let t = json_str(item, "target_name");
            if s.is_empty() && t.is_empty() {
                String::new()
            } else {
                format!("{s} → {t}")
            }
        }
        _ => String::new(),
    }
}

pub fn open_delete_confirm(state: &AppState, page: &str, id: u64) {
    if delete_target(state, page).is_none() {
        return;
    }
    let label = {
        let ls = match page {
            "pk" => state.pokemon.clone(),
            "it" => state.item.clone(),
            "mp" => state.map.clone(),
            "ev" => state.evolution.clone(),
            "sk" => state.skill.clone(),
            "ef" => state.effect.clone(),
            _ => state.pokemon.clone(),
        };
        ls.rows
            .get()
            .into_iter()
            .find(|r| json_u64(r, "id") == id)
            .map(|r| delete_row_label(&r, page))
            .unwrap_or_default()
    };
    let d = state.delete.clone();
    d.page.inner().set(page.to_string());
    d.id.inner().set(Some(id));
    d.label.inner().set(label);
    d.err.inner().set(None);
    d.open.inner().set(true);
    crate::request_remount();
}

pub fn close_delete_confirm(state: &AppState) {
    let d = state.delete.clone();
    if d.busy.get() {
        return;
    }
    d.open.inner().set(false);
    crate::request_remount();
}

pub fn submit_delete(state: &AppState) {
    let d = state.delete.clone();
    if d.busy.get() {
        return;
    }
    let Some(id) = d.id.get() else { return };
    let page = d.page.get();
    let Some((_, entity, ls, spec)) = delete_target(state, &page) else {
        return;
    };
    d.busy.inner().set(true);
    d.err.inner().set(None);
    crate::request_remount();
    let st = state.clone();
    crate::api::delete_entity(
        entity,
        id,
        Box::new(move |result: Result<(), String>| {
            let d = st.delete.clone();
            match result {
                Ok(()) => {
                    d.open.inner().set(false);
                    d.busy.inner().set(false);
                    ls.loaded.inner().set(None);
                    ls.rows.inner().set(Vec::new());
                    crate::request_remount();
                    reload_list(&st, spec, &ls);
                }
                Err(e) => {
                    d.busy.inner().set(false);
                    d.err.inner().set(Some(format!("删除失败：{e}")));
                    crate::request_remount();
                }
            }
        }),
    );
}

/// 删除确认弹窗（挂载在 Admin 壳层，全页共用）。
fn delete_confirm_modal(st: &AppState) -> VNode {
    let d = st.delete.clone();
    if !d.open.get() {
        return VNode::empty();
    }
    let page = d.page.get();
    let Some((entity_title, _, _, _)) = delete_target(st, &page) else {
        return VNode::empty();
    };
    let id = d.id.get();
    let id_text = id.map(|n| n.to_string()).unwrap_or_default();
    let label = d.label.get();
    let display = if label.is_empty() {
        format!("#{id_text}")
    } else {
        format!("{label}（#{id_text}）")
    };
    let busy = d.busy.get();
    let title = format!("删除{}", entity_title);
    let confirm_label = if busy { "删除中..." } else { "确认删除" };
    let question = format!("确定要删除 {display} 吗？此操作不可撤销。");
    // 失败原因接在确认文案后面：hikari 的 ConfirmDialog 只有一段 message。
    let message = match d.err.get() {
        Some(e) => format!("{question}\n删除失败：{e}"),
        None => question,
    };
    let cancel_state = st.clone();
    let confirm_state = st.clone();
    ConfirmDialog(ConfirmDialogProps {
        open: true,
        title,
        message,
        confirm_label: confirm_label.to_string(),
        confirm_variant: ConfirmVariant::Danger,
        cancel_label: "取消".to_string(),
        loading: busy,
        // 取消按钮、右上角 ×、点遮罩、Esc 在 hikari 里都汇到 on_cancel。
        on_cancel: Some(EventHandler::new(
            move |_event: tairitsu_vdom::MouseEvent| close_delete_confirm(&cancel_state),
        )),
        on_confirm: Some(EventHandler::new(
            move |_event: tairitsu_vdom::MouseEvent| submit_delete(&confirm_state),
        )),
        ..Default::default()
    })
}
