//! 七张数据列表页共用的页面壳：hikari `AdminTablePage`。
//!
//! 七张列表页（宠物 / 物品 / 地图 / 用户 / 进化 / 技能 / 效果）只有「表格列」
//! 与「每行能做什么」不同，其余全在这里：
//!
//! ```text
//! AdminTablePage
//!   ├─ 页头     标题 + 已加载条数，右侧「刷新」「新增」
//!   ├─ 筛选栏   hikari Input × 2~4 + 筛选 / 重置
//!   ├─ 表格     hikari Table（文本单元格 + 「管理」列）
//!   └─ 加载态 / 失败态 / 空态   hikari Spinner / Alert / EmptyState
//! ```
//!
//! 行操作走表格的「管理」列：hikari 的 Rust 表格只承载文本单元格，每行
//! 末尾的 ⋯ 触发钮发出「哪一行要管理」（`on_manage`），菜单本身由宿主渲染
//! ——见 [`row_menu_overlay`]，内容是各表在 `pages.rs` 里给出的 [`HkAction`]。

use std::rc::Rc;

use hikari_components::prelude::MdiIcon;
use hikari_components::{
    AdminTablePage, AdminTablePageProps, Button, ButtonProps, ButtonSize, ButtonVariant, Input,
    InputAlign, InputProps, InputSize, TableColumn, TableManageMode, TableRow,
};
use tairitsu_macros::rsx;
use tairitsu_vdom::{EventHandler, VNode, VText};

use crate::app_state::AppState;
use crate::hk::{self, HkAction};
use crate::pages::{
    apply_list_filters_pub, load_more_list_pub, reload_list_pub, reset_list_filters_pub,
};
use crate::state::{EntitySpec, ListState, RowMenu};

/// 表格规格里的三个闭包槽（列头 / 行主键 / 单元格 / 行操作）。
type CellsFn<'a> = Box<dyn Fn(&serde_json::Value) -> Vec<String> + 'a>;
type RowActionsFn<'a> = Box<dyn Fn(&AppState, &str) -> Vec<HkAction> + 'a>;
type RowsFn<'a> = Box<dyn Fn(&AppState) -> Vec<VNode> + 'a>;
/// Dioxus 表格的「新增」按钮：(文案, 点击回调)。
type CreateAction = Option<(&'static str, Rc<dyn Fn()>)>;

/// 清空并重新拉取一张列表（「刷新」与错误态的重试共用）。
fn reload(st: &AppState, spec: EntitySpec, ls: &ListState) {
    ls.loaded.inner().set(None);
    ls.rows.inner().set(Vec::new());
    crate::request_remount();
    reload_list_pub(st, spec, ls);
}

/// 一张列表页的可变部分。
pub struct TableShape<'a> {
    /// 表头文案（不含操作列——操作走表格的「管理」列）。
    pub columns: &'static [&'static str],
    /// 行主键：表格的行身份，也是 `on_manage` 回传的键。
    pub key: Box<dyn Fn(&serde_json::Value) -> String + 'a>,
    /// 一行的文本单元格。
    pub cells: CellsFn<'a>,
    /// 一行可做的操作，按行主键给出。
    pub actions: RowActionsFn<'a>,
}

/// 筛选输入框。输入只写状态、不请求重挂（重挂会打断输入）；回车或点
/// 「筛选」时才由那边的动作触发重挂。
fn filter_input(
    ls: &ListState,
    id: String,
    placeholder: String,
    value: String,
    set: fn(&ListState, String),
    on_enter: Rc<dyn Fn()>,
) -> VNode {
    let ls_input = ls.clone();
    let enter = on_enter;
    let selector = format!("#{id}");
    Input(InputProps {
        id: Some(id),
        model_value: value,
        placeholder: Some(placeholder),
        size: InputSize::Small,
        align: InputAlign::Start,
        oninput: Some(EventHandler::new(move |_inserted: String| {
            // 镜像回传的只是本次插入的片段，整值由宿主读 DOM（见 hk::dom_value）。
            if let Some(text) = hk::dom_value(&selector) {
                set(&ls_input, text);
            }
        })),
        submit_on_enter: Some(EventHandler::new(move |_event: ()| enter())),
        ..Default::default()
    })
}

/// 「管理」列的 ⋯ 被按下：量一下触发钮的位置，记下是哪一行，重挂后由
/// [`row_menu_overlay`] 把菜单贴着它画出来。
fn open_row_menu(st: &AppState, keys: Vec<String>, row_key: String) {
    let index = keys.iter().position(|key| *key == row_key);
    let anchor = index.and_then(|index| {
        hk::measure(&format!(
            ".adm-list-page table tbody tr:nth-child({}) .hk-table-manage-cell button",
            index + 1
        ))
    });
    match anchor {
        Some(anchor) => st.row_menu.inner().set(Some(RowMenu {
            key: row_key,
            anchor,
        })),
        None => st.row_menu.inner().set(None),
    }
    crate::request_remount();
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

/// 渲染一张数据列表页。
///
/// `key` 是页面键（"pk" / "it" / …），只用于筛选项的元素 id；`create_title`
/// 是「新增」按钮的文案（对齐 Dioxus `create_title`，验收脚本按它找按钮：
/// 「新增宠物」「新增道具」「新增地图」）。
pub fn entity_list_page(
    st: &AppState,
    spec: EntitySpec,
    ls: &ListState,
    key: &str,
    shape: &TableShape<'_>,
    create_title: &'static str,
    on_new: Option<Rc<dyn Fn()>>,
) -> VNode {
    let load_state = ls.loaded.get();
    let busy = ls.busy.get();
    let filtered = ls.filtered.get();
    let err = ls.err.get();
    let rows = ls.rows.get();
    let total = ls.total.get();
    let loaded_count = ls.loaded_count.get();
    // 加载中与失败时不给「加载更多」：计数是上一轮的，对不上屏上的内容。
    let has_more = matches!(load_state, Some(Ok(()))) && !filtered && loaded_count < total;
    let count_text = match &load_state {
        None => "加载中…".to_string(),
        Some(Err(_)) => "加载失败".to_string(),
        Some(Ok(())) if filtered => format!("筛选结果 {loaded_count} 条"),
        Some(Ok(())) => format!("已加载 {loaded_count} / {total} 条"),
    };

    let (loading, error) = match &load_state {
        None => (true, None),
        Some(Err(e)) => (false, Some(format!("加载失败：{e}"))),
        Some(Ok(())) => (false, None),
    };
    // 筛选失败时行还在屏上：一条横幅，不撤走用户已经拿到的数据。
    let stale_error = match (&load_state, &err) {
        (Some(Ok(())), Some(e)) => Some(format!("筛选失败：{e}")),
        _ => None,
    };

    // ---- 表格 ----
    let keys: Vec<String> = rows.iter().map(|item| (shape.key)(item)).collect();
    let table_rows: Vec<TableRow> = rows
        .iter()
        .map(|item| TableRow {
            key: Some((shape.key)(item)),
            cells: (shape.cells)(item),
            manage: TableManageMode::On,
        })
        .collect();
    let columns: Vec<TableColumn> = shape
        .columns
        .iter()
        .enumerate()
        .map(|(index, title)| TableColumn {
            key: format!("c{index}"),
            title: title.to_string(),
            width: None,
            sortable: false,
            align: None,
            copyable: false,
        })
        .collect();

    // ---- 页头右侧：刷新 + 新增 ----
    let refresh_state = st.clone();
    let refresh_ls = ls.clone();
    let mut header_actions: Vec<VNode> = vec![hk::button(
        "刷新",
        ButtonVariant::Secondary,
        ButtonSize::Sm,
        busy,
        move || reload(&refresh_state, spec, &refresh_ls),
    )];
    if let Some(on_new) = on_new {
        // Dioxus 的 ListBottomDock 把「新增」画成带提示文案的图标按钮；这里
        // 保留 hikari 按钮的外观，无障碍名对齐 create_title。
        let create_props = ButtonProps {
            variant: ButtonVariant::Primary,
            size: ButtonSize::Sm,
            disabled: busy,
            aria_label: Some(create_title.to_string()),
            attrs: vec![("title".to_string(), create_title.to_string())],
            children: VNode::Text(VText::new("新增")),
            onclick: Some(EventHandler::new(
                move |_event: tairitsu_vdom::MouseEvent| on_new(),
            )),
            ..Default::default()
        };
        header_actions.push(Button(create_props));
    }

    // ---- 筛选栏 ----
    let apply: Rc<dyn Fn()> = {
        let apply_spec = spec;
        let apply_state = st.clone();
        let apply_ls = ls.clone();
        Rc::new(move || apply_list_filters_pub(apply_spec, &apply_state, &apply_ls))
    };
    let filter_ls = ls.clone();
    let filter_a = match spec.a {
        Some(f) => filter_input(
            ls,
            format!("adm-f-a-{key}"),
            f.placeholder.to_string(),
            ls.f_a.get(),
            |ls, v| ls.f_a.inner().set(v),
            apply.clone(),
        ),
        None => VNode::empty(),
    };
    let filter_b = match spec.b {
        Some(f) => filter_input(
            ls,
            format!("adm-f-b-{key}"),
            f.placeholder.to_string(),
            ls.f_b.get(),
            |ls, v| ls.f_b.inner().set(v),
            apply.clone(),
        ),
        None => VNode::empty(),
    };
    let mut inputs: Vec<VNode> = vec![
        filter_input(
            ls,
            format!("adm-f-id-{key}"),
            format!("{}（精确）", spec.id_tag),
            ls.f_id.get(),
            |ls, v| ls.f_id.inner().set(v),
            apply.clone(),
        ),
        filter_input(
            ls,
            format!("adm-f-name-{key}"),
            spec.name_placeholder.to_string(),
            ls.f_name.get(),
            |ls, v| ls.f_name.inner().set(v),
            apply.clone(),
        ),
    ];
    inputs.extend([filter_a, filter_b]);
    let reset_spec = spec;
    let reset_state = st.clone();
    let apply_button = hk::button(
        "筛选",
        ButtonVariant::Primary,
        ButtonSize::Sm,
        busy,
        move || apply(),
    );
    let reset_button = hk::button(
        "重置",
        ButtonVariant::Secondary,
        ButtonSize::Sm,
        busy,
        move || reset_list_filters_pub(reset_spec, &reset_state, &filter_ls),
    );
    inputs.extend([apply_button, reset_button]);
    let filter = rsx! {
        div { class: "adm-filter", ..inputs }
    };

    // ---- 行操作菜单的入口 ----
    let menu_state = st.clone();
    let menu_keys = keys.clone();
    let on_manage = EventHandler::new(move |row_key: String| {
        open_row_menu(&menu_state, menu_keys.clone(), row_key);
    });

    let page = AdminTablePage(AdminTablePageProps {
        title: spec.title.to_string(),
        subtitle: Some(count_text),
        loading,
        error,
        stale_error,
        rows: table_rows,
        columns,
        manageable: true,
        actions: Some(rsx! {
            div { class: "hk-button-row", ..header_actions }
        }),
        filter: Some(filter),
        empty_title: format!("暂无{}数据", spec.title),
        on_manage: Some(on_manage),
        ..Default::default()
    });

    let more = if has_more {
        let label = format!("加载更多（已加载 {loaded_count}/{total}）");
        let more_spec = spec;
        let more_ls = ls.clone();
        let more_state = st.clone();
        rsx! {
            div { class: "adm-load-more",
                {hk::button(
                    label.as_str(),
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    busy,
                    move || load_more_list_pub(&more_state, more_spec, &more_ls),
                )}
            }
        }
    } else {
        VNode::empty()
    };

    rsx! {
        div { class: "adm-list-page", ..vec![page, more] }
    }
}

// ---------------------------------------------------------------------------
// Dioxus 版的数据页（`pages/*_data.rs` 的表格 + 筛选 + 加载更多）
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

/// Dioxus 版的筛选行：`div.admin-field > label + input.admin-input`。输入只
/// 写状态、不请求重挂（重挂会打断输入）。
fn dx_filter_input(
    ls: &ListState,
    id: String,
    label: String,
    placeholder: String,
    value: String,
    input_type: &'static str,
    set: fn(&ListState, String),
) -> VNode {
    let ls_input = ls.clone();
    rsx! {
        div { class: "filter-field",
            label { class: "admin-field__label", "{label}" }
            input {
                class: "admin-input",
                id: id.as_str(),
                "type": input_type,
                placeholder: placeholder.as_str(),
                value: value.as_str(),
                oninput: move |event: tairitsu_vdom::InputEvent| set(&ls_input, event.value.clone()),
            }
        }
    }
}

/// Dioxus 版式的一张数据列表页（`section.admin-page.admin-data-page`）：页头
/// （标题 + 「新增」图标按钮）、筛选卡片、`table.admin-table`、加载更多。
///
/// 给用户 / 进化 / 技能三张表用：它们的行是可点击的（hikari 的表格行没有
/// 点击事件），行内还可能自带操作按钮。`key` 是页面键（筛选项 id、滚动
/// 容器 id 用）。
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

    // ---- 筛选卡片 ----
    let apply: Rc<dyn Fn()> = {
        let apply_spec = spec;
        let apply_state = st.clone();
        let apply_ls = ls.clone();
        Rc::new(move || apply_list_filters_pub(apply_spec, &apply_state, &apply_ls))
    };
    let mut filter_fields: Vec<VNode> = vec![
        dx_filter_input(
            ls,
            format!("dx-f-id-{key}"),
            spec.id_tag.to_string(),
            String::new(),
            ls.f_id.get(),
            "text",
            |ls, v| ls.f_id.inner().set(v),
        ),
        dx_filter_input(
            ls,
            format!("dx-f-name-{key}"),
            spec.name_tag.to_string(),
            String::new(),
            ls.f_name.get(),
            "text",
            |ls, v| ls.f_name.inner().set(v),
        ),
    ];
    if let Some(f) = spec.a {
        filter_fields.push(dx_filter_input(
            ls,
            format!("dx-f-a-{key}"),
            f.tag.to_string(),
            String::new(),
            ls.f_a.get(),
            "text",
            |ls, v| ls.f_a.inner().set(v),
        ));
    }
    if let Some(f) = spec.b {
        filter_fields.push(dx_filter_input(
            ls,
            format!("dx-f-b-{key}"),
            f.tag.to_string(),
            String::new(),
            ls.f_b.get(),
            "number",
            |ls, v| ls.f_b.inner().set(v),
        ));
    }
    let reset_spec = spec;
    let reset_state = st.clone();
    let reset_ls = ls.clone();
    let filter_panel = rsx! {
        div { class: "admin-card filter-panel",
            div { class: "card-header",
                h3 { "筛选" }
                div { class: "admin-actions",
                    {crate::dx::btn("应用筛选", "admin-btn--primary", busy, None, move || apply())}
                    {crate::dx::btn("重置筛选", "", busy, None, move || {
                        reset_list_filters_pub(reset_spec, &reset_state, &reset_ls)
                    })}
                }
            }
            div { class: "filter-grid", ..filter_fields }
        }
    };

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
    let mut header_actions: Vec<VNode> = Vec::new();
    if let Some((label, on_new)) = create {
        let new_state = st.clone();
        header_actions.push(crate::dx::icon_button(
            MdiIcon::Plus,
            label,
            busy,
            crate::dx::IconBtnSize::Default,
            None,
            move || {
                let _ = &new_state;
                on_new()
            },
        ));
    }
    let title = spec.title;
    rsx! {
        section { class: "admin-page admin-data-page",
            div { class: "admin-page-header",
                div {
                    h2 { "{title}" }
                }
                if !header_actions.is_empty() {
                    div { class: "admin-actions", ..header_actions }
                }
            }
            {filter_panel}
            div { class: "admin-card data-table-card", id: scroll_id.as_str(),
                {table}
                {more_node}
            }
        }
    }
}
