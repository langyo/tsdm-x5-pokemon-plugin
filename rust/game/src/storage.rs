//! 宿主能力桥：Web Storage 与「带状态码的 fetch」。
//!
//! Dioxus 版战斗页靠两样浏览器能力：`sessionStorage` 跨刷新保存待确认的战斗动作
//! （`state/battle.rs` 的 `save_pending_battle`）、HTTP 状态码区分 404 / 401 /
//! 403 / 409 / 500（`api_client.rs` 的 `recover_current_battle` 与
//! `perform_battle_action`）。tairitsu-browser 的 WIT 世界里这两样都没有：
//! `platform-helpers` 只有 `fetch-promise`（glue 只回正文、状态码丢掉），
//! vendored glue（0.6.1）也没有 storage 域模块。
//!
//! 这里用最小的办法补上：往 `<body>` 追加一段内联 `<script>`（插入即同步执行，
//! 执行完就移除），脚本把结果写进 `#app` 的一个 data 属性，wasm 侧同步读回
//! 再删掉。fetch 是异步的，脚本把 `{status, body}` 写进属性，wasm 侧按
//! [`api::BATTLE_TIMEOUT_MS`] 的期限轮询读回。
//!
//! 站点若以 CSP 禁止内联脚本，脚本不会执行：探针（[`available`]）据此判为
//! 不可用，存储退化为「没有」（待确认动作不跨刷新保留），fetch 退回
//! `fetch-promise`（状态码改读信封 `code`）。

/// 内联脚本桥是否可用（首次调用时探一次）。
#[cfg(target_family = "wasm")]
pub fn available() -> bool {
    use std::cell::Cell;
    thread_local! {
        /// 0 = 尚未探测，1 = 可用，2 = 不可用。
        static PROBE: Cell<u8> = const { Cell::new(0) };
    }
    PROBE.with(|probe| {
        match probe.get() {
            1 => return true,
            2 => return false,
            _ => {}
        }
        const ATTR: &str = "data-pm-bridge";
        let ok = run_script(
            "(function(){var a=document.getElementById('app');if(a){a.setAttribute('data-pm-bridge','1');}})();",
            ATTR,
        )
        .is_some();
        probe.set(if ok { 1 } else { 2 });
        ok
    })
}

/// 读 sessionStorage。
#[cfg(target_family = "wasm")]
pub fn session_get(key: &str) -> Option<String> {
    if !available() {
        return None;
    }
    const ATTR: &str = "data-pm-storage";
    let script = format!(
        "(function(){{var a=document.getElementById('app');if(!a){{return;}}var v=null;try{{v=window.sessionStorage.getItem({key});}}catch(e){{}}a.setAttribute({attr},JSON.stringify({{v:v}}));}})();",
        key = js(key),
        attr = js(ATTR),
    );
    let raw = run_script(&script, ATTR)?;
    #[derive(serde::Deserialize)]
    struct Reply {
        #[serde(default)]
        v: Option<String>,
    }
    serde_json::from_str::<Reply>(&raw).ok()?.v
}

/// 写 sessionStorage；桥不可用时什么也不做。
#[cfg(target_family = "wasm")]
pub fn session_set(key: &str, value: &str) {
    if !available() {
        return;
    }
    let script = format!(
        "(function(){{try{{window.sessionStorage.setItem({key},{value});}}catch(e){{}}}})();",
        key = js(key),
        value = js(value),
    );
    run_script(&script, "data-pm-storage-unused");
}

/// 删 sessionStorage 的键。
#[cfg(target_family = "wasm")]
pub fn session_remove(key: &str) {
    if !available() {
        return;
    }
    let script = format!(
        "(function(){{try{{window.sessionStorage.removeItem({key});}}catch(e){{}}}})();",
        key = js(key),
    );
    run_script(&script, "data-pm-storage-unused");
}

/// 读 localStorage（旧版 `STORAGE_KEY_LAST_MAP` / `STORAGE_KEY_REPLACE`）。
#[cfg(target_family = "wasm")]
pub fn local_get(key: &str) -> Option<String> {
    if !available() {
        return None;
    }
    const ATTR: &str = "data-pm-storage";
    let script = format!(
        "(function(){{var a=document.getElementById('app');if(!a){{return;}}var v=null;try{{v=window.localStorage.getItem({key});}}catch(e){{}}a.setAttribute({attr},JSON.stringify({{v:v}}));}})();",
        key = js(key),
        attr = js(ATTR),
    );
    let raw = run_script(&script, ATTR)?;
    #[derive(serde::Deserialize)]
    struct Reply {
        #[serde(default)]
        v: Option<String>,
    }
    serde_json::from_str::<Reply>(&raw).ok()?.v
}

/// 写 localStorage。
#[cfg(target_family = "wasm")]
pub fn local_set(key: &str, value: &str) {
    if !available() {
        return;
    }
    let script = format!(
        "(function(){{try{{window.localStorage.setItem({key},{value});}}catch(e){{}}}})();",
        key = js(key),
        value = js(value),
    );
    run_script(&script, "data-pm-storage-unused");
}

/// 发起 fetch，拿到状态码与正文。脚本把 `{s, b}` 写进 `#app` 的属性后由
/// [`poll`] 读回；超过 `deadline`（旧版 `battle_timeout` 的 15 秒）按超时回。
#[cfg(target_family = "wasm")]
pub fn fetch_with_status(
    url: &str,
    options: &str,
    on_done: Box<dyn FnOnce(Result<crate::api::HttpResponse, crate::api::HttpError>)>,
) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let attr = format!("data-pm-http-{}", COUNTER.fetch_add(1, Ordering::Relaxed));
    // options 是 JSON 对象字面量，本身就是合法的 JS 表达式；URL / 属性名经
    // serde_json 转义成 JS 字符串字面量。
    let script = format!(
        "(function(){{var a=document.getElementById('app');if(!a){{return;}}var d=function(s,b){{try{{a.setAttribute({attr},JSON.stringify({{s:s,b:b}}));}}catch(e){{a.setAttribute({attr},JSON.stringify({{s:0,b:String(e)}}));}}}};try{{fetch({url},{options}).then(function(r){{return r.text().then(function(t){{d(r.status,t);}});}},function(e){{d(0,String(e));}});}}catch(e){{d(0,String(e));}}}})();",
        attr = js(&attr),
        url = js(url),
        options = options,
    );
    run_script(&script, "data-pm-http-unused");
    let deadline = std::time::Instant::now()
        + std::time::Duration::from_millis(crate::api::BATTLE_TIMEOUT_MS as u64);
    poll(&attr, deadline, on_done);
}

/// 轮询间隔（毫秒）。响应通常在下一次轮询前就到。
#[cfg(target_family = "wasm")]
const POLL_MS: i32 = 25;

#[cfg(target_family = "wasm")]
fn poll(
    attr: &str,
    deadline: std::time::Instant,
    on_done: Box<dyn FnOnce(Result<crate::api::HttpResponse, crate::api::HttpError>)>,
) {
    use tairitsu_vdom::platform::TimerOps;
    if let Some(raw) = read_attr(attr) {
        #[derive(serde::Deserialize)]
        struct Reply {
            #[serde(default)]
            s: u16,
            #[serde(default)]
            b: String,
        }
        on_done(match serde_json::from_str::<Reply>(&raw) {
            Ok(reply) if reply.s == 0 => Err(crate::api::HttpError::Network(reply.b)),
            Ok(reply) => Ok(crate::api::HttpResponse {
                status: Some(reply.s),
                body: reply.b,
            }),
            Err(e) => Err(crate::api::HttpError::Malformed(format!(
                "响应解析失败: {e}"
            ))),
        });
        return;
    }
    if std::time::Instant::now() >= deadline {
        on_done(Err(crate::api::HttpError::Timeout));
        return;
    }
    let Ok(platform) = tairitsu_web::WitPlatform::new() else {
        on_done(Err(crate::api::HttpError::Timeout));
        return;
    };
    let attr = attr.to_string();
    platform.set_timeout(Box::new(move || poll(&attr, deadline, on_done)), POLL_MS);
}

/// 往 `<body>` 追加一段内联脚本（同步执行完就移除），再读回它写进 `#app`
/// 的 `attr` 属性并删掉。脚本没执行（CSP）时属性不存在，返回 None。
#[cfg(target_family = "wasm")]
fn run_script(script: &str, attr: &str) -> Option<String> {
    use tairitsu_web::wit_platform::wasm_impl::bindings::tairitsu_browser::full::{document, node};
    let body = document::get_body()?;
    let el = document::create_element("script", None);
    node::set_text_content(el, Some(script));
    let appended = node::append_child(body, el) != 0;
    let _ = node::remove_child(body, el);
    if !appended {
        return None;
    }
    read_attr(attr)
}

#[cfg(target_family = "wasm")]
fn read_attr(attr: &str) -> Option<String> {
    use tairitsu_web::wit_platform::wasm_impl::bindings::tairitsu_browser::full::{
        element, non_element_parent_node::get_element_by_id,
    };
    let app = get_element_by_id(0, "app")?;
    let value = element::get_attribute(app, attr);
    if value.is_some() {
        element::remove_attribute(app, attr);
    }
    value
}

/// Rust 字符串 → JS 字符串字面量（serde_json 的转义）。
#[cfg(target_family = "wasm")]
fn js(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}
