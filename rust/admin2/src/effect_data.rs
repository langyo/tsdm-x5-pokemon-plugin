//! 效果管理页（对齐 Dioxus `pages/effect_data.rs`）。
//!
//! 效果模板的参数只有两种可编辑形态——`stages_boost`（能力阶级变化）与
//! `status_inflict`（附加异常状态），其余原样保留为「未支持」。参数校验、
//! 与技能运行时的绑定检查（[`binding_error`]）都是 `rust/utils` 里
//! `EffectData` 那套逻辑的 JSON 版，技能编辑器的「附加效果模板」下拉也用。
//!
//! 浏览器回归（`admin-effects.cjs`）整条脚本按 testid 走，所以这一页的
//! 元素都带 Dioxus 同名的 `data-testid`。

use serde_json::Value;
use tairitsu_macros::rsx;
use tairitsu_vdom::VNode;

use crate::app_state::AppState;
use crate::dx;
use crate::hk;
use crate::state::ToastKind;

fn json_str(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string()
}

fn json_u64(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(|x| x.as_u64()).unwrap_or(0)
}

/// 字符串数组字段（`hooks`）；非字符串项跳过。
fn json_strs(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(|x| x.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// `EffectParams::code`。
fn params_code(params: &Params) -> &'static str {
    match params {
        Params::StagesBoost { .. } => "stages_boost",
        Params::StatusInflict { .. } => "status_inflict",
        Params::Unsupported(_) => "unsupported",
    }
}

/// `EffectParams::label`（表格「效果类型」列）。
fn params_label(params: &Params) -> &'static str {
    match params {
        Params::StagesBoost { .. } => "能力阶级变化",
        Params::StatusInflict { .. } => "附加异常状态",
        Params::Unsupported(_) => "未支持的效果",
    }
}

pub const EFFECT_KINDS: &[(&str, &str)] = &[
    ("move", "招式"),
    ("ability", "特性"),
    ("item", "道具"),
    ("weather", "天气"),
    ("field", "场地"),
    ("status", "状态"),
];

pub const EFFECT_HOOKS: &[(&str, &str)] = &[
    ("on_battle_start", "战斗开始"),
    ("on_switch_in", "入场"),
    ("on_switch_out", "退场"),
    ("on_before_move", "出招前"),
    ("on_damage_calc", "伤害计算"),
    ("on_hit", "命中后"),
    ("on_after_move", "出招后"),
    ("on_turn_end", "回合结束"),
    ("on_faint", "倒下"),
];

pub const EFFECT_STATS: &[(&str, &str)] = &[
    ("atk", "攻击"),
    ("def", "防御"),
    ("spatk", "特攻"),
    ("spdef", "特防"),
    ("speed", "速度"),
    ("accuracy", "命中率"),
    ("evasion", "闪避率"),
];

pub const EFFECT_STATUSES: &[(&str, &str)] = &[
    ("poison", "中毒"),
    ("burn", "烧伤"),
    ("paralysis", "麻痹"),
    ("sleep", "睡眠"),
    ("freeze", "冰冻"),
    ("confusion", "混乱"),
];

/// 效果参数的三种形态（`utils` 的 `EffectParams`）。
#[derive(Clone, PartialEq, Debug)]
pub enum Params {
    StagesBoost {
        stat: String,
        stages: i8,
        target: String,
    },
    StatusInflict {
        status: String,
        chance: u8,
    },
    Unsupported(Value),
}

/// 按服务端的线上形态解析参数：键集合必须与模板完全一致，多一个键就算
/// 未支持（与 `EffectParams::deserialize` 同规则）。
pub fn parse_params(value: &Value) -> Params {
    let allowed_keys: &[&str] = match value.get("code").and_then(|code| code.as_str()) {
        Some("stages_boost") => &["code", "stat", "stages", "target"],
        Some("status_inflict") => &["code", "status", "chance"],
        _ => &[],
    };
    let extra_key = value.as_object().is_some_and(|object| {
        object
            .keys()
            .any(|key| !allowed_keys.contains(&key.as_str()))
    });
    if extra_key || !value.is_object() {
        return Params::Unsupported(value.clone());
    }
    let string_field = |key: &str| -> Option<String> {
        value
            .get(key)
            .and_then(|field| field.as_str())
            .map(str::to_string)
    };
    match value.get("code").and_then(|code| code.as_str()) {
        Some("stages_boost") => {
            let (Some(stat), Some(stages)) = (
                string_field("stat"),
                value.get("stages").and_then(|field| field.as_i64()),
            ) else {
                return Params::Unsupported(value.clone());
            };
            let Ok(stages) = i8::try_from(stages) else {
                return Params::Unsupported(value.clone());
            };
            // target 缺省为 self；写了却不是字符串就算未支持。
            let target = match value.get("target") {
                None => "self".to_string(),
                Some(_) => match string_field("target") {
                    Some(target) => target,
                    None => return Params::Unsupported(value.clone()),
                },
            };
            Params::StagesBoost {
                stat,
                stages,
                target,
            }
        }
        Some("status_inflict") => {
            let Some(status) = string_field("status") else {
                return Params::Unsupported(value.clone());
            };
            // chance 缺省为 100；写了却不是 u8 范围内的整数就算未支持。
            let chance = match value.get("chance") {
                None => 100,
                Some(_) => match value.get("chance").and_then(|field| field.as_u64()) {
                    Some(chance) if chance <= u8::MAX as u64 => chance as u8,
                    _ => return Params::Unsupported(value.clone()),
                },
            };
            Params::StatusInflict { status, chance }
        }
        _ => Params::Unsupported(value.clone()),
    }
}

/// 模板本身是否合法（`EffectData::validate`）。
pub fn validate(effect: &Value) -> Result<(), &'static str> {
    let code = json_str(effect, "code");
    if code.trim().is_empty() || code.chars().count() > 40 {
        return Err("效果标识不能为空，最多 40 个字符");
    }
    if json_str(effect, "description").chars().count() > 255 {
        return Err("描述最多 255 个字符");
    }
    let version = json_u64(effect, "version");
    if version == 0 || version > u32::MAX as u64 {
        return Err("版本必须为 1 至 4294967295 的整数");
    }
    let kind = json_str(effect, "kind");
    if !EFFECT_KINDS.iter().any(|(known, _)| *known == kind) {
        return Err("请选择有效的效果来源");
    }
    let hooks = json_strs(effect, "hooks");
    if hooks.is_empty()
        || hooks
            .iter()
            .any(|hook| !EFFECT_HOOKS.iter().any(|(known, _)| known == hook))
    {
        return Err("请选择至少一个有效的触发时机");
    }
    match parse_params(effect.get("params").unwrap_or(&Value::Null)) {
        Params::StagesBoost {
            stat,
            stages,
            target,
        } => {
            if !EFFECT_STATS.iter().any(|(known, _)| *known == stat)
                || stages == 0
                || !(-6..=6).contains(&stages)
                || !["self", "opponent"].contains(&target.as_str())
            {
                return Err("能力变化需选择有效能力、目标及 -6 至 6 的非零阶级");
            }
        }
        Params::StatusInflict { status, chance } => {
            if !EFFECT_STATUSES.iter().any(|(known, _)| *known == status) || chance > 100 {
                return Err("请选择有效异常状态和 0 至 100 的概率");
            }
        }
        Params::Unsupported(_) => {
            return Err("此效果格式尚不支持，请先选择已支持的效果类型");
        }
    }
    Ok(())
}

/// 技能运行时对模板的额外限制（`EffectData::binding_error`）。
pub fn binding_error(effect: &Value, power: u64) -> Option<&'static str> {
    validate(effect)
        .is_err()
        .then_some("模板参数无效，需先在效果管理中修正")?;
    if json_str(effect, "kind") != "move" {
        return Some("当前技能仅支持招式来源的效果");
    }
    let params = parse_params(effect.get("params").unwrap_or(&Value::Null));
    let expected_hook = match &params {
        Params::StagesBoost { .. } if power == 0 => "on_after_move",
        Params::StagesBoost { .. } => "on_hit",
        Params::StatusInflict { status, .. } => {
            if status == "confusion" {
                return Some("混乱效果尚未实现");
            }
            if power == 0 {
                return Some("异常状态效果需要威力大于 0 的伤害技");
            }
            "on_hit"
        }
        Params::Unsupported(_) => return Some("此效果类型尚未实现"),
    };
    let hooks = json_strs(effect, "hooks");
    if hooks.len() != 1 || hooks[0] != expected_hook {
        return Some(if power == 0 {
            "威力为 0 的能力变化技需选择「出招后」"
        } else {
            "伤害技需选择单一「命中后」时机"
        });
    }
    None
}

/// 编辑器里的保存门槛（`EffectData::editor_error`）：按当前触发时机推断
/// 技能威力再查绑定。
pub fn editor_error(effect: &Value) -> Option<&'static str> {
    let hooks = json_strs(effect, "hooks");
    let power = if hooks.len() == 1 && hooks[0] == "on_after_move" {
        0
    } else {
        1
    };
    binding_error(effect, power)
}

/// 下拉项里的用法说明（Dioxus `effect_usage`）。
pub fn effect_usage(effect: &Value) -> &'static str {
    if binding_error(effect, 0).is_none() {
        "威力 0 / 出招后"
    } else if binding_error(effect, 1).is_none() {
        "伤害技 / 命中后"
    } else {
        "已有配置尚不支持"
    }
}

/// 新增效果的默认模板。
fn default_effect() -> Value {
    serde_json::json!({
        "id": 0,
        "code": "",
        "kind": "move",
        "hooks": ["on_after_move"],
        "params": { "code": "stages_boost", "stat": "atk", "stages": 1, "target": "self" },
        "description": "",
        "version": 1,
    })
}

// ---------------------------------------------------------------------------
// 装载
// ---------------------------------------------------------------------------

/// 重新拉整张效果表（Dioxus `use_resource` + `restart`）。
pub fn reload_effects(st: &AppState) {
    let ls = st.effect.clone();
    if ls.busy.get() {
        return;
    }
    // busy 同时是 ensure_loaded 的重入守卫：loaded 落位前每次重挂都会再问一次。
    ls.busy.inner().set(true);
    ls.loaded.inner().set(None);
    crate::request_remount();
    crate::api::list_all_effect_data(Box::new(move |result| {
        ls.busy.inner().set(false);
        match result {
            Ok(rows) => {
                let n = rows.len() as u64;
                ls.rows.inner().set(rows);
                ls.total.inner().set(n);
                ls.loaded_count.inner().set(n);
                ls.filtered.inner().set(false);
                ls.loaded.inner().set(Some(Ok(())));
            }
            Err(e) => {
                ls.loaded.inner().set(Some(Err(e)));
            }
        }
        crate::request_remount();
    }));
}

// ---------------------------------------------------------------------------
// 编辑器状态 <-> 模板 JSON
// ---------------------------------------------------------------------------

/// 用一条模板初始化编辑器草稿。
fn load_editor(st: &AppState, data: &Value) {
    let ed = st.effect_editor.clone();
    ed.editing_id.inner().set(if json_u64(data, "id") == 0 {
        None
    } else {
        Some(json_u64(data, "id"))
    });
    ed.code.inner().set(json_str(data, "code"));
    ed.kind.inner().set(json_str(data, "kind"));
    ed.hooks.inner().set(json_strs(data, "hooks"));
    match parse_params(data.get("params").unwrap_or(&Value::Null)) {
        Params::StagesBoost {
            stat,
            stages,
            target,
        } => {
            ed.params_kind.inner().set("stages_boost".to_string());
            ed.stat.inner().set(stat);
            ed.stages_input.inner().set(stages.to_string());
            ed.target.inner().set(target);
        }
        Params::StatusInflict { status, chance } => {
            ed.params_kind.inner().set("status_inflict".to_string());
            ed.status.inner().set(status);
            ed.chance_input.inner().set(chance.to_string());
        }
        Params::Unsupported(value) => {
            ed.params_kind.inner().set("unsupported".to_string());
            ed.unsupported_json
                .inner()
                .set(serde_json::to_string(&value).unwrap_or_default());
        }
    }
    ed.description.inner().set(json_str(data, "description"));
    ed.version_input
        .inner()
        .set(json_u64(data, "version").to_string());
    ed.error.inner().set(None);
    ed.open.inner().set(true);
    crate::request_remount();
}

/// 由草稿拼出提交用的模板。
fn draft_effect(st: &AppState) -> Value {
    let ed = st.effect_editor.clone();
    let params = match ed.params_kind.get().as_str() {
        "stages_boost" => serde_json::json!({
            "code": "stages_boost",
            "stat": ed.stat.get(),
            "stages": ed.stages_input.get().trim().parse::<i8>().unwrap_or(0),
            "target": ed.target.get(),
        }),
        "status_inflict" => serde_json::json!({
            "code": "status_inflict",
            "status": ed.status.get(),
            "chance": ed.chance_input.get().trim().parse::<u8>().unwrap_or(0),
        }),
        _ => serde_json::from_str(&ed.unsupported_json.get()).unwrap_or(Value::Null),
    };
    let mut effect = serde_json::json!({
        "code": ed.code.get(),
        "kind": ed.kind.get(),
        "hooks": ed.hooks.get(),
        "params": params,
        "description": ed.description.get(),
        "version": ed.version_input.get().trim().parse::<u64>().unwrap_or(0),
    });
    if let Some(id) = ed.editing_id.get() {
        if let Some(obj) = effect.as_object_mut() {
            obj.insert("id".to_string(), serde_json::json!(id));
        }
    }
    effect
}

/// 数字输入框的中间态校验（Dioxus `number_error`）。
fn number_error(st: &AppState) -> Option<&'static str> {
    let ed = st.effect_editor.clone();
    let version_ok = ed
        .version_input
        .get()
        .trim()
        .parse::<u64>()
        .is_ok_and(|value| value > 0 && value <= u32::MAX as u64);
    if !version_ok {
        return Some("版本必须为 1 至 4294967295 的整数");
    }
    match ed.params_kind.get().as_str() {
        "stages_boost" => {
            let stages_ok = ed
                .stages_input
                .get()
                .trim()
                .parse::<i8>()
                .is_ok_and(|value| value != 0 && (-6..=6).contains(&value));
            (!stages_ok).then_some("变化阶级必须为 -6 至 6 的非零整数")
        }
        "status_inflict" => {
            let chance_ok = ed
                .chance_input
                .get()
                .trim()
                .parse::<u8>()
                .is_ok_and(|value| value <= 100);
            (!chance_ok).then_some("概率必须为 0 至 100 的整数")
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// 动作
// ---------------------------------------------------------------------------

pub fn open_new(st: &AppState) {
    let page = st.effect_page.clone();
    page.error.inner().set(None);
    load_editor(st, &default_effect());
}

/// 点「编辑」：先 `get::effect_data` 取最新一条再开编辑器（Dioxus 同）。
pub fn open_edit(st: &AppState, id: u64) {
    let page = st.effect_page.clone();
    page.busy.inner().set(true);
    page.error.inner().set(None);
    crate::request_remount();
    let st = st.clone();
    crate::api::get_entity(
        "effect_data",
        id,
        Box::new(move |result| {
            st.effect_page.busy.inner().set(false);
            match result {
                Ok(data) => load_editor(&st, &data),
                Err(e) => {
                    st.effect_page
                        .error
                        .inner()
                        .set(Some(format!("加载效果失败：{e}")));
                    crate::request_remount();
                }
            }
        }),
    );
}

pub fn close_editor(st: &AppState) {
    let busy = st.effect_page.busy.get();
    if busy {
        return;
    }
    st.effect_editor.open.inner().set(false);
    st.effect_editor.error.inner().set(None);
    crate::request_remount();
}

/// 保存（Dioxus `on_save` → `save_effect_data`）。
pub fn save(st: &AppState) {
    let page = st.effect_page.clone();
    if page.busy.get() {
        return;
    }
    let effect = draft_effect(st);
    // 保存前的本地校验与运行时绑定检查，任一不过都按保存失败处理。
    if let Err(err) = validate(&effect) {
        st.effect_editor
            .error
            .inner()
            .set(Some(format!("保存失败：{err}")));
        crate::request_remount();
        return;
    }
    if let Some(err) = editor_error(&effect) {
        st.effect_editor
            .error
            .inner()
            .set(Some(format!("保存失败：{err}")));
        crate::request_remount();
        return;
    }
    page.busy.inner().set(true);
    st.effect_editor.error.inner().set(None);
    crate::request_remount();
    let is_new = json_u64(&effect, "id") == 0;
    let body = effect.to_string();
    let st = st.clone();
    let on_done: Box<dyn FnOnce(Result<Value, String>)> = Box::new(move |result| {
        st.effect_page.busy.inner().set(false);
        match result {
            Ok(saved) => {
                crate::state::push_toast(
                    ToastKind::Success,
                    format!("效果 #{} 已保存", json_u64(&saved, "id")),
                );
                st.effect_editor.open.inner().set(false);
                reload_effects(&st);
            }
            Err(err) => {
                st.effect_editor
                    .error
                    .inner()
                    .set(Some(format!("保存失败：{err}")));
            }
        }
        crate::request_remount();
    });
    if is_new {
        crate::api::insert_entity("effect_data", body, on_done);
    } else {
        crate::api::set_entity("effect_data", body, on_done);
    }
}

pub fn open_delete(st: &AppState, id: u64) {
    let page = st.effect_page.clone();
    let row = st
        .effect
        .rows
        .get()
        .into_iter()
        .find(|row| json_u64(row, "id") == id);
    let Some(row) = row else { return };
    page.error.inner().set(None);
    page.delete_error.inner().set(None);
    page.deleting.inner().set(Some(row));
    crate::request_remount();
}

pub fn close_delete(st: &AppState) {
    if st.effect_page.busy.get() {
        return;
    }
    let page = st.effect_page.clone();
    page.deleting.inner().set(None);
    page.error.inner().set(None);
    crate::request_remount();
}

pub fn confirm_delete(st: &AppState) {
    let page = st.effect_page.clone();
    let Some(row) = page.deleting.get() else {
        return;
    };
    if page.busy.get() {
        return;
    }
    let id = json_u64(&row, "id");
    page.busy.inner().set(true);
    page.delete_error.inner().set(None);
    crate::request_remount();
    let st = st.clone();
    crate::api::delete_entity(
        "effect_data",
        id,
        Box::new(move |result| {
            st.effect_page.busy.inner().set(false);
            match result {
                Ok(()) => {
                    st.effect_page.deleting.inner().set(None);
                    crate::state::push_toast(ToastKind::Success, "效果已删除".to_string());
                    reload_effects(&st);
                }
                Err(err) => {
                    st.effect_page
                        .delete_error
                        .inner()
                        .set(Some(format!("删除失败：{err}")));
                }
            }
            crate::request_remount();
        }),
    );
}

// ---------------------------------------------------------------------------
// 渲染
// ---------------------------------------------------------------------------

/// 页面入口。
pub fn page(st: &AppState) -> VNode {
    let page = st.effect_page.clone();
    let busy = page.busy.get();
    let rows = st.effect.rows.get();
    let load_state = st.effect.loaded.get();
    let editor_open = st.effect_editor.open.get();
    let deleting = page.deleting.get();

    let mut header_buttons: Vec<VNode> = Vec::new();
    let refresh_state = st.clone();
    header_buttons.push(hk::btn(
        "刷新",
        "",
        busy,
        Some("effect-refresh"),
        move || reload_effects(&refresh_state),
    ));
    let create_state = st.clone();
    header_buttons.push(hk::btn(
        "新增效果",
        "admin-btn--primary",
        busy,
        Some("effect-create"),
        move || open_new(&create_state),
    ));

    let page_error = match page.error.get() {
        Some(message) if !editor_open && deleting.is_none() => rsx! {
            p { "role": "alert", "data-testid": "effect-page-error", "{message}" }
        },
        _ => VNode::empty(),
    };

    let mut row_nodes: Vec<VNode> = Vec::new();
    if let Some(Ok(())) = &load_state {
        for effect in rows.iter() {
            let id = json_u64(effect, "id");
            let code = json_str(effect, "code");
            let params = parse_params(effect.get("params").unwrap_or(&Value::Null));
            let label = params_label(&params);
            let hooks_text = json_strs(effect, "hooks").join(", ");
            let description = json_str(effect, "description");
            let row_testid = format!("effect-row-{id}");
            let edit_testid = format!("effect-edit-{id}");
            let delete_testid = format!("effect-delete-{id}");
            let edit_label = format!("编辑效果 {id}");
            let delete_label = format!("删除效果 {id}");
            let id_text = id.to_string();
            let edit_state = st.clone();
            let delete_state = st.clone();
            row_nodes.push(rsx! {
                tr { "data-testid": row_testid.as_str(),
                    td { "{id_text}" }
                    td { "{code}" }
                    td { "{label}" }
                    td { "{hooks_text}" }
                    td { "{description}" }
                    td {
                        button {
                            class: "admin-btn",
                            "type": "button",
                            "data-testid": edit_testid.as_str(),
                            "aria-label": edit_label.as_str(),
                            disabled: busy,
                            onclick: move |_: tairitsu_vdom::MouseEvent| open_edit(&edit_state, id),
                            "编辑"
                        }
                        button {
                            class: "admin-btn",
                            "type": "button",
                            "data-testid": delete_testid.as_str(),
                            "aria-label": delete_label.as_str(),
                            disabled: busy,
                            onclick: move |_: tairitsu_vdom::MouseEvent| open_delete(&delete_state, id),
                            "删除"
                        }
                    }
                }
            });
        }
    }

    let table = match &load_state {
        None => rsx! {
            p { "role": "status", "正在加载效果…" }
        },
        Some(Err(message)) => rsx! {
            p { "role": "alert", "data-testid": "effect-load-error", {format!("加载失败：{message}，请点击刷新重试。")} }
        },
        Some(Ok(())) if row_nodes.is_empty() => rsx! {
            p { class: "empty-hint", "暂无效果，请点击新增效果。" }
        },
        Some(Ok(())) => rsx! {
            table { class: "admin-table",
                thead {
                    tr {
                        th { "ID" }
                        th { "效果标识" }
                        th { "效果类型" }
                        th { "触发时机" }
                        th { "描述" }
                        th { "操作" }
                    }
                }
                tbody { ..row_nodes }
            }
        },
    };

    let editor = if editor_open {
        editor_modal(st)
    } else {
        VNode::empty()
    };
    let delete_modal = match deleting {
        Some(_) => delete_modal(st),
        None => VNode::empty(),
    };

    rsx! {
        section { class: "admin-page admin-data-page", "data-testid": "effects-page",
            // Dioxus effect_data.rs:25 同款内联样式：layout/_page.scss 把
            // .admin-page-header 设成 display:none（Dioxus 不画页头），这一页的
            // 按钮挂在页头里，要显式显示出来。
            div { class: "admin-page-header", style: "display:flex;",
                h2 { "效果管理" }
                div { class: "admin-actions", ..header_buttons }
            }
            p { class: "admin-field__help", "效果保存后，可在「技能数据」中绑定。当前支持能力阶级变化及伤害技命中后的异常状态。" }
            {page_error}
            div { class: "admin-card data-table-card",
                {table}
            }
            {editor}
            {delete_modal}
        }
    }
}

/// Dioxus `EffectChoice`：带固定 id / testid 的原生下拉。
fn choice(
    label: &str,
    value: &str,
    options: &[(&str, &str)],
    id: &'static str,
    busy: bool,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    dx::select_with_id(label, value, options, true, busy, id, on_change)
}

/// 编辑弹窗（Dioxus `EffectEditor`）。
fn editor_modal(st: &AppState) -> VNode {
    let ed = st.effect_editor.clone();
    let busy = st.effect_page.busy.get();
    let effect = draft_effect(st);
    let editing_id = ed.editing_id.get();
    let title = match editing_id {
        Some(id) => format!("编辑效果 #{id}"),
        None => "新增效果".to_string(),
    };

    let number_error = number_error(st);
    let validation: Option<String> = number_error
        .map(str::to_string)
        .or_else(|| validate(&effect).err().map(str::to_string))
        .or_else(|| editor_error(&effect).map(str::to_string));

    let hooks = ed.hooks.get();
    let hooks_value = if hooks.len() == 1 {
        hooks[0].clone()
    } else {
        hooks.join(", ")
    };
    let hook_options: Vec<(&str, &str)> = if ed.params_kind.get() == "stages_boost" {
        vec![
            ("on_after_move", "出招后（威力为 0 的变化技）"),
            ("on_hit", "命中后（威力大于 0 的伤害技）"),
        ]
    } else {
        vec![("on_hit", "命中后（威力大于 0 的伤害技）")]
    };
    let hooks_known = hook_options.iter().any(|(key, _)| *key == hooks_value);
    let mut hook_nodes: Vec<VNode> = Vec::new();
    if !hooks_known {
        hook_nodes.push(rsx! {
            p { "role": "status", {format!("已有配置：{hooks_value}。请选择当前支持的单一时机。")} }
        });
    }
    for (key, text) in hook_options.iter().copied() {
        let hook_key = key.to_string();
        let element_id = format!("effect-hook-{key}");
        let checked = hooks_value == *key;
        let hook_state = st.clone();
        hook_nodes.push(rsx! {
            label {
                input {
                    "type": "radio",
                    name: "effect-hook",
                    id: element_id.as_str(),
                    "data-testid": element_id.as_str(),
                    checked: checked,
                    disabled: busy,
                    onchange: move |_: tairitsu_vdom::ChangeEvent| {
                        hook_state.effect_editor.hooks.inner().set(vec![hook_key.clone()]);
                        crate::request_remount();
                    },
                }
                "{text}"
            }
        });
    }

    let params_kind = ed.params_kind.get();
    let params_nodes: Vec<VNode> = match params_kind.as_str() {
        "stages_boost" => {
            let stat_state = st.clone();
            let target_state = st.clone();
            let stages_state = st.clone();
            let stages_value = ed.stages_input.get();
            vec![
                choice(
                    "能力",
                    &ed.stat.get(),
                    EFFECT_STATS,
                    "effect-stat",
                    busy,
                    move |value| {
                        stat_state.effect_editor.stat.inner().set(value);
                        crate::request_remount();
                    },
                ),
                rsx! {
                    div { class: "admin-field",
                        label { class: "admin-field__label", "变化阶级（-6 至 6，不能为 0）" }
                        input {
                            class: "admin-input",
                            id: "effect-stages",
                            "data-testid": "effect-stages",
                            "type": "number",
                            min: "-6",
                            max: "6",
                            step: "1",
                            value: stages_value.as_str(),
                            disabled: busy,
                            oninput: move |event: tairitsu_vdom::InputEvent| {
                                if let Ok(value) = event.value.trim().parse::<i8>() {
                                    stages_state.effect_editor.stages_input.inner().set(value.to_string());
                                } else {
                                    stages_state.effect_editor.stages_input.inner().set(event.value.clone());
                                }
                                crate::request_remount();
                            },
                        }
                    }
                },
                choice(
                    "目标",
                    &ed.target.get(),
                    &[("self", "自己"), ("opponent", "对手")],
                    "effect-target",
                    busy,
                    move |value| {
                        target_state.effect_editor.target.inner().set(value);
                        crate::request_remount();
                    },
                ),
            ]
        }
        "status_inflict" => {
            let status_state = st.clone();
            let chance_state = st.clone();
            let chance_value = ed.chance_input.get();
            let statuses: Vec<(&str, &str)> = EFFECT_STATUSES
                .iter()
                .copied()
                .filter(|(key, _)| *key != "confusion")
                .collect();
            vec![
                choice(
                    "异常状态",
                    &ed.status.get(),
                    &statuses,
                    "effect-status",
                    busy,
                    move |value| {
                        status_state.effect_editor.status.inner().set(value);
                        crate::request_remount();
                    },
                ),
                rsx! {
                    div { class: "admin-field",
                        label { class: "admin-field__label", "触发概率（%）" }
                        input {
                            class: "admin-input",
                            id: "effect-chance",
                            "data-testid": "effect-chance",
                            "type": "number",
                            min: "0",
                            max: "100",
                            value: chance_value.as_str(),
                            disabled: busy,
                            oninput: move |event: tairitsu_vdom::InputEvent| {
                                if let Ok(value) = event.value.trim().parse::<u8>() {
                                    chance_state.effect_editor.chance_input.inner().set(value.to_string());
                                } else {
                                    chance_state.effect_editor.chance_input.inner().set(event.value.clone());
                                }
                                crate::request_remount();
                            },
                        }
                    }
                },
                rsx! {
                    p { class: "admin-field__help", "需要威力大于 0 的伤害技；命中后对对手施加状态，已有异常状态时不会覆盖。" }
                },
            ]
        }
        _ => {
            let raw = ed.unsupported_json.get();
            vec![rsx! {
                div {
                    p { "role": "alert", "此模板包含尚未支持的配置，原始数据已保留。请选择已支持的效果类型后再保存。" }
                    pre { "{raw}" }
                }
            }]
        }
    };

    let code_state = st.clone();
    let code_value = ed.code.get();
    let desc_state = st.clone();
    let desc_value = ed.description.get();
    let version_state = st.clone();
    let version_value = ed.version_input.get();
    let basic = dx::form_section(
        "基本信息",
        vec![
            dx::row2(
                rsx! {
                    div { class: "admin-field",
                        label { class: "admin-field__label", "效果标识" }
                        input {
                            class: "admin-input",
                            id: "effect-code",
                            "data-testid": "effect-code",
                            "type": "text",
                            maxlength: "40",
                            value: code_value.as_str(),
                            disabled: busy,
                            oninput: move |event: tairitsu_vdom::InputEvent| {
                                code_state.effect_editor.code.inner().set(event.value.clone());
                                crate::request_remount();
                            },
                        }
                    }
                },
                choice(
                    "来源",
                    &ed.kind.get(),
                    &[("move", "招式")],
                    "effect-kind",
                    busy,
                    {
                        let kind_state = st.clone();
                        move |value| {
                            kind_state.effect_editor.kind.inner().set(value);
                            crate::request_remount();
                        }
                    },
                ),
            ),
            rsx! {
                div { class: "admin-field",
                    label { class: "admin-field__label", "描述" }
                    textarea {
                        class: "admin-textarea",
                        id: "effect-description",
                        "data-testid": "effect-description",
                        rows: "2",
                        maxlength: "255",
                        value: desc_value.as_str(),
                        disabled: busy,
                        oninput: move |event: tairitsu_vdom::InputEvent| {
                            desc_state.effect_editor.description.inner().set(event.value.clone());
                            crate::request_remount();
                        },
                    }
                }
            },
            rsx! {
                div { class: "admin-field",
                    label { class: "admin-field__label", "版本" }
                    input {
                        class: "admin-input",
                        id: "effect-version",
                        "data-testid": "effect-version",
                        "type": "number",
                        min: "1",
                        value: version_value.as_str(),
                        disabled: busy,
                        oninput: move |event: tairitsu_vdom::InputEvent| {
                            version_state.effect_editor.version_input.inner().set(event.value.clone());
                            crate::request_remount();
                        },
                    }
                }
            },
        ],
    );

    let type_state = st.clone();
    let mut settings_nodes: Vec<VNode> = vec![
        dx::select_with_id(
            "效果类型",
            params_code(&parse_params(effect.get("params").unwrap_or(&Value::Null))),
            &[
                ("stages_boost", "能力阶级变化"),
                ("status_inflict", "附加异常状态"),
            ],
            true,
            busy,
            "effect-type",
            move |value| {
                // 切换模板 = 换一套默认参数与触发时机（Dioxus 同）。
                let ed = type_state.effect_editor.clone();
                if value == "status_inflict" {
                    ed.params_kind.inner().set("status_inflict".to_string());
                    ed.status.inner().set("burn".to_string());
                    ed.chance_input.inner().set("100".to_string());
                    ed.hooks.inner().set(vec!["on_hit".to_string()]);
                } else {
                    ed.params_kind.inner().set("stages_boost".to_string());
                    ed.stages_input.inner().set("1".to_string());
                    ed.hooks.inner().set(vec!["on_after_move".to_string()]);
                }
                crate::request_remount();
            },
        ),
        rsx! {
            fieldset { class: "admin-field",
                legend { class: "admin-field__label", "触发时机" }
                ..hook_nodes
            }
        },
    ];
    settings_nodes.extend(params_nodes);
    let settings = dx::form_section("效果设置", settings_nodes);

    let error_node = match ed.error.get() {
        Some(message) => rsx! {
            p { "role": "alert", "data-testid": "effect-error", "{message}" }
        },
        None => match &validation {
            Some(message) => rsx! {
                p { "role": "status", "data-testid": "effect-validation", "{message}" }
            },
            None => VNode::empty(),
        },
    };

    let cancel_state = st.clone();
    let save_state = st.clone();
    let close_state = st.clone();
    let save_disabled = busy || validation.is_some();
    let actions = dx::form_actions(
        Vec::new(),
        vec![
            hk::btn("取消", "", busy, Some("effect-cancel"), move || {
                close_editor(&cancel_state)
            }),
            hk::btn(
                "保存效果",
                "admin-btn--primary",
                save_disabled,
                Some("effect-save"),
                move || save(&save_state),
            ),
        ],
    );

    let body = rsx! {
        div { class: "admin-form-editor", "data-testid": "effect-editor",
            ..vec![basic, settings, error_node, actions]
        }
    };
    dx::action_modal(
        &title,
        false,
        std::rc::Rc::new(move || close_editor(&close_state)),
        body,
    )
}

/// 删除确认（Dioxus `deleting` 分支）。
fn delete_modal(st: &AppState) -> VNode {
    let page = st.effect_page.clone();
    let busy = page.busy.get();
    let code = page
        .deleting
        .get()
        .map(|row| json_str(&row, "code"))
        .unwrap_or_default();
    let id = page
        .deleting
        .get()
        .map(|row| json_u64(&row, "id"))
        .unwrap_or(0);
    let title = format!("删除效果 #{id}");
    let error_node = match page.delete_error.get() {
        Some(message) => rsx! {
            p { "role": "alert", "data-testid": "effect-delete-error", "{message}" }
        },
        None => VNode::empty(),
    };
    let cancel_state = st.clone();
    let confirm_state = st.clone();
    let close_state = st.clone();
    let body = rsx! {
        div {
            p { {format!("确定删除「{code}」？正在被技能引用的效果需要先解除绑定。")} }
            {error_node}
            {dx::form_actions(
                Vec::new(),
                vec![
                    hk::btn("取消", "", busy, Some("effect-cancel"), move || {
                        cancel_state.effect_page.deleting.inner().set(None);
                        crate::request_remount();
                    }),
                    hk::btn("确认删除", "admin-btn--primary", busy, Some("effect-confirm-delete"), move || {
                        confirm_delete(&confirm_state)
                    }),
                ],
            )}
        }
    };
    dx::action_modal(
        &title,
        false,
        std::rc::Rc::new(move || close_delete(&close_state)),
        body,
    )
}
