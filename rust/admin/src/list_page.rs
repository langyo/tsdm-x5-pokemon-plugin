//! 六张数据列表页共用的页面壳（宠物 / 物品 / 地图 / 用户 / 进化 / 技能）。
//! 只有「表格列」与「每行能做什么」不同，其余全在这里：
//!
//! ```text
//! hikari AdminTablePage（页头：标题 + 计数；三态：加载 / 出错 / 空）
//!   ├─ 筛选      默认收起，页头的漏斗开关展开；每个字段一行 FilterFieldRow
//!   └─ 表格卡片 div#{key}-table-scroll > .adm-list-card__scroll（滚动区）
//!          loading | empty-hint | table.admin-table.admin-table--{kind}；has_more 时加载更多
//! ```
//!
//! 页头动作按 hikari 的 page-chrome 语法登记给壳的页头（`shell::PageActions`）：
//! 新建是右上角的加号、排在刷新左边，筛选的开关夹在两者之间——页面正文里
//! 不再放动作按钮。
//!
//! 行是调用方给的 VNode（`DxTableShape::rows`）：hikari 的表格行没有点击
//! 事件，Dioxus 的行可点击、行内还可能自带操作按钮。
//!
//! 筛选的值 / 启用 / operator 都在 `ListState`；输入只写状态、不请求重挂
//! （重挂会打断输入），「应用筛选」/「重置筛选」才由那边的动作触发。

use std::rc::Rc;

use tairitsu_macros::rsx;
use tairitsu_vdom::{EventHandler, VNode};

use crate::app_state::AppState;
use crate::hk::{self, ChromeAction, HkAction};
use crate::lucide::LucideIcon;
use crate::pages::{
    apply_list_filters_pub, load_more_list_pub, reload_list_pub, reset_list_filters_pub,
};
use crate::shell::{chrome_action_size, PageActionSlot, PageActions, PageView};
use crate::state::{EntitySpec, FilterKind, ListState};
use hikari_components::{
    AdminTablePageProps, ButtonSize, ButtonVariant, LoadMore, LoadMoreProps, LoadMoreState,
};

/// Dioxus 表格的「新增」按钮：(文案, 点击回调)。文案是页头那个加号按钮的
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

// ---------------------------------------------------------------------------
// 筛选字段（pages/shared.rs 的 FilterFieldRow）
// ---------------------------------------------------------------------------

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
    // operator 选项：hikari Select 的 native 分支自己画 <option>、自己标 selected。
    let operator_pairs: Vec<(String, String)> = operator_options(kind)
        .iter()
        .map(|(key, text)| ((*key).to_string(), (*text).to_string()))
        .collect();
    let input_type = if kind == FilterKind::Number {
        "number"
    } else {
        "text"
    };
    let switch_ls = ls.clone();
    let operator_ls = ls.clone();
    let value_ls = ls.clone();
    let switch_label = label.clone();
    rsx! {
        div { class: "filter-field",
            // 第一行：标题（左）和开关（右）
            div { class: "filter-field-header",
                span { class: "field-label", "{label}" }
                {hikari_components::Switch(hikari_components::SwitchProps {
                    checked: enabled,
                    disabled,
                    size: hikari_components::SwitchSize::Sm,
                    aria_label: Some(switch_label),
                    on_change: Some(EventHandler::new(move |next: bool| {
                        switch_ls.set_filter_enabled(slot, next);
                        crate::request_remount();
                    })),
                    ..Default::default()
                })}
            }
            // 第二行：operator 下拉 + 值输入
            div { class: "filter-control-row filter-control-row--inline",
                {hk::bare_select(
                    current.as_str(),
                    &operator_pairs,
                    "admin-input admin-input--operator admin-input--compact",
                    Vec::new(),
                    control_disabled,
                    move |picked: String| {
                        operator_ls.set_filter_operator(slot, Some(picked));
                        crate::request_remount();
                    },
                )}
                {hk::bare_input(
                    value.as_str(),
                    input_type,
                    "admin-input",
                    hk::FieldOpts {
                        attrs: vec![("id".to_string(), id.clone())],
                        disabled: control_disabled,
                        ..Default::default()
                    },
                    move |text: String| set_slot_value(&value_ls, slot, text),
                )}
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

/// 一张数据列表页：hikari `AdminTablePage`（页头 + 三态）、页头登记的三个
/// 动作（新建 · 筛选 · 刷新）、默认收起的筛选面板、`table.admin-table`、加载
/// 更多。`key` 是页面键（滚动容器的元素 id 与筛选项的 id 用，对齐 Dioxus：
/// pokemon / item / map / user / …）。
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
) -> PageView {
    let load_state = ls.loaded.get();
    let busy = st.busy.get() || ls.busy.get();
    let filtered = ls.filtered.get();
    let total = ls.total.get();
    let loaded_count = ls.loaded_count.get();
    let has_more = matches!(load_state, Some(Ok(()))) && !filtered && loaded_count < total;
    let table_class = format!("admin-table admin-table--{}", shape.kind);
    let chrome = chrome_action_size(st.shell.viewport_width.get());

    // ---- 页头动作（按用途登记，壳排次序）：新建 · 筛选 · 刷新 ----
    let mut actions = PageActions::default();
    if let Some((title, on_new)) = create {
        actions.add(
            PageActionSlot::Create,
            ChromeAction::new(LucideIcon::Plus, title, chrome)
                .disabled(busy)
                .render(move || on_new()),
        );
    }
    {
        let toggle_ls = ls.clone();
        let open = ls.filter_open.get();
        // 筛选生效中时按钮角上带一枚状态点（hikari 的筛选开关也是这么报的）。
        let action = ChromeAction::new(
            LucideIcon::Filter,
            if open { "收起筛选" } else { "展开筛选" },
            chrome,
        )
        .disabled(busy)
        .expanded(open);
        let action = if filtered {
            action.dot("筛选生效中")
        } else {
            action
        };
        actions.add(
            PageActionSlot::Filter,
            action.render(move || {
                toggle_ls
                    .filter_open
                    .inner()
                    .set(!toggle_ls.filter_open.get());
                crate::request_remount();
            }),
        );
    }
    {
        let reload_state = st.clone();
        let reload_ls = ls.clone();
        actions.add(
            PageActionSlot::Refresh,
            ChromeAction::new(LucideIcon::RotateCcw, "刷新", chrome)
                .disabled(busy)
                .render(move || reload(&reload_state, spec, &reload_ls)),
        );
    }

    // ---- 筛选面板：展开时一行字段 + 应用 / 重置 ----
    let apply: Rc<dyn Fn()> = {
        let apply_spec = spec;
        let apply_state = st.clone();
        let apply_ls = ls.clone();
        Rc::new(move || apply_list_filters_pub(apply_spec, &apply_state, &apply_ls))
    };
    let reset: Rc<dyn Fn()> = {
        let reset_spec = spec;
        let reset_state = st.clone();
        let reset_ls = ls.clone();
        Rc::new(move || reset_list_filters_pub(reset_spec, &reset_state, &reset_ls))
    };
    let filter_open = ls.filter_open.get();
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
    let apply_clone = Rc::clone(&apply);
    let reset_clone = Rc::clone(&reset);
    // 面板只在展开时进 filter 槽：开关在页头，收起时这里什么都不画。
    let filter_el: VNode = if filter_open {
        rsx! {
            div { class: "adm-list-filter",
                div { class: "adm-list-filter__fields", ..filter_fields }
                div { class: "adm-list-filter__actions",
                    {hk::button("应用筛选", ButtonVariant::Primary, ButtonSize::Sm, busy, move || apply_clone())}
                    {hk::button("重置筛选", ButtonVariant::Ghost, ButtonSize::Sm, busy, move || reset_clone())}
                }
            }
        }
    } else {
        VNode::empty()
    };

    // ---- 表格 + 加载更多（body 槽）：行由调用方给 ----
    let mut head_cells: Vec<VNode> = Vec::new();
    for title in shape.columns.iter() {
        let title = (*title).to_string();
        head_cells.push(rsx! {
            th { "{title}" }
        });
    }
    let rows = (shape.rows)(st);
    let rows_empty = rows.is_empty();
    let table_inner: VNode = match &load_state {
        None => rsx! {
            div { class: "admin-table-loading",
                div { class: "admin-table-loading__spinner" }
            }
        },
        Some(Err(e)) => rsx! {
            p { class: "empty-hint", {format!("加载失败：{e}")} }
        },
        Some(Ok(())) if rows_empty => {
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

    // ---- 加载更多：hikari LoadMore（ghost 按钮 / 自带 spinner / 到底提示）----
    // 旧的 data-can-load / data-loading 哨兵无人读取（引用的 bind_auto_load 早已
    // 不存在），一并退场。
    let more_node: VNode = if has_more {
        let more_spec = spec;
        let more_ls = ls.clone();
        let more_state = st.clone();
        let state = if ls.busy.get() {
            LoadMoreState::Loading
        } else {
            LoadMoreState::Idle
        };
        LoadMore(LoadMoreProps {
            state,
            shown: Some(loaded_count.min(u32::MAX as u64) as u32),
            total: Some(total.min(u32::MAX as u64) as u32),
            on_load_more: Some(EventHandler::new(move |_: ()| {
                if !more_ls.busy.get() {
                    load_more_list_pub(&more_state, more_spec, &more_ls);
                }
            })),
        })
    } else {
        VNode::empty()
    };

    let scroll_id = format!("{key}-table-scroll");
    let body_el: VNode = hk::card(
        rsx! {
            // 表格卡片的滚动视口（轨道由宿主 chrome 挂在带 id 的那层末尾）。
            // 窄视口下表格比卡片宽：横轴也走覆盖式滚动条，轨道只在真溢出时画。
            div { class: "adm-list-card__scroll", "data-hk-scroll-viewport": "true", "data-hk-scroll-axis": "both", ..vec![table_inner, more_node] }
        },
        Some(scroll_id.as_str()),
    );

    let title = spec.title.to_string();
    let subtitle = if filtered {
        format!("共 {total} 条 · 已加载 {loaded_count} · 筛选结果")
    } else {
        format!("共 {total} 条 · 已加载 {loaded_count}")
    };
    let error = match &load_state {
        Some(Err(e)) => Some(format!("加载失败：{e}")),
        _ => None,
    };
    // AdminTablePage 自带 loading / error / empty 三态；行非空时才走 body 槽。
    let (loading, use_body, empty_title) = match &load_state {
        None => (true, false, String::new()),
        Some(Err(_)) => (false, false, String::new()),
        Some(Ok(())) if rows_empty => (
            false,
            false,
            shape
                .empty_hint
                .map(str::to_string)
                .unwrap_or_else(|| format!("暂无{}数据。", spec.title)),
        ),
        Some(Ok(())) => (false, true, String::new()),
    };
    let page = hk::admin_table_page(AdminTablePageProps {
        title,
        subtitle: Some(subtitle),
        loading,
        error,
        // AdminTablePage 只在 row_count > 0 时才进 Body 分支渲染 body 槽；
        // 真正的行由 body 里的表格画，这里放一个不会被画出来的占位。
        rows: if use_body {
            vec![hikari_components::TableRow::new(vec![""]).key("body")]
        } else {
            Vec::new()
        },
        columns: Vec::new(),
        empty_title,
        filter: Some(filter_el),
        body: if use_body { Some(body_el) } else { None },
        ..Default::default()
    });
    PageView::with_actions(page, actions)
}
