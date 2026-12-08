//! 应用级轻提示（1:1 移植 Dioxus 版 `state/ui.rs` 的 show_toast / hide_toast 与
//! `components/common/toast.rs` 的 ToastProvider / ToastItem）。
//!
//! 为什么不用 hikari 的 `ToastStore` + `Toast`：hikari 的条是按类型聚合的槽
//! （`.hk-toast-item.hk-toast-success`，同类型的后续消息并进同一个槽并显示
//! 计数），旧版是最多三条、各自计时的 `.toast-item.{success|error|info|warning}`，
//! 回归脚本按这些旧类名找条（`.toast-item.success` / `.toast-item.error`）。
//! 这里按旧版自己养列表：
//!
//! - 最多 3 条，满了先挤掉最旧的；
//! - 错误提示只保留最新一条（旧版 `show_error`）；
//! - 成功 / 提示 3 秒、警告 6 秒、错误 8 秒后自动消失——定时器不随页面切换
//!   中止（旧版 `spawn_forever`），所以换页后提示照常到期消失；
//! - 点条本身关闭，点「⧉」复制文字（不冒泡），点「×」关闭。
//!
//! 容器与 `.toast-spacer` 挂在应用根部（`lib.rs`），样式来自 game.css 的旧规则。

use std::cell::{Cell, RefCell};

use tairitsu_macros::rsx;
use tairitsu_vdom::platform::TimerOps;
use tairitsu_vdom::VNode;

use crate::state::ToastKind;

/// 一条提示（旧版 `ToastInfo`）。
#[derive(Clone)]
struct ToastInfo {
    id: u64,
    message: String,
    kind: ToastKind,
}

thread_local! {
    static TOASTS: RefCell<Vec<ToastInfo>> = const { RefCell::new(Vec::new()) };
    static COUNTER: Cell<u64> = const { Cell::new(0) };
}

impl ToastKind {
    /// 旧版类名里的类型字（`toast-item success` 的后半截）。
    fn class_name(self) -> &'static str {
        match self {
            ToastKind::Success => "success",
            ToastKind::Error => "error",
            ToastKind::Info => "info",
            ToastKind::Warning => "warning",
        }
    }

    /// 旧版 `show_toast` 的停留时长（毫秒）：错误 / 警告停留更久便于阅读和复制，
    /// 但也要自动消失，否则会一直挡在页面顶部。
    fn timeout_ms(self) -> i32 {
        match self {
            ToastKind::Error => 8_000,
            ToastKind::Warning => 6_000,
            _ => 3_000,
        }
    }
}

/// 根组件启动时调用一次。列表是线程局部的，不需要在组件上下文里建信号；
/// 保留这个空函数是为了让 `lib.rs` 的启动顺序读起来完整。
pub fn init() {}

/// 顶部提示容器 + 占位（旧版 `ToastProvider`）。容器是 `.app-layout` 的第一个
/// 子节点，与旧版一致。
pub fn container() -> VNode {
    let items: Vec<VNode> = TOASTS
        .with(|toasts| toasts.borrow().clone())
        .into_iter()
        .map(|toast| {
            let id = toast.id;
            let class = format!("toast-item {}", toast.kind.class_name());
            let message = toast.message.clone();
            let message_for_copy = message.clone();
            rsx! {
                div {
                    class: class,
                    onclick: move |_| hide_toast(id),
                    span { class: "toast-message", "{message}" }
                    div { class: "toast-actions",
                        button {
                            class: "toast-copy",
                            r#type: "button",
                            onclick: move |event: tairitsu_vdom::MouseEvent| {
                                event.stop_propagation();
                                copy_to_clipboard(&message_for_copy);
                            },
                            "⧉"
                        }
                        button { class: "toast-close", r#type: "button", "×" }
                    }
                }
            }
        })
        .collect();
    rsx! {
        div { class: "toast-container", ..items }
        div { class: "toast-spacer" }
    }
}

/// 旧版 `show_toast`：条数到 3 先移除最旧的，再入栈并起一个到期定时器。
fn show_toast(message: impl Into<String>, kind: ToastKind) {
    let id = COUNTER.with(|counter| {
        let id = counter.get();
        counter.set(id + 1);
        id
    });
    TOASTS.with(|toasts| {
        let mut list = toasts.borrow_mut();
        if list.len() >= 3 {
            list.remove(0);
        }
        list.push(ToastInfo {
            id,
            message: message.into(),
            kind,
        });
    });
    crate::request_remount();
    let ms = kind.timeout_ms();
    if let Ok(platform) = tairitsu_web::WitPlatform::new() {
        platform.set_timeout(Box::new(move || hide_toast(id)), ms);
    }
}

/// 旧版 `hide_toast`：按 id 移除。
fn hide_toast(id: u64) {
    TOASTS.with(|toasts| {
        toasts.borrow_mut().retain(|t| t.id != id);
    });
    crate::request_remount();
}

/// 把提示文字写进剪贴板（与战报的「复制战报」同一个平台接口；旧版优先
/// navigator.clipboard、不可用回退 execCommand，这里的平台接口等价）。
fn copy_to_clipboard(text: &str) {
    tairitsu_web::wit_platform::wasm_impl::bindings::tairitsu_browser::full::platform_helpers::copy_to_clipboard(text);
}

pub fn show(kind: ToastKind, message: impl Into<String>) {
    show_toast(message, kind);
}

/// 错误提示只保留最新一条（旧版 `show_error`）。
pub fn show_error(message: impl Into<String>) {
    TOASTS.with(|toasts| {
        toasts.borrow_mut().retain(|t| t.kind != ToastKind::Error);
    });
    show_toast(message, ToastKind::Error);
}
