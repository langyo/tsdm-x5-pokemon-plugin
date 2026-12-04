//! Dioxus 后台（`rust/admin`）标记的复刻件。
//!
//! 浏览器回归（`scripts/browser/admin-actions.cjs` / `admin-effects.cjs`）
//! 按 Dioxus 版的类名、testid、aria 标签与按钮文案定位元素，所以这些片段
//! 的 DOM 与 Dioxus 版逐字对齐（`pages/shared.rs` 的 `ActionModal`、
//! `components/icon_button.rs`、`components/form_fields.rs`、
//! `components/toast.rs`、`components/two_step_wizard.rs`、
//! `components/search_box.rs`）。壳与列表页仍是 hikari 标准件；只有这些
//! 「验收脚本会摸到」的片段按 Dioxus 的形状写，样式来自 Dioxus 版的
//! `admin.css`（`styles/main.scss` 末尾移植）。

use std::rc::Rc;

use hikari_components::prelude::{Icon, IconProps, MdiIcon};
use tairitsu_macros::rsx;
use tairitsu_vdom::VNode;

use crate::state::{AdminToast, ToastKind};

// ---------------------------------------------------------------------------
// 基础控件
// ---------------------------------------------------------------------------

/// hikari `Icon`，按 Dioxus 的尺寸与类名挂上（图标本身是 hikari 的）。
pub fn icon(icon: MdiIcon, size: u32, class: &str) -> VNode {
    Icon(IconProps {
        icon,
        size,
        class: class.to_string(),
        ..Default::default()
    })
}

/// `button.admin-btn`（可带 `admin-btn--primary` / `--danger` / `--small`
/// 等附加类与 testid）。
pub fn btn(
    label: &str,
    extra_class: &str,
    disabled: bool,
    testid: Option<&str>,
    run: impl Fn() + 'static,
) -> VNode {
    let mut class = String::from("admin-btn");
    if !extra_class.is_empty() {
        class.push(' ');
        class.push_str(extra_class);
    }
    let label = label.to_string();
    let testid = testid.map(str::to_string);
    rsx! {
        button {
            "type": "button",
            class: class,
            "data-testid": testid,
            disabled: disabled,
            onclick: move |_: tairitsu_vdom::MouseEvent| run(),
            "{label}"
        }
    }
}

/// Dioxus `IconButton` 的三档尺寸。
#[derive(Clone, Copy, PartialEq)]
pub enum IconBtnSize {
    Default,
    Small,
    ExtraSmall,
}

/// Dioxus `IconButton`：`title` 与 `aria-label` 都是提示文案，验收脚本按
/// 这个无障碍名找按钮（「新增地图」「给予物品」「保存配置」……）。
pub fn icon_button(
    icon: MdiIcon,
    tooltip: &str,
    disabled: bool,
    size: IconBtnSize,
    extra_class: Option<&str>,
    run: impl Fn() + 'static,
) -> VNode {
    let mut class = String::from(
        "admin-btn admin-config-bottom-bar__icon-btn admin-filter-action-btn admin-icon-button",
    );
    match size {
        IconBtnSize::Small => class.push_str(" admin-icon-button--small"),
        IconBtnSize::ExtraSmall => class.push_str(" admin-icon-button--xs"),
        IconBtnSize::Default => {}
    }
    if let Some(extra) = extra_class.filter(|extra| !extra.trim().is_empty()) {
        class.push(' ');
        class.push_str(extra.trim());
    }
    let tooltip = tooltip.to_string();
    rsx! {
        button {
            class: class,
            title: tooltip.as_str(),
            "aria-label": tooltip.as_str(),
            disabled: disabled,
            onclick: move |_: tairitsu_vdom::MouseEvent| run(),
            {Icon(IconProps {
                icon,
                size: 16,
                class: "admin-icon admin-config-bottom-bar__icon".to_string(),
                ..Default::default()
            })}
        }
    }
}

/// 复选框（Dioxus 原生 `input[type=checkbox]`），受控。
pub fn checkbox(
    checked: bool,
    disabled: bool,
    testid: Option<&str>,
    on_change: impl Fn(bool) + 'static,
) -> VNode {
    let testid = testid.map(str::to_string);
    rsx! {
        input {
            "type": "checkbox",
            "data-testid": testid,
            checked: checked,
            disabled: disabled,
            onchange: move |_event: tairitsu_vdom::ChangeEvent| on_change(!checked),
        }
    }
}

// ---------------------------------------------------------------------------
// 表单字段（components/form_fields.rs）
// ---------------------------------------------------------------------------

/// `FieldWrapper`：`div.admin-field > label.admin-field__label + body + help`。
pub fn field(label: &str, help: Option<&str>, control: VNode) -> VNode {
    let label = label.to_string();
    let help_text = help.filter(|h| !h.is_empty()).map(str::to_string);
    rsx! {
        div { class: "admin-field",
            label { class: "admin-field__label", "{label}" }
            div { class: "admin-field__body", ..vec![control] }
            if let Some(text) = help_text {
                p { class: "admin-field__help", "{text}" }
            }
        }
    }
}

/// `TextField`。
pub fn text_input(
    label: &str,
    value: &str,
    placeholder: &str,
    disabled: bool,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    let value = value.to_string();
    let placeholder = placeholder.to_string();
    let control = rsx! {
        input {
            class: "admin-input",
            "type": "text",
            value: value.as_str(),
            placeholder: placeholder.as_str(),
            disabled: disabled,
            oninput: move |event: tairitsu_vdom::InputEvent| on_change(event.value.clone()),
        }
    };
    field(label, None, control)
}

/// 带提示的多行字段（`TextAreaField`）。
pub fn textarea_input(
    label: &str,
    value: &str,
    placeholder: &str,
    rows: u32,
    help: Option<&str>,
    disabled: bool,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    let value = value.to_string();
    let placeholder = placeholder.to_string();
    let control = rsx! {
        textarea {
            class: "admin-textarea",
            rows: "{rows}",
            value: value.as_str(),
            placeholder: placeholder.as_str(),
            disabled: disabled,
            oninput: move |event: tairitsu_vdom::InputEvent| on_change(event.value.clone()),
        }
    };
    field(label, help, control)
}

/// `UnsignedNumberField`：解析失败（清空、输入中）不写回，与 Dioxus 一致。
// 参数与 Dioxus 组件的 props 逐项对应，不合并。
#[allow(clippy::too_many_arguments)]
pub fn number_input(
    label: &str,
    value: u64,
    min: Option<u64>,
    max: Option<u64>,
    step: Option<u64>,
    help: Option<&str>,
    disabled: bool,
    on_change: impl Fn(u64) + 'static,
) -> VNode {
    let min_attr = min.map(|v| v.to_string()).unwrap_or_default();
    let max_attr = max.map(|v| v.to_string()).unwrap_or_default();
    let step_attr = step
        .map(|v| v.to_string())
        .unwrap_or_else(|| "1".to_string());
    let value_text = value.to_string();
    let control = rsx! {
        input {
            class: "admin-input",
            "type": "number",
            value: value_text.as_str(),
            min: min_attr.as_str(),
            max: max_attr.as_str(),
            step: step_attr.as_str(),
            disabled: disabled,
            oninput: move |event: tairitsu_vdom::InputEvent| {
                if let Ok(num) = event.value.trim().parse::<u64>() {
                    on_change(num);
                }
            },
        }
    };
    field(label, help, control)
}

/// `SelectField`：原生 `select.admin-input`（`selectOption` 认它）。
pub fn select_input(
    label: &str,
    value: &str,
    options: &[(&str, &str)],
    help: Option<&str>,
    disabled: bool,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    let value = value.to_string();
    let mut option_nodes: Vec<VNode> = Vec::new();
    for (opt_value, opt_label) in options {
        let opt_value = (*opt_value).to_string();
        let opt_label = (*opt_label).to_string();
        let selected = opt_value == value;
        option_nodes.push(rsx! {
            option { value: opt_value.as_str(), selected: selected, "{opt_label}" }
        });
    }
    let control = rsx! {
        select {
            class: "admin-input",
            disabled: disabled,
            value: value.as_str(),
            onchange: move |event: tairitsu_vdom::ChangeEvent| on_change(event.value.clone()),
            ..option_nodes
        }
    };
    field(label, help, control)
}

/// 带固定 testid / id 的原生下拉（效果编辑器 `EffectChoice`）。
pub fn select_with_id(
    label: &str,
    value: &str,
    options: &[(&str, &str)],
    missing_hint: bool,
    disabled: bool,
    id: &'static str,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    let value = value.to_string();
    let missing = !options.iter().any(|(key, _)| *key == value);
    let mut option_nodes: Vec<VNode> = Vec::new();
    if missing && missing_hint {
        let text = format!("{value}（已有配置）");
        option_nodes.push(rsx! {
            option { value: value.as_str(), selected: true, "{text}" }
        });
    }
    for (opt_value, opt_label) in options {
        let opt_value = (*opt_value).to_string();
        let opt_label = (*opt_label).to_string();
        let selected = opt_value == value;
        option_nodes.push(rsx! {
            option { value: opt_value.as_str(), selected: selected, "{opt_label}" }
        });
    }
    let label_text = label.to_string();
    rsx! {
        div { class: "admin-field",
            label { class: "admin-field__label", "{label_text}" }
            select {
                class: "admin-input",
                id: id,
                "data-testid": id,
                disabled: disabled,
                value: value.as_str(),
                onchange: move |event: tairitsu_vdom::ChangeEvent| on_change(event.value.clone()),
                ..option_nodes
            }
        }
    }
}

/// `BoolField`（配置页）：`div.config-field` + `span.field-label` +
/// 可选 `span.field-hint` + `div.toggle-group`。与 Dioxus 的 markup 逐字相同——
/// 之前这里走的是 `admin-field`（另一套 AdminField 组件的形状），配置页从没用过它。
pub fn bool_input(
    label: &str,
    value: bool,
    true_label: &str,
    false_label: &str,
    hint: &str,
    disabled: bool,
    on_change: impl Fn(bool) + 'static,
) -> VNode {
    let label = label.to_string();
    let hint = hint.to_string();
    let true_class = if value {
        "toggle-btn is-active".to_string()
    } else {
        "toggle-btn".to_string()
    };
    let false_class = if value {
        "toggle-btn".to_string()
    } else {
        "toggle-btn is-active".to_string()
    };
    let true_label = true_label.to_string();
    let false_label = false_label.to_string();
    let on_change = Rc::new(on_change);
    let pick_true = on_change.clone();
    let pick_false = on_change.clone();
    let control = rsx! {
        div { class: "toggle-group",
            button {
                class: true_class.as_str(),
                "type": "button",
                disabled: disabled,
                onclick: move |_: tairitsu_vdom::MouseEvent| pick_true(true),
                "{true_label}"
            }
            button {
                class: false_class.as_str(),
                "type": "button",
                disabled: disabled,
                onclick: move |_: tairitsu_vdom::MouseEvent| pick_false(false),
                "{false_label}"
            }
        }
    };
    rsx! {
        div { class: "config-field",
            span { class: "field-label", "{label}" }
            if !hint.is_empty() {
                span { class: "field-hint", "{hint}" }
            }
            ..vec![control]
        }
    }
}

/// `FormSection`。
pub fn form_section(title: &str, children: Vec<VNode>) -> VNode {
    let title = title.to_string();
    rsx! {
        div { class: "admin-form-section",
            div { class: "admin-form-section__header",
                h4 { class: "admin-form-section__title", "{title}" }
            }
            div { class: "admin-form-section__content", ..children }
        }
    }
}

/// `Row`（12 列网格的一行）。
pub fn row(children: Vec<VNode>, gap: &str) -> VNode {
    let style = format!("gap: {gap};");
    rsx! {
        div { class: "admin-row", style: style.as_str(), ..children }
    }
}

/// `Col`。
pub fn col(span: u32, children: Vec<VNode>) -> VNode {
    let class = format!("admin-col admin-col--{span}");
    rsx! {
        div { class: class.as_str(), ..children }
    }
}

/// 两列各占一半的 `Row`。
pub fn row2(left: VNode, right: VNode) -> VNode {
    row(vec![col(6, vec![left]), col(6, vec![right])], "12px")
}

/// `div.admin-form-actions`：左（危险动作）/ 右（取消 + 主操作）。
pub fn form_actions(left: Vec<VNode>, right: Vec<VNode>) -> VNode {
    rsx! {
        div { class: "admin-form-actions",
            div { class: "admin-form-actions__left", ..left }
            div { class: "admin-form-actions__right", ..right }
        }
    }
}

// ---------------------------------------------------------------------------
// 弹窗（pages/shared.rs 的 ActionModal / ConfirmActionModal）
// ---------------------------------------------------------------------------

/// `ActionModal`：`.admin-action-modal` 里一块遮罩按钮（无障碍名「关闭弹窗」）
/// 与面板；面板头是 `h3` 标题 + 无障碍名「关闭」的 ✕。验收脚本按这三样
/// 数弹窗、找标题、关弹窗。
pub fn action_modal(title: &str, wide: bool, on_close: Rc<dyn Fn()>, body: VNode) -> VNode {
    let class = if wide {
        "admin-action-modal admin-action-modal--wide"
    } else {
        "admin-action-modal"
    };
    let title = title.to_string();
    let close_backdrop = on_close.clone();
    let close_x = on_close.clone();
    rsx! {
        div { class: class,
            button {
                class: "admin-action-modal__backdrop",
                "aria-label": "关闭弹窗",
                onclick: move |_: tairitsu_vdom::MouseEvent| close_backdrop(),
                }
            div { class: "admin-action-modal__panel",
                div { class: "admin-action-modal__header",
                    h3 { "{title}" }
                    button {
                        class: "admin-action-modal__close-btn",
                        "aria-label": "关闭",
                        onclick: move |_: tairitsu_vdom::MouseEvent| close_x(),
                        {icon(MdiIcon::Close, 16, "admin-icon")}
                    }
                }
                div { class: "admin-action-modal__body", ..vec![body] }
            }
        }
    }
}

/// `ConfirmActionModal`：一段说明 + 取消 / 确认。
#[allow(dead_code)]
// 参数与 Dioxus 组件的 props 逐项对应，不合并。
#[allow(clippy::too_many_arguments)]
pub fn confirm_modal(
    title: &str,
    message: &str,
    confirm_text: &str,
    confirm_class: &str,
    confirm_testid: Option<&str>,
    disabled: bool,
    on_confirm: impl Fn() + 'static,
    on_close: impl Fn() + 'static,
) -> VNode {
    let message = message.to_string();
    let on_close = Rc::new(on_close);
    let cancel_close = on_close.clone();
    let body = rsx! {
        div {
            p { class: "admin-form-help", "{message}" }
            {form_actions(
                Vec::new(),
                vec![
                    btn("取消", "", false, None, move || cancel_close()),
                    btn(confirm_text, confirm_class, disabled, confirm_testid, on_confirm),
                ],
            )}
        }
    };
    action_modal(title, false, on_close, body)
}

// ---------------------------------------------------------------------------
// 两步向导（components/two_step_wizard.rs）
// ---------------------------------------------------------------------------

/// `StepIndicator`。
pub fn step_indicator(steps: &[&str], current: usize) -> VNode {
    let mut nodes: Vec<VNode> = Vec::new();
    for (index, label) in steps.iter().enumerate() {
        let class = if index == current {
            "admin-grant-step admin-grant-step--active".to_string()
        } else if index < current {
            "admin-grant-step admin-grant-step--completed".to_string()
        } else {
            "admin-grant-step".to_string()
        };
        let number = (index + 1).to_string();
        let label = (*label).to_string();
        nodes.push(rsx! {
            div { class: class.as_str(),
                span { class: "admin-grant-step__number", "{number}" }
                span { class: "admin-grant-step__label", "{label}" }
            }
        });
        if index + 1 < steps.len() {
            let connector = if index < current {
                "admin-grant-step__connector admin-grant-step__connector--completed"
            } else {
                "admin-grant-step__connector"
            };
            nodes.push(rsx! {
                div { class: connector }
            });
        }
    }
    rsx! {
        div { class: "admin-grant-steps", ..nodes }
    }
}

/// `TwoStepWizardModal`：标题 + 步骤条 + `children` + 「取消 / 下一步」或
/// 「← 返回 / 确认」。`footer_testid` 给「确认」挂 testid（发放弹窗的验收
/// 不用，留给效果 / 技能向导）。
// 参数与 Dioxus 组件的 props 逐项对应，不合并。
#[allow(clippy::too_many_arguments)]
pub fn wizard_modal(
    title: &str,
    steps: &[&str],
    step: usize,
    can_proceed: bool,
    disabled: bool,
    on_close: impl Fn() + 'static,
    on_confirm: impl Fn() + 'static,
    on_step_change: impl Fn(usize) + 'static,
    children: Vec<VNode>,
) -> VNode {
    let on_close = Rc::new(on_close);
    let overlay_close = on_close.clone();
    let cancel_close = on_close.clone();
    let mut actions_right: Vec<VNode> = Vec::new();
    if step == 0 {
        actions_right.push(btn("取消", "", disabled, None, move || cancel_close()));
        actions_right.push(btn(
            "下一步",
            "admin-btn--primary",
            disabled || !can_proceed,
            None,
            {
                let change = Rc::new(on_step_change);
                move || change(1)
            },
        ));
    } else {
        actions_right.push(btn("← 返回", "", disabled, None, {
            let change = Rc::new(on_step_change);
            move || change(0)
        }));
        actions_right.push(btn(
            "确认",
            "admin-btn--primary",
            disabled,
            None,
            on_confirm,
        ));
    }
    let actions = form_actions(Vec::new(), actions_right);
    let steps_node = step_indicator(steps, step);
    let body = rsx! {
        div { class: "admin-form-editor admin-form-editor--compact",
            {steps_node},
            ..children,
            {actions}
        }
    };
    action_modal(title, false, overlay_close, body)
}

// ---------------------------------------------------------------------------
// 提示（components/toast.rs）
// ---------------------------------------------------------------------------

fn copy_to_clipboard(text: &str) {
    tairitsu_web::wit_platform::wasm_impl::bindings::tairitsu_browser::full::platform_helpers::copy_to_clipboard(
        text,
    );
}

/// `AdminToastItem`。
fn toast_item(toast: AdminToast) -> VNode {
    let is_error = toast.kind == ToastKind::Error;
    let class = match toast.kind {
        ToastKind::Success => "admin-toast admin-toast--success",
        ToastKind::Error => "admin-toast admin-toast--error",
        ToastKind::Info => "admin-toast admin-toast--info",
    };
    let id = toast.id;
    let message = toast.message.clone();
    let message_for_copy = toast.message.clone();
    rsx! {
        div {
            class: class,
            onclick: move |_: tairitsu_vdom::MouseEvent| crate::state::hide_toast(id),
            span { class: "admin-toast__message", "{message}" }
            if is_error {
                button {
                    class: "admin-toast__copy",
                    "type": "button",
                    title: "复制错误信息",
                    onclick: move |event: tairitsu_vdom::MouseEvent| {
                        event.stop_propagation();
                        copy_to_clipboard(&message_for_copy);
                    },
                    {icon(MdiIcon::ContentCopy, 14, "admin-icon admin-icon--sm")}
                }
            }
            button {
                class: "admin-toast__close",
                "type": "button",
                onclick: move |event: tairitsu_vdom::MouseEvent| {
                    event.stop_propagation();
                    crate::state::hide_toast(id);
                },
                {icon(MdiIcon::Close, 14, "admin-icon admin-icon--sm")}
            }
        }
    }
}

/// `AdminToastProvider`：`.admin-toast-container`，内容来自
/// [`crate::state::toasts`]（Dioxus 版的 `ADMIN_TOASTS`）。
pub fn toast_host() -> VNode {
    let items: Vec<VNode> = crate::state::toasts().into_iter().map(toast_item).collect();
    rsx! {
        div { class: "admin-toast-container", ..items }
    }
}

/// 全屏加载遮罩（`AdminLayout` 的 `busy` 分支）。
pub fn fullscreen_overlay() -> VNode {
    rsx! {
        div { class: "admin-fullscreen-overlay",
            div { class: "admin-fullscreen-overlay__spinner" }
        }
    }
}

// ---------------------------------------------------------------------------
// 用户下钻页用到的其余片段（BoolField / AttributeInput / Tabs / 确认对话框 /
// components/search_box.rs）
// ---------------------------------------------------------------------------

/// `BoolField`：`button.admin-switch[.is-active]`（滑块开关，不是配置页的
/// 双按钮 `toggle-group`）。
pub fn switch_input(
    label: &str,
    value: bool,
    help: Option<&str>,
    disabled: bool,
    on_change: impl Fn(bool) + 'static,
) -> VNode {
    let class = if value {
        "admin-switch is-active"
    } else {
        "admin-switch"
    };
    let control = rsx! {
        button {
            class: class,
            "type": "button",
            disabled: disabled,
            onclick: move |_: tairitsu_vdom::MouseEvent| on_change(!value),
            span { class: "admin-switch__track",
                span { class: "admin-switch__thumb" }
            }
        }
    };
    field(label, help, control)
}

/// `AttributeInput`：`input.admin-input.admin-input--small`（无 step；越界
/// 取上界）。
pub fn small_number_input(
    label: &str,
    value: u64,
    max: u64,
    disabled: bool,
    on_change: impl Fn(u64) + 'static,
) -> VNode {
    let max_attr = max.to_string();
    let value_text = value.to_string();
    let control = rsx! {
        input {
            class: "admin-input admin-input--small",
            "type": "number",
            min: "0",
            max: max_attr.as_str(),
            value: value_text.as_str(),
            disabled: disabled,
            oninput: move |event: tairitsu_vdom::InputEvent| {
                if let Ok(num) = event.value.trim().parse::<u64>() {
                    on_change(num.min(max));
                }
            },
        }
    };
    field(label, None, control)
}

/// `Tabs`（components/tabs.rs）：`div.admin-modal-tabs` 里一排
/// `button.admin-modal-tab[.is-active]`。
pub fn tabs(
    options: &[(&str, &str)],
    active: &str,
    disabled: bool,
    on_change: Rc<dyn Fn(&str)>,
) -> VNode {
    let mut nodes: Vec<VNode> = Vec::new();
    for (value, label) in options {
        let class = if *value == active {
            "admin-modal-tab is-active"
        } else {
            "admin-modal-tab"
        };
        let value = (*value).to_string();
        let label = (*label).to_string();
        let change = on_change.clone();
        nodes.push(rsx! {
            button {
                class: class,
                "type": "button",
                disabled: disabled,
                onclick: move |_: tairitsu_vdom::MouseEvent| change(&value),
                "{label}"
            }
        });
    }
    rsx! {
        div { class: "admin-modal-tabs", ..nodes }
    }
}

/// 确认对话框的警示块（`div.admin-confirm-dialog__warning`）：图标 + 标题 +
/// 说明 + 提示。
pub fn confirm_warning(title: &str, info: String, hint: &str) -> VNode {
    rsx! {
        div { class: "admin-confirm-dialog__warning",
            div { class: "admin-confirm-dialog__icon", "!" }
            div { class: "admin-confirm-dialog__content",
                p { class: "admin-confirm-dialog__title", "{title}" }
                p { class: "admin-confirm-dialog__info", "{info}" }
                p { class: "admin-confirm-dialog__hint", "{hint}" }
            }
        }
    }
}

/// `SearchBox` 的受控输入（components/search_box.rs）。
///
/// 防抖、焦点延迟收起、下拉定位都是调用方的事（状态在 `GrantState`）：
/// 这里只按传入的值画出 Dioxus 的 DOM——输入框、加载圈、已选中卡片与
/// `position: fixed` 的下拉（`.admin-search-dropdown-portal`）。
pub struct SearchBox {
    pub placeholder: String,
    pub disabled: bool,
    pub loading: bool,
    pub value: String,
    pub focused: bool,
    pub results: Vec<(u64, String)>,
    pub selected: Option<(u64, String)>,
    /// 下拉展开时给出 (left, top, min-width)。
    pub dropdown: Option<(i32, i32, u32)>,
    pub on_focus: Rc<dyn Fn()>,
    pub on_blur: Rc<dyn Fn()>,
    pub on_input: Rc<dyn Fn(String)>,
    pub on_select: Rc<dyn Fn(u64, String)>,
    pub on_clear: Option<Rc<dyn Fn()>>,
}

pub fn search_box(props: SearchBox) -> VNode {
    let input_class = if props.focused {
        "admin-input admin-search-box__input admin-search-box__input--active"
    } else {
        "admin-input admin-search-box__input"
    };
    let placeholder = props.placeholder.clone();
    let value = props.value.clone();
    let focus = props.on_focus.clone();
    let blur = props.on_blur.clone();
    let input = props.on_input.clone();
    let input_node = rsx! {
        input {
            class: input_class,
            "type": "text",
            placeholder: placeholder.as_str(),
            disabled: props.disabled,
            value: value.as_str(),
            onfocus: move |_: tairitsu_vdom::FocusEvent| focus(),
            onblur: move |_: tairitsu_vdom::FocusEvent| blur(),
            oninput: move |event: tairitsu_vdom::InputEvent| input(event.value.clone()),
        }
    };
    let loading = if props.loading {
        rsx! {
            div { class: "admin-search-box__loading",
                div { class: "admin-search-box__spinner" }
            }
        }
    } else {
        VNode::empty()
    };
    let selected = match props.selected.clone() {
        Some((id, name)) => {
            let clear = props.on_clear.clone();
            let clear_node = match clear {
                Some(clear) => rsx! {
                    button {
                        class: "admin-grant-selected__clear",
                        "type": "button",
                        onclick: move |_: tairitsu_vdom::MouseEvent| clear(),
                        "×"
                    }
                },
                None => VNode::empty(),
            };
            // 元素内的文本子节点只认「整段就是一个 {expr}」的写法，夹在文字里
            // 的花括号不会插值——先 format! 再当动态子节点放进去。
            let picked = format!("#{id} {name}");
            rsx! {
                div { class: "admin-grant-selected",
                    span { class: "admin-grant-selected__label", "已选择:" }
                    span { class: "admin-grant-selected__name", "{picked}" }
                    {clear_node}
                }
            }
        }
        None => VNode::empty(),
    };
    let dropdown = match props.dropdown {
        Some((x, y, width)) => {
            let style = format!("left: {x}px; top: {y}px; min-width: {width}px;");
            let mut items: Vec<VNode> = Vec::new();
            for (id, name) in props.results.iter().take(8) {
                let id = *id;
                let name = name.clone();
                let id_text = format!("#{id}");
                let name_text = name.clone();
                let select = props.on_select.clone();
                items.push(rsx! {
                    button {
                        class: "admin-search-dropdown-portal__item",
                        "type": "button",
                        onclick: move |_: tairitsu_vdom::MouseEvent| select(id, name.clone()),
                        span { class: "admin-search-dropdown-portal__id", "{id_text}" }
                        span { class: "admin-search-dropdown-portal__name", "{name_text}" }
                    }
                });
            }
            rsx! {
                div { class: "admin-search-dropdown-portal", style: style.as_str(), ..items }
            }
        }
        None => VNode::empty(),
    };
    rsx! {
        div { class: "admin-search-box",
            div { class: "admin-search-box__input-wrapper",
                {input_node}
                {loading}
            }
            {selected}
            {dropdown}
        }
    }
}
