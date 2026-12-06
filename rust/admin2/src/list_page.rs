//! 七张数据列表页共用的页面壳：Dioxus 版式（`pages/*_data.rs` +
//! `pages/shared.rs` 的 `ListBottomDock` / `FilterCollapsiblePanel`）。
//!
//! 七张列表页（宠物 / 物品 / 地图 / 用户 / 进化 / 技能 / 效果）只有「表格列」
//! 与「每行能做什么」不同，其余全在这里：
//!
//! ```text
//! section.admin-page.admin-data-page
//!   ├─ 页头     只有 h2（没有动作按钮）
//!   ├─ 底部 dock   总数 / 已加载 + 新增 / 重新加载 / 筛选（sticky；DOM 位置紧随
//!   │             页头，与 Dioxus 相同，靠 order: 999 排到视觉末尾）
//!   ├─ 折叠筛选  默认收起，dock 的「筛选」按钮展开；每个字段一行 FilterFieldRow
//!   └─ 表格卡片 div#{key}-table-scroll.admin-card.data-table-card
//!          loading | empty-hint | table.admin-table.admin-table--{kind}；has_more 时加载更多
//! ```
//!
//! 行是调用方给的 VNode（`DxTableShape::rows`）：hikari 的表格行没有点击
//! 事件，Dioxus 的行可点击、行内还可能自带操作按钮。
//!
//! 筛选的值 / 启用 / operator 都在 `ListState`；输入只写状态、不请求重挂
//! （重挂会打断输入），「应用筛选」/「重置筛选」才由那边的动作触发。

use std::rc::Rc;

use tairitsu_macros::rsx;
use tairitsu_vdom::VNode;

use crate::app_state::AppState;
use crate::hk::{self, HkAction};
use crate::lucide::LucideIcon;
use crate::pages::{
    apply_list_filters_pub, load_more_list_pub, reload_list_pub, reset_list_filters_pub,
};
use crate::state::{EntitySpec, FilterKind, ListState};

/// Dioxus 表格的「新增」按钮：(文案, 点击回调)。文案是 dock 里图标按钮的
/// title / aria-label（验收脚本按它找按钮：「新增宠物」「新增道具」「新增地图」）。
type CreateAction = Option<(&'static str, Rc<dyn Fn()>)>;

/// 清空并重新拉取一张列表（dock 的「重新加载」）。
fn reload(st: &AppState, spec: EntitySpec, ls: &ListState) {
    ls.loaded.inner().set(None);
    ls.rows.inner().set(Vec::new());
    crate::request_remount();
    reload_list_pub(st, spec, ls);
}

/// 行操作菜单 + 它的透明遮罩（点到别处即收起）。`actions` 是当前页为该行
/// 给出的操作；点其中一项时先收起菜单再执行。
pub fn row_menu_overlay(st: &AppState, actions: Vec<HkAction>) -> VNode {
    let Some(menu) = st.row_menu.get() else {
        return VNode::empty();
    };
    let close_state = st.clone();
    let actions: Vec<HkAction> = actions
        .into_iter()
        .map(|action| {
            let run = action.run.clone();
            let pick_state = st.clone();
            HkAction {
                label: action.label,
                variant: action.variant,
                disabled: action.disabled,
                icon: action.icon,
                testid: action.testid,
                run: Rc::new(move || {
                    pick_state.row_menu.inner().set(None);
                    crate::request_remount();
                    run();
                }),
            }
        })
        .collect();
    let menu = hk::anchored_menu(menu.anchor, actions, "admin-row-menu");
    rsx! {
        div {
            class: "admin-row-menu-layer",
            div {
                class: "admin-menu-backdrop admin-row-menu-backdrop",
                "data-test-adm-row-menu-backdrop": "1",
                onclick: move |_| {
                    close_state.row_menu.inner().set(None);
                    crate::request_remount();
                },
            }
            ..vec![menu]
        }
    }
}

// ---------------------------------------------------------------------------
// 底部 dock（pages/shared.rs 的 ListBottomDock）
// ---------------------------------------------------------------------------

/// `ListBottomDock` 的入参（与 Dioxus 组件的 props 逐项对应；`on_*` 是回调）。
pub struct DockProps {
    pub total_count: u64,
    pub loaded_count: u64,
    pub is_filtered: bool,
    /// 全局忙：三个按钮一起禁用。
    pub disabled: bool,
    pub show_create: bool,
    pub create_title: &'static str,
    pub create_disabled: bool,
    pub on_create: Option<Rc<dyn Fn()>>,
    pub reload_disabled: bool,
    pub on_reload: Rc<dyn Fn()>,
    pub show_filter: bool,
    pub on_filter_toggle: Rc<dyn Fn()>,
}

/// `ListBottomDock`：`div.admin-list-bottom-dock` = 状态区（总数 / 已加载）+
/// 三个图标按钮（新增 / 重新加载 / 筛选）。筛选生效时「筛选」按钮带
/// `admin-icon-button--active`。提示文案走 `dx::icon_button` 的 title /
/// aria-label。
pub fn list_bottom_dock(props: DockProps) -> VNode {
    let total = props.total_count.to_string();
    let loaded = props.loaded_count.to_string();
    let mut actions: Vec<VNode> = Vec::new();
    if props.show_create {
        if let Some(on_create) = props.on_create {
            actions.push(crate::dx::icon_button(
                LucideIcon::Plus,
                props.create_title,
                props.disabled || props.create_disabled,
                crate::dx::IconBtnSize::Default,
                None,
                move || on_create(),
            ));
        }
    }
    let on_reload = props.on_reload;
    actions.push(crate::dx::icon_button(
        // hikari 的图标集没有 RotateCcw；Loading（一段圆弧）是 hikari 自己
        // 代替「重试」的写法（theme/error_boundary.rs）。
        LucideIcon::RotateCcw,
        "重新加载",
        props.disabled || props.reload_disabled,
        crate::dx::IconBtnSize::Default,
        None,
        move || on_reload(),
    ));
    if props.show_filter {
        let active = props.is_filtered.then_some("admin-icon-button--active");
        let on_toggle = props.on_filter_toggle;
        actions.push(crate::dx::icon_button(
            LucideIcon::Search,
            "筛选",
            props.disabled,
            crate::dx::IconBtnSize::Default,
            active,
            move || on_toggle(),
        ));
    }
    rsx! {
        div { class: "admin-list-bottom-dock",
            div { class: "admin-list-bottom-dock__status",
                div { class: "admin-list-bottom-dock__summary",
                    span { class: "admin-list-status-bar__item",
                        span { class: "admin-list-status-bar__label", "总数" }
                        strong { class: "admin-list-status-bar__value", "{total}" }
                    }
                    span { class: "admin-list-status-bar__item",
                        span { class: "admin-list-status-bar__label", "已加载" }
                        strong { class: "admin-list-status-bar__value", "{loaded}" }
                    }
                }
            }
            div { class: "admin-list-bottom-dock__actions", ..actions }
        }
    }
}

// ---------------------------------------------------------------------------
// 折叠筛选面板（pages/shared.rs 的 FilterCollapsiblePanel / FilterFieldRow）
// ---------------------------------------------------------------------------

/// `FilterCollapsiblePanel` 的入参；`fields` 是调用方按各自筛选状态画好的
/// `FilterFieldRow`。
pub struct FilterPanelProps {
    pub fields: Vec<VNode>,
    pub disabled: bool,
    pub visible: bool,
    pub on_close: Rc<dyn Fn()>,
    pub on_apply: Rc<dyn Fn()>,
    pub on_reset: Rc<dyn Fn()>,
}

/// `FilterCollapsiblePanel`：`div.admin-inline-filter[.is-open]` = 遮罩（点击
/// 关闭）+ 字段列表 + 页脚（「应用筛选」/「查询中...」+「重置筛选」）。收起时
/// 节点仍在（透明且不响应指针），与 Dioxus 相同。
pub fn filter_collapsible_panel(props: FilterPanelProps) -> VNode {
    let class = if props.visible {
        "admin-inline-filter is-open"
    } else {
        "admin-inline-filter"
    };
    let on_close = props.on_close;
    let on_apply = props.on_apply;
    let on_reset = props.on_reset;
    let apply_label = if props.disabled {
        "查询中..."
    } else {
        "应用筛选"
    };
    rsx! {
        div { class: class,
            div {
                class: "admin-inline-filter__backdrop",
                onclick: move |_: tairitsu_vdom::MouseEvent| on_close(),
            }
            div { class: "admin-inline-filter__body", ..props.fields }
            div { class: "admin-inline-filter__footer",
                {crate::dx::btn(apply_label, "admin-btn--primary", props.disabled, None, move || on_apply())}
                {crate::dx::btn("重置筛选", "", props.disabled, None, move || on_reset())}
            }
        }
    }
}

/// 字段的 operator 下拉选项（Dioxus `operator_options`）：主键只有「=」；
/// 文本是「包含 / 不包含」（服务端对文本的 equal 与 contains 同义）；数字六种。
fn operator_options(kind: FilterKind) -> &'static [(&'static str, &'static str)] {
    match kind {
        FilterKind::Id => &[("equal", "=")],
        FilterKind::Text => &[("equal", "包含"), ("not_equal", "不包含")],
        FilterKind::Number => &[
            ("equal", "="),
            ("not_equal", "≠"),
            ("greater", ">"),
            ("greater_or_equal", ">="),
            ("less", "<"),
            ("less_or_equal", "<="),
        ],
    }
}

/// 四个筛选字段的下标：0 ID / 1 名称 / 2 a / 3 b（`ListState::f_on` /
/// `f_op` 的顺序）。
fn slot_value(ls: &ListState, slot: usize) -> String {
    match slot {
        1 => ls.f_name.get(),
        2 => ls.f_a.get(),
        3 => ls.f_b.get(),
        _ => ls.f_id.get(),
    }
}

fn set_slot_value(ls: &ListState, slot: usize, value: String) {
    match slot {
        1 => ls.f_name.inner().set(value),
        2 => ls.f_a.inner().set(value),
        3 => ls.f_b.inner().set(value),
        _ => ls.f_id.inner().set(value),
    }
}

/// `FilterFieldRow`（shared.rs:345）：`div.filter-field` = 标题行
/// （`span.field-label` + 启用开关 `button.admin-switch[.is-active]`）+ 控件行
/// （operator 下拉 + 值输入）。字段未启用或全局忙时控件禁用。输入只写状态、
/// 不请求重挂。`id` 挂在值输入框上（`dx-f-{字段}-{页面键}`）。
fn filter_field_row(
    ls: &ListState,
    slot: usize,
    id: String,
    label: String,
    kind: FilterKind,
    default_operator: &'static str,
    disabled: bool,
) -> VNode {
    let value = slot_value(ls, slot);
    let enabled = ls.filter_enabled(slot);
    let control_disabled = disabled || !enabled;
    // 下拉当前选中的键：没改过用 EntitySpec 的默认；文本字段的「contains」
    // 显示成 Dioxus 的「包含」（键 equal，服务端同义）。
    let effective = ls
        .filter_operator(slot)
        .unwrap_or_else(|| default_operator.to_string());
    let current = if kind == FilterKind::Text && effective == "contains" {
        "equal".to_string()
    } else {
        effective
    };
    let mut option_nodes: Vec<VNode> = Vec::new();
    for (key, text) in operator_options(kind) {
        let key = (*key).to_string();
        let text = (*text).to_string();
        let selected = key == current;
        option_nodes.push(rsx! {
            option { value: key.as_str(), selected: selected, "{text}" }
        });
    }
    let input_type = if kind == FilterKind::Number {
        "number"
    } else {
        "text"
    };
    let switch_class = if enabled {
        "admin-switch is-active"
    } else {
        "admin-switch"
    };
    let switch_ls = ls.clone();
    let operator_ls = ls.clone();
    let value_ls = ls.clone();
    rsx! {
        div { class: "filter-field",
            // 第一行：标题（左）和开关（右）
            div { class: "filter-field-header",
                span { class: "field-label", "{label}" }
                button {
                    class: switch_class,
                    "type": "button",
                    disabled: disabled,
                    onclick: move |_: tairitsu_vdom::MouseEvent| {
                        switch_ls.set_filter_enabled(slot, !enabled);
                        crate::request_remount();
                    },
                    span { class: "admin-switch__track",
                        span { class: "admin-switch__thumb" }
                    }
                }
            }
            // 第二行：operator 下拉 + 值输入
            div { class: "filter-control-row filter-control-row--inline",
                select {
                    class: "admin-input admin-input--operator admin-input--compact",
                    disabled: control_disabled,
                    value: current.as_str(),
                    onchange: move |event: tairitsu_vdom::ChangeEvent| {
                        operator_ls.set_filter_operator(slot, Some(event.value.clone()));
                        crate::request_remount();
                    },
                    ..option_nodes
                }
                input {
                    class: "admin-input",
                    id: id.as_str(),
                    "type": input_type,
                    disabled: control_disabled,
                    value: value.as_str(),
                    oninput: move |event: tairitsu_vdom::InputEvent| {
                        set_slot_value(&value_ls, slot, event.value.clone())
                    },
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 页面壳
// ---------------------------------------------------------------------------

/// 一张 Dioxus 版式数据页的可变部分：表头 + 每行的 `tr`。
pub struct DxTableShape<'a> {
    pub columns: &'static [&'static str],
    /// 表格的 BEM 修饰键（`admin-table--user` 的 `user`）。
    pub kind: &'static str,
    pub rows: RowsFn<'a>,
    /// 空表提示；None 用「暂无{标题}数据。」（标题本身带「数据」二字的页面
    /// 给出 Dioxus 原句，免得拼出「暂无用户数据数据。」）。
    pub empty_hint: Option<&'static str>,
}

/// 一张 Dioxus 版式数据页的行（`tbody` 的内容）。
type RowsFn<'a> = Box<dyn Fn(&AppState) -> Vec<VNode> + 'a>;

/// Dioxus 版式的一张数据列表页（`section.admin-page.admin-data-page`）：只有
/// h2 的页头、底部 dock（总数 / 已加载 + 新增 / 重新加载 / 筛选）、默认收起的
/// 折叠筛选面板、`table.admin-table`、加载更多。`key` 是页面键（滚动容器
/// 与筛选项的元素 id 用，对齐 Dioxus：pokemon / item / map / user / …）。
///
/// 筛选的启用与 operator 跟 Dioxus 一样：字段要先打开开关才能输入，也只有
/// 打开且非空的字段参与「应用筛选」；「重置筛选」清空值并把开关全部关掉。
pub fn dx_table_page(
    st: &AppState,
    spec: EntitySpec,
    ls: &ListState,
    key: &str,
    shape: DxTableShape<'_>,
    create: CreateAction,
) -> VNode {
    let load_state = ls.loaded.get();
    let busy = st.busy.get() || ls.busy.get();
    let filtered = ls.filtered.get();
    let total = ls.total.get();
    let loaded_count = ls.loaded_count.get();
    let has_more = matches!(load_state, Some(Ok(()))) && !filtered && loaded_count < total;
    let table_class = format!("admin-table admin-table--{}", shape.kind);

    // ---- 底部 dock ----
    let (create_title, on_create) = match create {
        Some((title, on_new)) => (title, Some(on_new)),
        None => ("", None),
    };
    let reload_state = st.clone();
    let reload_ls = ls.clone();
    let toggle_ls = ls.clone();
    let dock = list_bottom_dock(DockProps {
        total_count: total,
        loaded_count,
        is_filtered: filtered,
        disabled: busy,
        show_create: on_create.is_some(),
        create_title,
        create_disabled: false,
        on_create,
        reload_disabled: false,
        on_reload: Rc::new(move || reload(&reload_state, spec, &reload_ls)),
        show_filter: true,
        on_filter_toggle: Rc::new(move || {
            toggle_ls
                .filter_open
                .inner()
                .set(!toggle_ls.filter_open.get());
            crate::request_remount();
        }),
    });

    // ---- 折叠筛选面板（默认收起）----
    let apply: Rc<dyn Fn()> = {
        let apply_spec = spec;
        let apply_state = st.clone();
        let apply_ls = ls.clone();
        Rc::new(move || {
            // Dioxus：应用筛选后面板收起。
            apply_ls.filter_open.inner().set(false);
            apply_list_filters_pub(apply_spec, &apply_state, &apply_ls);
        })
    };
    let reset: Rc<dyn Fn()> = {
        let reset_spec = spec;
        let reset_state = st.clone();
        let reset_ls = ls.clone();
        Rc::new(move || reset_list_filters_pub(reset_spec, &reset_state, &reset_ls))
    };
    let close: Rc<dyn Fn()> = {
        let close_ls = ls.clone();
        Rc::new(move || {
            close_ls.filter_open.inner().set(false);
            crate::request_remount();
        })
    };
    let mut filter_fields: Vec<VNode> = vec![
        filter_field_row(
            ls,
            0,
            format!("dx-f-id-{key}"),
            spec.id_tag.to_string(),
            FilterKind::Id,
            "equal",
            busy,
        ),
        filter_field_row(
            ls,
            1,
            format!("dx-f-name-{key}"),
            spec.name_tag.to_string(),
            FilterKind::Text,
            spec.name_operator,
            busy,
        ),
    ];
    if let Some(f) = spec.a {
        filter_fields.push(filter_field_row(
            ls,
            2,
            format!("dx-f-a-{key}"),
            f.tag.to_string(),
            f.kind,
            f.operator,
            busy,
        ));
    }
    if let Some(f) = spec.b {
        filter_fields.push(filter_field_row(
            ls,
            3,
            format!("dx-f-b-{key}"),
            f.tag.to_string(),
            f.kind,
            f.operator,
            busy,
        ));
    }
    let filter_panel = filter_collapsible_panel(FilterPanelProps {
        fields: filter_fields,
        disabled: busy,
        visible: ls.filter_open.get(),
        on_close: close,
        on_apply: apply,
        on_reset: reset,
    });

    // ---- 表格 ----
    let mut head_cells: Vec<VNode> = Vec::new();
    for title in shape.columns.iter() {
        let title = (*title).to_string();
        head_cells.push(rsx! {
            th { "{title}" }
        });
    }
    let rows = (shape.rows)(st);
    let table = match &load_state {
        None => rsx! {
            div { class: "admin-table-loading",
                div { class: "admin-table-loading__spinner" }
            }
        },
        Some(Err(e)) => rsx! {
            p { class: "empty-hint", {format!("加载失败：{e}")} }
        },
        Some(Ok(())) if rows.is_empty() => {
            let hint = shape
                .empty_hint
                .map(str::to_string)
                .unwrap_or_else(|| format!("暂无{}数据。", spec.title));
            rsx! {
                p { class: "empty-hint", "{hint}" }
            }
        }
        Some(Ok(())) => rsx! {
            table { class: table_class.as_str(),
                thead {
                    tr { ..head_cells }
                }
                tbody { ..rows }
            }
        },
    };

    // ---- 加载更多触发器（Dioxus 的 bind_auto_load 读 data-can-load / data-loading）----
    let loading_flag = if ls.busy.get() { "1" } else { "0" };
    let can_load_flag = if has_more { "1" } else { "0" };
    let more_node = if has_more {
        let more_spec = spec;
        let more_ls = ls.clone();
        let more_state = st.clone();
        rsx! {
            div { class: "admin-load-more-indicator",
                div { class: "admin-table-loading__spinner" }
                button {
                    id: format!("{key}-load-more-trigger").as_str(),
                    class: "admin-load-more-trigger",
                    "data-can-load": can_load_flag,
                    "data-loading": loading_flag,
                    onclick: move |_: tairitsu_vdom::MouseEvent| {
                        if !more_ls.busy.get() {
                            load_more_list_pub(&more_state, more_spec, &more_ls);
                        }
                    },
                    "load-more"
                }
            }
        }
    } else {
        VNode::empty()
    };

    let scroll_id = format!("{key}-table-scroll");
    let title = spec.title;
    rsx! {
        section { class: "admin-page admin-data-page",
            div { class: "admin-page-header",
                div {
                    h2 { "{title}" }
                }
            }
            {dock}
            {filter_panel}
            div { class: "admin-card data-table-card", id: scroll_id.as_str(),
                {table}
                {more_node}
            }
        }
    }
}
