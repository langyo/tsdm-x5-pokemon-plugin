//! 用户数据页：用户表 + 下钻弹窗（对齐 Dioxus `pages/user_data.rs` 与
//! `components/user_grant.rs`）。
//!
//! 点一行用户打开「用户 #N 的附属数据」：元数据编辑器、宠物 / 物品两张实例表
//! （各带标签页与「刷新」「给予」），实例可点开编辑、放生 / 删除（带确认）。
//! 发放宠物 / 物品是两步向导：先按名称搜类型，再配置属性或数量。
//!
//! 附属数据的请求归属（Dioxus `RelatedContext`）：每一轮请求带 `uid` 与
//! `generation` 代号——关掉弹窗或换人都会让代号递增，旧请求回来时对不上
//! 就整包丢弃；`owns_busy` 记着全局忙状态是不是这一轮自己拉起的。
//!
//! 浏览器回归（`admin-actions.cjs` 的 user-* 五条）按 Dioxus 的类名与文案
//! 定位：`.admin-table--user-item-info`、`.admin-modal-section--user-meta`、
//! `.admin-confirm-dialog .admin-form-actions .admin-btn--danger`、向导标题
//! 「给予物品给用户 #N」与占位「输入物品名称搜索...」。

use std::rc::Rc;

use serde_json::{json, Value};
use tairitsu_macros::rsx;
use tairitsu_vdom::{VNode, VText};

use crate::app_state::AppState;
use crate::hk::{self, IconBtnSize};
use crate::lucide::LucideIcon;
use crate::state::{GrantPokeDraft, ToastKind, USER_SPEC};

// ---------------------------------------------------------------------------
// 小工具
// ---------------------------------------------------------------------------

fn json_str(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string()
}

fn json_u64(v: &Value, key: &str) -> u64 {
    v.get(key)
        .and_then(|x| x.as_u64())
        .or_else(|| {
            v.get(key)
                .and_then(|x| x.as_str())
                .and_then(|s| s.parse().ok())
        })
        .unwrap_or(0)
}

fn json_bool(v: &Value, key: &str) -> bool {
    v.get(key).and_then(|x| x.as_bool()).unwrap_or(false)
}

fn json_arr_len(v: &Value, key: &str) -> usize {
    v.get(key)
        .and_then(|x| x.as_array())
        .map(|a| a.len())
        .unwrap_or(0)
}

fn push_toast(kind: ToastKind, message: String) {
    crate::state::push_toast(kind, message);
}

/// 宠物标签页（all / bag / store）：背包页含「正在跟随」。
const PM_TABS: &[(&str, &str)] = &[("all", "全部"), ("bag", "背包"), ("store", "仓库")];

fn pm_tab_matches(tab: &str, site: &str) -> bool {
    match tab {
        "bag" => site == "bag" || site == "header",
        "store" => site == "store",
        _ => true,
    }
}

/// 物品标签页：按类型的 tag 种类过滤。
const ITEM_TABS: &[(&str, &str)] = &[
    ("all", "全部"),
    ("drug", "药品"),
    ("ball", "宠物球"),
    ("evolution", "升级素材"),
    ("enhance", "强化道具"),
    ("armor", "装备"),
    ("special", "特殊物品"),
];

fn item_tab_matches(tab: &str, tag_kind: &str) -> bool {
    tab == "all" || tab == tag_kind
}

/// `tag` 的种类：`{"ball": 3}` → `ball`；裸字符串（translator 也认）原样。
fn tag_kind(tag: &Value) -> String {
    match tag {
        Value::String(s) => s.clone(),
        Value::Object(map) => map.keys().next().cloned().unwrap_or_default(),
        _ => String::new(),
    }
}

const SEX_OPTIONS: &[(&str, &str)] = &[
    ("male", "雄性"),
    ("female", "雌性"),
    ("unknown", "未知性别"),
];

const SITE_OPTIONS: &[(&str, &str)] = &[
    ("header", "正在直接跟随玩家"),
    ("bag", "位于背包"),
    ("store", "位于仓库"),
    ("hospital", "正在医院接受治疗"),
];

const STATUS_OPTIONS: &[(&str, &str)] = &[
    ("critical", "濒危"),
    ("normal", "正常"),
    ("sick1", "生病阶段一"),
    ("sick2", "生病阶段二"),
    ("sick3", "生病阶段三"),
    ("hungry1", "饥饿阶段一"),
    ("hungry2", "饥饿阶段二"),
    ("tired", "疲惫"),
    ("excited1", "兴奋阶段一"),
    ("excited2", "兴奋阶段二"),
    ("excited3", "兴奋阶段三"),
    ("hurt", "受伤"),
    ("happy1", "快乐阶段一"),
    ("happy2", "快乐阶段二"),
    ("happy3", "快乐阶段三"),
    ("shock", "惊慌"),
    ("self_love1", "自恋阶段一"),
    ("self_love2", "自恋阶段二"),
    ("angry1", "愤怒阶段一"),
    ("angry2", "愤怒阶段二"),
    ("dead", "虚弱阶段一"),
    ("weak2", "虚弱阶段二"),
    ("weak3", "虚弱阶段三"),
];

const STAT_KEYS: [&str; 6] = [
    "hit_points",
    "attack",
    "defense",
    "special_attack",
    "special_defense",
    "speed",
];

const STAT_LABELS: [&str; 6] = ["HP", "攻击", "防御", "特攻", "特防", "速度"];

// ---------------------------------------------------------------------------
// 随机个体值
// ---------------------------------------------------------------------------
// Dioxus 版用 getrandom；tairitsu 组件没有接 WASI random / crypto（glue 不
// 提供，见 plugin/wasm/glue），这里用帧时间戳做种子的 xorshift64——不是
// 密码学随机，但足够让两次发放的个体值不同。帧时间戳由 lib.rs 的 rAF
// 回调喂进来（每次渲染都有）。

thread_local! {
    static RNG_STATE: std::cell::Cell<u64> =
        const { std::cell::Cell::new(0x9E37_79B9_7F4A_7C15) };
}

/// 记一帧的时间戳（lib.rs 的 rAF 回调），作为随机种子。
pub fn note_frame_time(ts: f64) {
    let bits = ts.to_bits();
    if bits != 0 {
        RNG_STATE.with(|state| state.set(bits ^ 0xD1B5_4A32_D192_ED03));
    }
}

fn random_u64() -> u64 {
    RNG_STATE.with(|state| {
        let mut x = state.get() | 1;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        state.set(x);
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    })
}

fn random_below(bound: u64) -> u64 {
    random_u64() % bound.max(1)
}

/// 档位（1 = E .. 8 = SS+）进入该档所需的最低总个体值（`utils` 的
/// `QUALITY_THRESHOLDS`）。
const QUALITY_THRESHOLDS: [u64; 8] = [0, 10, 70, 100, 120, 150, 170, 186];

const QUALITY_GRADES: [&str; 8] = ["E", "D", "C", "B", "A", "S", "SS", "SS+"];

/// 档位的总个体值区间（含端点）。
fn rank_range(rank: u8) -> (u64, u64) {
    if rank == 0 || rank as usize > QUALITY_THRESHOLDS.len() {
        return (0, 186);
    }
    let minimum = QUALITY_THRESHOLDS[(rank - 1) as usize];
    let maximum = if rank as usize == QUALITY_THRESHOLDS.len() {
        186
    } else {
        QUALITY_THRESHOLDS[rank as usize] - 1
    };
    (minimum, maximum)
}

/// 掷出一组落在指定品质档位内的六项个体值（`utils::roll_for_rank` 的
/// JSON 版：定和分配 + 随机搬移）。
fn roll_for_rank(rank: u8) -> Value {
    let rank = rank.clamp(1, 8);
    let (minimum, maximum) = rank_range(rank);
    let target = minimum + random_below(maximum - minimum + 1);
    let base = target / 6;
    let remainder = (target % 6) as usize;
    let mut values = [base; 6];
    for value in values.iter_mut().take(remainder) {
        *value += 1;
    }
    for _ in 0..24 {
        let from = random_below(6) as usize;
        let to = random_below(6) as usize;
        if from == to {
            continue;
        }
        let delta = 1 + random_below(4);
        if values[from] < delta || values[to] + delta > 31 {
            continue;
        }
        values[from] -= delta;
        values[to] += delta;
    }
    attributes_json(values)
}

fn random_ivs() -> Value {
    attributes_json(std::array::from_fn(|_| random_below(32)))
}

fn attributes_json(values: [u64; 6]) -> Value {
    json!({
        "hit_points": values[0],
        "attack": values[1],
        "defense": values[2],
        "special_attack": values[3],
        "special_defense": values[4],
        "speed": values[5],
    })
}

// ---------------------------------------------------------------------------
// 附属数据的请求归属（Dioxus RelatedContext / RelatedRequest）
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct RelatedRequest {
    uid: u64,
    generation: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum RelatedLoad {
    All,
    Pokemon,
    Items,
}

impl RelatedRequest {
    /// 弹窗还开着、且还是这一轮（没关过、没换人）。
    fn is_current(self, st: &AppState) -> bool {
        st.drill.uid.get() == Some(self.uid) && st.drill.generation.get() == self.generation
    }

    /// 收尾：是这一轮的话放掉全局忙。
    fn finish(self, st: &AppState) {
        if self.is_current(st) {
            st.drill.owns_busy.inner().set(false);
            st.set_busy(false);
        }
        crate::request_remount();
    }
}

/// 开始一轮附属数据请求：忙着或不属于当前用户就不发。
fn begin(st: &AppState, uid: u64) -> Option<RelatedRequest> {
    if st.busy.get() || st.drill.uid.get() != Some(uid) {
        return None;
    }
    let generation = st.drill.generation.get() + 1;
    st.drill.generation.inner().set(generation);
    st.drill.owns_busy.inner().set(true);
    st.set_busy(true);
    Some(RelatedRequest { uid, generation })
}

/// 作废在途请求：代号递增；忙状态是自己拉起的就顺手放掉。
fn cancel(st: &AppState) {
    let d = st.drill.clone();
    let generation = d.generation.get() + 1;
    d.generation.inner().set(generation);
    if d.owns_busy.get() {
        d.owns_busy.inner().set(false);
        st.set_busy(false);
    }
}

/// 拉某用户的附属数据（Dioxus `load_user_related`）。
fn load_related(st: &AppState, uid: u64, kind: RelatedLoad) {
    let Some(request) = begin(st, uid) else {
        return;
    };
    load(st.clone(), request, kind);
}

/// 先宠物后物品（顺序与 Dioxus 一致：宠物请求挂着时物品请求不会发出），
/// 两包都回来后再整包落地——中途换人就整包丢弃。
fn load(st: AppState, request: RelatedRequest, kind: RelatedLoad) {
    let with_pokemon = matches!(kind, RelatedLoad::All | RelatedLoad::Pokemon);
    let with_items = matches!(kind, RelatedLoad::All | RelatedLoad::Items);
    let count = if matches!(kind, RelatedLoad::All) {
        200
    } else {
        1000
    };
    if with_pokemon {
        let st_after_pokemon = st.clone();
        crate::api::list_user_instances(
            "pokemon_info",
            request.uid,
            count,
            Box::new(move |pokemon| {
                if with_items {
                    let st_after_items = st_after_pokemon.clone();
                    crate::api::list_user_instances(
                        "item_info",
                        request.uid,
                        count,
                        Box::new(move |items| {
                            finish_load(&st_after_items, request, Some(pokemon), Some(items));
                        }),
                    );
                } else {
                    finish_load(&st_after_pokemon, request, Some(pokemon), None);
                }
            }),
        );
    } else {
        crate::api::list_user_instances(
            "item_info",
            request.uid,
            count,
            Box::new(move |items| finish_load(&st, request, None, Some(items))),
        );
    }
}

fn finish_load(
    st: &AppState,
    request: RelatedRequest,
    pokemon: Option<Result<Vec<Value>, String>>,
    items: Option<Result<Vec<Value>, String>>,
) {
    if !request.is_current(st) {
        return;
    }
    if let Some(Err(error)) = &pokemon {
        push_toast(ToastKind::Error, format!("加载 PokemonInfo 失败: {error}"));
        request.finish(st);
        return;
    }
    if let Some(Err(error)) = &items {
        push_toast(ToastKind::Error, format!("加载 ItemInfo 失败: {error}"));
        request.finish(st);
        return;
    }
    if let Some(Ok(rows)) = pokemon {
        st.drill.pm_rows.inner().set(rows);
    }
    if let Some(Ok(rows)) = items {
        st.drill.item_rows.inner().set(rows);
    }
    push_toast(
        ToastKind::Info,
        format!("用户 #{} 的附属数据已加载", request.uid),
    );
    request.finish(st);
}

/// 实例的 owner 必须是当前下钻的用户，否则不发请求（Dioxus
/// `valid_related_owner`）。
fn valid_related_owner(uid: u64, owner: u64) -> bool {
    if owner != uid {
        push_toast(
            ToastKind::Error,
            "数据不属于当前用户，请关闭后重新加载".to_string(),
        );
        return false;
    }
    true
}

// ---------------------------------------------------------------------------
// 打开 / 关闭
// ---------------------------------------------------------------------------

/// 点用户行：记下当前用户与其元数据草稿，拉附属数据。
pub fn open_drill(st: &AppState, uid: u64) {
    if st.busy.get() {
        return;
    }
    let d = st.drill.clone();
    d.uid.inner().set(Some(uid));
    let draft = st
        .user
        .rows
        .get()
        .into_iter()
        .find(|row| json_u64(row, "id") == uid);
    d.user_draft.inner().set(draft);
    crate::request_remount();
    load_related(st, uid, RelatedLoad::All);
}

/// 关下钻弹窗：别的请求占着忙状态时关不掉；关掉就作废在途请求、清空
/// 所有编辑器 / 确认 / 向导（Dioxus `on_close`）。
pub fn close_drill(st: &AppState) {
    let d = st.drill.clone();
    if st.busy.get() && !d.owns_busy.get() {
        return;
    }
    cancel(st);
    d.uid.inner().set(None);
    d.user_draft.inner().set(None);
    d.meta_err.inner().set(None);
    d.pm_rows.inner().set(Vec::new());
    d.item_rows.inner().set(Vec::new());
    d.pm_draft.inner().set(None);
    d.item_draft.inner().set(None);
    d.release_pm.inner().set(None);
    d.delete_item.inner().set(None);
    st.grant.show_pokemon.inner().set(false);
    st.grant.show_item.inner().set(false);
    crate::request_remount();
}

/// 目录（种族名 / 物品类型名）只拉一次；页面每次重挂都会问一句。
fn ensure_catalogs(st: &AppState) {
    let d = st.drill.clone();
    if d.catalog_loaded.get() || d.catalog_loading.get() {
        return;
    }
    d.catalog_loading.inner().set(true);
    let st = st.clone();
    crate::api::list_entity(
        "pokemon_type",
        0,
        500,
        Box::new(move |result| {
            if let Ok(rows) = result {
                let catalog: Vec<(u64, String)> = rows
                    .iter()
                    .map(|row| (json_u64(row, "id"), json_str(row, "name")))
                    .collect();
                st.drill.pm_catalog.inner().set(catalog);
            }
            let st = st.clone();
            crate::api::list_entity(
                "item_type",
                0,
                1000,
                Box::new(move |result| {
                    if let Ok(rows) = result {
                        let catalog: Vec<(u64, String, String)> = rows
                            .iter()
                            .map(|row| {
                                (
                                    json_u64(row, "id"),
                                    json_str(row, "name"),
                                    row.get("tag").map(tag_kind).unwrap_or_default(),
                                )
                            })
                            .collect();
                        st.drill.item_catalog.inner().set(catalog);
                    }
                    st.drill.catalog_loading.inner().set(false);
                    st.drill.catalog_loaded.inner().set(true);
                    crate::request_remount();
                }),
            );
        }),
    );
}

fn species_name(st: &AppState, type_id: u64) -> String {
    st.drill
        .pm_catalog
        .get()
        .into_iter()
        .find(|(id, _)| *id == type_id)
        .map(|(_, name)| name)
        .unwrap_or_else(|| "未知".to_string())
}

fn item_type(st: &AppState, type_id: u64) -> Option<(String, String)> {
    st.drill
        .item_catalog
        .get()
        .into_iter()
        .find(|(id, _, _)| *id == type_id)
        .map(|(_, name, kind)| (name, kind))
}

// ---------------------------------------------------------------------------
// 保存 / 放生 / 删除
// ---------------------------------------------------------------------------

/// 保存用户元数据：成功后按返回值更新用户表那一行与草稿（Dioxus
/// `save_user_meta`）。旧请求回来时对不上代号就整包丢弃——后发先至的
/// 新保存不会被旧响应盖掉。
fn save_user_meta(st: &AppState, uid: u64, data: Value) {
    if !valid_related_owner(uid, json_u64(&data, "id")) {
        return;
    }
    let Some(request) = begin(st, uid) else {
        return;
    };
    let st = st.clone();
    crate::api::set_entity(
        "user_info",
        data.to_string(),
        Box::new(move |result| {
            match result {
                Ok(saved) => {
                    if request.is_current(&st) {
                        let id = json_u64(&saved, "id");
                        let mut rows = st.user.rows.get();
                        if let Some(row) = rows.iter_mut().find(|row| json_u64(row, "id") == id) {
                            *row = saved.clone();
                        }
                        st.user.rows.inner().set(rows);
                        st.drill.user_draft.inner().set(Some(saved));
                        push_toast(ToastKind::Success, format!("用户 #{id} 信息已更新"));
                    }
                }
                Err(error) => {
                    if request.is_current(&st) {
                        st.drill.meta_err.inner().set(Some(error.clone()));
                        push_toast(ToastKind::Error, format!("保存用户信息失败: {error}"));
                    }
                }
            }
            request.finish(&st);
        }),
    );
}

/// 保存宠物 / 物品实例：成功后关编辑器并刷新附属数据（Dioxus
/// `save_user_pokemon_info` / `save_user_item_info`）。
fn save_instance(st: &AppState, uid: u64, data: Value, pokemon: bool) {
    if !valid_related_owner(uid, json_u64(&data, "owner")) {
        return;
    }
    let Some(request) = begin(st, uid) else {
        return;
    };
    let id = json_u64(&data, "id");
    let noun = if pokemon { "宠物" } else { "物品" };
    let st = st.clone();
    crate::api::set_entity(
        if pokemon { "pokemon_info" } else { "item_info" },
        data.to_string(),
        Box::new(move |result| {
            if !request.is_current(&st) {
                return;
            }
            match result {
                Ok(_) => {
                    if pokemon {
                        st.drill.pm_draft.inner().set(None);
                    } else {
                        st.drill.item_draft.inner().set(None);
                    }
                    push_toast(ToastKind::Success, format!("{noun} #{id} 已更新"));
                    load(st.clone(), request, RelatedLoad::All);
                }
                Err(error) => {
                    if pokemon {
                        st.drill.pm_err.inner().set(Some(error.clone()));
                    } else {
                        st.drill.item_err.inner().set(Some(error.clone()));
                    }
                    push_toast(ToastKind::Error, format!("保存{noun}失败: {error}"));
                    request.finish(&st);
                }
            }
        }),
    );
}

/// 放生宠物（Dioxus `release_user_pokemon`）：返回是否已发出。
fn release_pokemon(st: &AppState, uid: u64, data: Value) -> bool {
    if !valid_related_owner(uid, json_u64(&data, "owner")) {
        return false;
    }
    let Some(request) = begin(st, uid) else {
        return false;
    };
    let id = json_u64(&data, "id");
    let st = st.clone();
    crate::api::delete_entity(
        "pokemon_info",
        id,
        Box::new(move |result| {
            if !request.is_current(&st) {
                return;
            }
            match result {
                Ok(()) => {
                    push_toast(ToastKind::Success, format!("宠物 #{id} 已放生"));
                    load(st.clone(), request, RelatedLoad::All);
                }
                Err(error) => {
                    push_toast(ToastKind::Error, format!("放生宠物失败: {error}"));
                    request.finish(&st);
                }
            }
        }),
    );
    true
}

/// 删除物品（Dioxus `delete_user_item`）：删满持有数就删记录，否则减数。
fn delete_item(st: &AppState, uid: u64, data: Value, count: u64) -> bool {
    if !valid_related_owner(uid, json_u64(&data, "owner")) {
        return false;
    }
    let Some(request) = begin(st, uid) else {
        return false;
    };
    let id = json_u64(&data, "id");
    let have = json_u64(&data, "count");
    let st = st.clone();
    if count >= have {
        crate::api::delete_entity(
            "item_info",
            id,
            Box::new(move |result| {
                let mapped = result.map(|()| format!("物品 #{id} 已完全删除"));
                after_delete(&st, request, mapped);
            }),
        );
    } else {
        let mut updated = data;
        if let Some(obj) = updated.as_object_mut() {
            obj.insert("count".to_string(), json!(have - count));
        }
        crate::api::set_entity(
            "item_info",
            updated.to_string(),
            Box::new(move |result| {
                let mapped = result.map(|saved| {
                    format!(
                        "物品 #{} 数量已减少 {}，剩余 {}",
                        json_u64(&saved, "id"),
                        count,
                        json_u64(&saved, "count")
                    )
                });
                after_delete(&st, request, mapped);
            }),
        );
    }
    true
}

fn after_delete(st: &AppState, request: RelatedRequest, result: Result<String, String>) {
    if !request.is_current(st) {
        return;
    }
    match result {
        Ok(message) => {
            push_toast(ToastKind::Success, message);
            load(st.clone(), request, RelatedLoad::All);
        }
        Err(error) => {
            push_toast(ToastKind::Error, format!("删除物品失败: {error}"));
            request.finish(st);
        }
    }
}

// ---------------------------------------------------------------------------
// 草稿编辑
// ---------------------------------------------------------------------------

fn pm_update(st: &AppState, edit: impl FnOnce(&mut Value)) {
    let d = st.drill.clone();
    if let Some(mut draft) = d.pm_draft.get() {
        edit(&mut draft);
        d.pm_draft.inner().set(Some(draft));
    }
    crate::request_remount();
}

fn set_pm_text(st: &AppState, key: &'static str, value: String) {
    pm_update(st, |draft| {
        if let Some(obj) = draft.as_object_mut() {
            obj.insert(key.to_string(), Value::String(value.clone()));
        }
    });
}

fn set_pm_number(st: &AppState, key: &'static str, value: u64) {
    pm_update(st, |draft| {
        if let Some(obj) = draft.as_object_mut() {
            obj.insert(key.to_string(), json!(value));
        }
    });
}

fn set_pm_bool(st: &AppState, key: &'static str, value: bool) {
    pm_update(st, |draft| {
        if let Some(obj) = draft.as_object_mut() {
            obj.insert(key.to_string(), Value::Bool(value));
        }
    });
}

/// 六项属性（`statistic` / `base_points`）里的一项。
fn set_pm_attr(st: &AppState, group: &'static str, index: usize, value: u64) {
    pm_update(st, |draft| {
        let key = STAT_KEYS[index];
        if let Some(attrs) = draft.get_mut(group).and_then(|g| g.as_object_mut()) {
            attrs.insert(key.to_string(), json!(value));
        }
    });
}

fn pm_attr(draft: &Value, group: &str, index: usize) -> u64 {
    draft
        .get(group)
        .and_then(|g| g.get(STAT_KEYS[index]))
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
}

fn item_update(st: &AppState, edit: impl FnOnce(&mut Value)) {
    let d = st.drill.clone();
    if let Some(mut draft) = d.item_draft.get() {
        edit(&mut draft);
        d.item_draft.inner().set(Some(draft));
    }
    crate::request_remount();
}

fn meta_update(st: &AppState, edit: impl FnOnce(&mut Value)) {
    let d = st.drill.clone();
    if let Some(mut draft) = d.user_draft.get() {
        edit(&mut draft);
        d.user_draft.inner().set(Some(draft));
    }
    crate::request_remount();
}

fn set_meta_number(st: &AppState, key: &'static str, value: u64) {
    meta_update(st, |draft| {
        if let Some(obj) = draft.as_object_mut() {
            obj.insert(key.to_string(), json!(value));
        }
    });
}

fn poke_update(st: &AppState, edit: impl FnOnce(&mut GrantPokeDraft)) {
    let g = st.grant.clone();
    let mut draft = g.poke.get();
    edit(&mut draft);
    g.poke.inner().set(draft);
    crate::request_remount();
}

// ---------------------------------------------------------------------------
// 发放向导
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum GrantKind {
    Pokemon,
    Item,
}

/// 打开向导（Dioxus：`show_grant_*.set(true)`；草稿是组件状态，随弹窗
/// 重建，这里打开时清一遍）。
fn open_grant(st: &AppState, uid: u64, kind: GrantKind) {
    reset_grant(st);
    let g = st.grant.clone();
    g.owner_uid.inner().set(uid);
    match kind {
        GrantKind::Pokemon => g.show_pokemon.inner().set(true),
        GrantKind::Item => g.show_item.inner().set(true),
    }
    crate::request_remount();
}

/// 清掉向导的步骤、草稿与搜索状态（Dioxus `on_close` 里的三行）。
fn reset_grant(st: &AppState) {
    let g = st.grant.clone();
    g.step.inner().set(0);
    g.picked_id.inner().set(None);
    g.picked_name.inner().set(String::new());
    g.poke.inner().set(GrantPokeDraft::blank());
    g.item_count.inner().set("1".to_string());
    g.results.inner().set(Vec::new());
    g.search_value.inner().set(String::new());
    g.searching.inner().set(false);
    g.search_focused.inner().set(false);
}

fn set_grant_step(st: &AppState, step: u8) {
    st.grant.step.inner().set(step);
    crate::request_remount();
}

/// 向导的关闭：请求在途时关不掉（草稿留着，Dioxus `on_close`）。
fn close_grant(st: &AppState, kind: GrantKind) {
    if st.busy.get() {
        return;
    }
    let g = st.grant.clone();
    match kind {
        GrantKind::Pokemon => g.show_pokemon.inner().set(false),
        GrantKind::Item => g.show_item.inner().set(false),
    }
    reset_grant(st);
    crate::request_remount();
}

/// 发放成功后的收尾（Dioxus `on_success`）：下钻还是这个用户才关向导并
/// 刷新附属数据。
fn grant_success(st: &AppState, uid: u64) {
    if st.drill.uid.get() != Some(uid) {
        return;
    }
    let g = st.grant.clone();
    g.show_pokemon.inner().set(false);
    g.show_item.inner().set(false);
    reset_grant(st);
    crate::request_remount();
    load_related(st, uid, RelatedLoad::All);
}

fn grant_item_submit(st: &AppState) {
    let g = st.grant.clone();
    if st.busy.get() {
        return;
    }
    let Some(type_id) = g.picked_id.get() else {
        return;
    };
    let count: u64 = g.item_count.get().trim().parse().unwrap_or(1);
    let owner = g.owner_uid.get();
    st.set_busy(true);
    let st = st.clone();
    let payload = json!({ "id": 0, "owner": owner, "type_id": type_id, "count": count });
    crate::api::insert_entity(
        "item_info",
        payload.to_string(),
        Box::new(move |result| match result {
            Ok(saved) => {
                push_toast(
                    ToastKind::Success,
                    format!(
                        "已给予物品 #{} x{}",
                        json_u64(&saved, "type_id"),
                        json_u64(&saved, "count")
                    ),
                );
                st.set_busy(false);
                grant_success(&st, owner);
            }
            Err(error) => {
                st.set_busy(false);
                push_toast(ToastKind::Error, format!("给予物品失败: {error}"));
            }
        }),
    );
}

fn grant_pokemon_submit(st: &AppState) {
    let g = st.grant.clone();
    if st.busy.get() {
        return;
    }
    let draft = g.poke.get();
    let Some(type_id) = draft.type_id else {
        return;
    };
    let owner = g.owner_uid.get();
    let name = if draft.name.trim().is_empty() {
        draft.type_name.clone()
    } else {
        draft.name.clone()
    };
    let statistic = match draft.iv_mode.as_str() {
        "quality" => roll_for_rank(draft.iv_quality.trim().parse().unwrap_or(5)),
        "manual" => attributes_json(std::array::from_fn(|i| {
            draft.ivs[i].trim().parse::<u64>().unwrap_or(0).min(31)
        })),
        _ => random_ivs(),
    };
    let payload = json!({
        "id": 0,
        "type_id": type_id,
        "owner": owner,
        "name": name,
        "site": draft.site,
        "level": draft.level.trim().parse::<u64>().unwrap_or(1),
        "experience": 0,
        "intimacy": draft.intimacy.trim().parse::<u64>().unwrap_or(50),
        "using_ball_id": 1,
        "is_shiny": draft.is_shiny,
        "status": "normal",
        "sex": draft.sex,
        "statistic": statistic,
        "base_points": attributes_json([0; 6]),
        "skills": [],
        "armor_slots_id": [null, null, null, null],
    });
    st.set_busy(true);
    let st = st.clone();
    crate::api::insert_entity(
        "pokemon_info",
        payload.to_string(),
        Box::new(move |result| match result {
            Ok(saved) => {
                push_toast(
                    ToastKind::Success,
                    format!("已给予宠物 #{}", json_u64(&saved, "id")),
                );
                st.set_busy(false);
                grant_success(&st, owner);
            }
            Err(error) => {
                st.set_busy(false);
                push_toast(ToastKind::Error, format!("给予宠物失败: {error}"));
            }
        }),
    );
}

/// 搜索框的输入：记值、防抖 300ms 后再发搜索（Dioxus `SearchBox` 的
/// `oninput`）。空输入直接清结果。
fn grant_search_input(st: &AppState, kind: GrantKind, value: String) {
    let g = st.grant.clone();
    g.search_value.inner().set(value.clone());
    let counter = g.debounce_counter.get() + 1;
    g.debounce_counter.inner().set(counter);
    if value.trim().is_empty() {
        g.results.inner().set(Vec::new());
        crate::request_remount();
        return;
    }
    update_search_position(st);
    crate::request_remount();
    let st = st.clone();
    with_timeout(
        move || {
            if st.grant.debounce_counter.get() != counter {
                return;
            }
            run_search(&st, kind, value);
        },
        300,
    );
}

fn with_timeout(run: impl FnOnce() + 'static, ms: i32) {
    use tairitsu_vdom::platform::TimerOps;
    if let Ok(platform) = tairitsu_web::WitPlatform::new() {
        platform.set_timeout(Box::new(run), ms);
    }
}

/// 量一下聚焦中的搜索框，下拉贴着它展开。hikari Modal 的面板是 fixed 后代的
/// 包含块，所以用 `track_fixed` 把矩形折算到面板坐标系（视口坐标会把下拉
/// 定位到面板外）。量的是 `:focus` 的那个输入框：`--active` 类要等下一帧
/// 渲染才落到 DOM 上，focus / input 事件里按它去量会扑空。
fn update_search_position(st: &AppState) {
    let position = st.grant.dropdown_pos.clone();
    crate::hk::track_fixed(
        ".admin-search-box__input:focus".to_string(),
        Rc::new(move |anchor| {
            position.inner().set((
                anchor.x.round() as i32,
                (anchor.y + anchor.height).round() as i32,
                anchor.width.round() as u32,
            ));
            // 输入框失焦后选择器就匹配不到了，追踪自然到头。
            true
        }),
    );
}

fn run_search(st: &AppState, kind: GrantKind, query: String) {
    let g = st.grant.clone();
    g.searching.inner().set(true);
    crate::request_remount();
    let entity = match kind {
        GrantKind::Pokemon => "pokemon_type",
        GrantKind::Item => "item_type",
    };
    let filters = json!([crate::api::filter_package("名称", "equal", &query)]).to_string();
    let st = st.clone();
    crate::api::filter_entity(
        entity,
        filters,
        Box::new(move |result| {
            let g = st.grant.clone();
            g.searching.inner().set(false);
            match result {
                Ok(rows) => {
                    let results: Vec<(u64, String)> = rows
                        .iter()
                        .map(|row| (json_u64(row, "id"), json_str(row, "name")))
                        .collect();
                    g.results.inner().set(results);
                }
                Err(error) => {
                    g.results.inner().set(Vec::new());
                    push_toast(ToastKind::Error, format!("搜索失败: {error}"));
                }
            }
            crate::request_remount();
        }),
    );
}

// ---------------------------------------------------------------------------
// 渲染：页面与用户表
// ---------------------------------------------------------------------------

/// 页面入口：用户表（Dioxus 版式，行可点击）+ 下钻弹窗树。
pub fn page(st: &AppState) -> crate::shell::PageView {
    ensure_catalogs(st);
    let shape = crate::list_page::DxTableShape {
        columns: &["UID", "昵称", "胜 / 负", "金钱", "经验值", "宠物", "道具"],
        kind: "user",
        empty_hint: Some("暂无用户数据。"),
        rows: Box::new(|st: &AppState| {
            st.user
                .rows
                .get()
                .iter()
                .map(|item| user_row(st, item))
                .collect::<Vec<VNode>>()
        }),
    };
    let view = crate::list_page::dx_table_page(st, USER_SPEC, &st.user, "user", shape, None);
    let modals = drill_modals(st);
    let content = rsx! {
        div {
            ..vec![view.content, modals]
        }
    };
    crate::shell::PageView::with_actions(content, view.actions)
}

/// 用户行（Dioxus `UserRow`）：点行打开下钻。
fn user_row(st: &AppState, item: &Value) -> VNode {
    let uid = json_u64(item, "id");
    let name = json_str(item, "name");
    let record = format!(
        "{} / {}",
        json_u64(item, "win_count"),
        json_u64(item, "lose_count")
    );
    let uid_text = uid.to_string();
    let money = json_u64(item, "money").to_string();
    let experience = json_u64(item, "experience").to_string();
    let pokemon = format!("{} 只", json_arr_len(item, "pokemon_list"));
    let items = format!("{} 件", json_arr_len(item, "item_list"));
    let open_state = st.clone();
    rsx! {
        tr {
            class: "admin-table-row--clickable",
            onclick: move |_: tairitsu_vdom::MouseEvent| open_drill(&open_state, uid),
            td { "{uid_text}" }
            td { "{name}" }
            td { "{record}" }
            td { "{money}" }
            td { "{experience}" }
            td { "{pokemon}" }
            td { "{items}" }
        }
    }
}

/// 下钻弹窗树：固定七个槽位（下钻、宠物编辑、物品编辑、放生确认、删除确认、
/// 给予宠物、给予物品），没开的槽位留空——子节点位置稳定，diff 不串位。
/// 顺序即 DOM 顺序：「关闭」按钮按 .first() 取到的是下钻弹窗自己。
fn drill_modals(st: &AppState) -> VNode {
    let d = st.drill.clone();
    let Some(uid) = d.uid.get() else {
        return VNode::empty();
    };
    let slot = |open: bool, render: fn(&AppState, u64) -> VNode| -> VNode {
        if open {
            render(st, uid)
        } else {
            VNode::empty()
        }
    };
    VNode::Fragment(vec![
        drill_modal(st, uid),
        slot(d.pm_draft.get().is_some(), pokemon_editor_modal),
        slot(d.item_draft.get().is_some(), item_editor_modal),
        slot(d.release_pm.get().is_some(), release_modal),
        slot(d.delete_item.get().is_some(), delete_item_modal),
        slot(st.grant.show_pokemon.get(), grant_pokemon_modal),
        slot(st.grant.show_item.get(), grant_item_modal),
    ])
}

/// 「用户 #N 的附属数据」：元数据编辑器 + 宠物 / 物品两张表（Dioxus
/// `UserDataPage` 的 ActionModal）。
fn drill_modal(st: &AppState, uid: u64) -> VNode {
    let d = st.drill.clone();
    let title = format!("用户 #{uid} 的附属数据");
    let meta = match d.user_draft.get() {
        Some(_) => user_meta_editor(st, uid),
        None => VNode::empty(),
    };
    let close_state = st.clone();
    let body = rsx! {
        div { class: "admin-modal-tables-grid",
            {meta}
            {pokemon_section(st, uid)}
            {item_section(st, uid)}
        }
    };
    hk::action_modal(
        &title,
        true,
        Rc::new(move || close_drill(&close_state)),
        body,
    )
}

/// 宠物表区：标签页 + 「刷新」「给予」+ 实例表。
fn pokemon_section(st: &AppState, uid: u64) -> VNode {
    let d = st.drill.clone();
    let busy = st.busy.get();
    let tab = d.pm_tab.get();
    let rows = d.pm_rows.get();
    let tab_state = st.clone();
    let refresh_state = st.clone();
    let grant_state = st.clone();
    let header = rsx! {
        div { class: "admin-modal-section-header",
            {hk::tabs(
                PM_TABS,
                &tab,
                busy,
                Rc::new(move |next: &str| {
                    tab_state.drill.pm_tab.inner().set(next.to_string());
                    crate::request_remount();
                }),
            )}
            div { class: "admin-modal-actions",
                {hk::icon_button_dx(
                    LucideIcon::RotateCcw,
                    "刷新宠物列表",
                    busy,
                    IconBtnSize::ExtraSmall,
                    None,
                    move || load_related(&refresh_state, uid, RelatedLoad::Pokemon),
                )}
                {hk::icon_button_dx(
                    LucideIcon::Plus,
                    "给予宠物",
                    busy,
                    IconBtnSize::ExtraSmall,
                    None,
                    move || open_grant(&grant_state, uid, GrantKind::Pokemon),
                )}
            }
        }
    };
    let body = if rows.is_empty() {
        rsx! {
            p { class: "empty-hint", "该用户暂无宠物。" }
        }
    } else {
        let trs: Vec<VNode> = rows
            .iter()
            .filter(|info| pm_tab_matches(&tab, &json_str(info, "site")))
            .map(|info| user_pokemon_row(st, info))
            .collect();
        rsx! {
            table { class: "admin-table admin-table--user-pokemon-info",
                thead {
                    tr {
                        th { "ID" }
                        th { "种族" }
                        th { "昵称" }
                        th { "等级" }
                        th { "位置" }
                    }
                }
                tbody { ..trs }
            }
        }
    };
    // 实例表是一个滚动区（行多过 30vh 才滚）：hikari 覆盖式滚动条的轨道挂在
    // 带限高的那一层末尾。
    let scroller = hk::scroll_region(
        "admin-table-wrapper admin-table-wrapper--limited",
        "vertical",
        vec![body],
    );
    rsx! {
        div { class: "admin-modal-table-section",
            {header}
            {scroller}
        }
    }
}

/// 宠物实例行（Dioxus `UserPokemonRow`）：点行打开编辑器。
fn user_pokemon_row(st: &AppState, info: &Value) -> VNode {
    let info = info.clone();
    let id = json_u64(&info, "id").to_string();
    let type_id = json_u64(&info, "type_id");
    let species = format!("{} #{type_id}", species_name(st, type_id));
    let name = json_str(&info, "name");
    let nickname: VNode = if name.is_empty() {
        rsx! {
            em { class: "admin-text-muted", "未设定" }
        }
    } else {
        VNode::Text(VText::new(&name))
    };
    let level = json_u64(&info, "level").to_string();
    let site = json_str(&info, "site");
    let edit_state = st.clone();
    rsx! {
        tr {
            class: "admin-table-row--clickable",
            onclick: move |_: tairitsu_vdom::MouseEvent| {
                edit_state.drill.pm_draft.inner().set(Some(info.clone()));
                crate::request_remount();
            },
            td { "{id}" }
            td { "{species}" }
            td { {nickname} }
            td { "{level}" }
            td { "{site}" }
        }
    }
}

/// 物品表区（Dioxus 的物品 `admin-modal-table-section`）。
fn item_section(st: &AppState, uid: u64) -> VNode {
    let d = st.drill.clone();
    let busy = st.busy.get();
    let tab = d.item_tab.get();
    let rows = d.item_rows.get();
    let tab_state = st.clone();
    let refresh_state = st.clone();
    let grant_state = st.clone();
    let header = rsx! {
        div { class: "admin-modal-section-header",
            {hk::tabs(
                ITEM_TABS,
                &tab,
                busy,
                Rc::new(move |next: &str| {
                    tab_state.drill.item_tab.inner().set(next.to_string());
                    crate::request_remount();
                }),
            )}
            div { class: "admin-modal-actions",
                {hk::icon_button_dx(
                    LucideIcon::RotateCcw,
                    "刷新物品列表",
                    busy,
                    IconBtnSize::ExtraSmall,
                    None,
                    move || load_related(&refresh_state, uid, RelatedLoad::Items),
                )}
                {hk::icon_button_dx(
                    LucideIcon::Plus,
                    "给予物品",
                    busy,
                    IconBtnSize::ExtraSmall,
                    None,
                    move || open_grant(&grant_state, uid, GrantKind::Item),
                )}
            }
        }
    };
    let body = if rows.is_empty() {
        rsx! {
            p { class: "empty-hint", "该用户暂无物品。" }
        }
    } else {
        // 类型目录里没有的物品不画（Dioxus 同：目录用于显示名称与标签过滤）。
        let trs: Vec<VNode> = rows
            .iter()
            .filter_map(|info| {
                let kind = item_type(st, json_u64(info, "type_id"))?;
                item_tab_matches(&tab, &kind.1).then(|| user_item_row(st, info, &kind.0))
            })
            .collect();
        rsx! {
            table { class: "admin-table admin-table--user-item-info",
                thead {
                    tr {
                        th { "ID" }
                        th { "类型" }
                        th { "数量" }
                    }
                }
                tbody { ..trs }
            }
        }
    };
    // 实例表是一个滚动区（行多过 30vh 才滚）：hikari 覆盖式滚动条的轨道挂在
    // 带限高的那一层末尾。
    let scroller = hk::scroll_region(
        "admin-table-wrapper admin-table-wrapper--limited",
        "vertical",
        vec![body],
    );
    rsx! {
        div { class: "admin-modal-table-section",
            {header}
            {scroller}
        }
    }
}

/// 物品实例行（Dioxus `UserItemRow`）：点行打开编辑器。
fn user_item_row(st: &AppState, info: &Value, type_name: &str) -> VNode {
    let info = info.clone();
    let id = json_u64(&info, "id").to_string();
    let type_id = json_u64(&info, "type_id");
    let label = format!("{type_name} #{type_id}");
    let count = json_u64(&info, "count").to_string();
    let edit_state = st.clone();
    rsx! {
        tr {
            class: "admin-table-row--clickable",
            onclick: move |_: tairitsu_vdom::MouseEvent| {
                edit_state.drill.item_draft.inner().set(Some(info.clone()));
                crate::request_remount();
            },
            td { "{id}" }
            td { "{label}" }
            td { "{count}" }
        }
    }
}

/// 用户元数据编辑器（Dioxus `UserMetaEditor`，嵌在下钻弹窗里）。
fn user_meta_editor(st: &AppState, uid: u64) -> VNode {
    let d = st.drill.clone();
    let draft = d.user_draft.get().unwrap_or_default();
    let busy = st.busy.get();
    let basic = hk::section(
        "基本信息",
        vec![hk::row(
            vec![
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "金钱",
                        json_u64(&draft, "money"),
                        Some(0),
                        None,
                        None,
                        None,
                        busy,
                        make_meta_setter(st, "money"),
                    )],
                ),
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "经验值",
                        json_u64(&draft, "experience"),
                        Some(0),
                        None,
                        None,
                        None,
                        busy,
                        make_meta_setter(st, "experience"),
                    )],
                ),
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "战力等级",
                        json_u64(&draft, "strength"),
                        Some(1),
                        None,
                        None,
                        None,
                        busy,
                        make_meta_setter(st, "strength"),
                    )],
                ),
            ],
            "12px",
        )],
    );
    let record = hk::section(
        "战绩",
        vec![hk::row(
            vec![
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "胜场",
                        json_u64(&draft, "win_count"),
                        Some(0),
                        None,
                        None,
                        None,
                        busy,
                        make_meta_setter(st, "win_count"),
                    )],
                ),
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "负场",
                        json_u64(&draft, "lose_count"),
                        Some(0),
                        None,
                        None,
                        None,
                        busy,
                        make_meta_setter(st, "lose_count"),
                    )],
                ),
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "总场次",
                        json_u64(&draft, "total_battles"),
                        Some(0),
                        None,
                        None,
                        None,
                        busy,
                        make_meta_setter(st, "total_battles"),
                    )],
                ),
            ],
            "12px",
        )],
    );
    let advanced = hk::section(
        "高级属性",
        vec![hk::row(
            vec![
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "战力值",
                        json_u64(&draft, "str"),
                        Some(0),
                        None,
                        None,
                        None,
                        busy,
                        make_meta_setter(st, "str"),
                    )],
                ),
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "仓库容量",
                        json_u64(&draft, "boxnum"),
                        Some(1),
                        None,
                        None,
                        None,
                        busy,
                        make_meta_setter(st, "boxnum"),
                    )],
                ),
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "魅力值",
                        json_u64(&draft, "allure"),
                        Some(0),
                        None,
                        None,
                        None,
                        busy,
                        make_meta_setter(st, "allure"),
                    )],
                ),
            ],
            "12px",
        )],
    );
    let save_state = st.clone();
    let actions = rsx! {
        div { class: "admin-form-actions",
            div { class: "admin-form-actions__left" }
            div { class: "admin-form-actions__right",
                {hk::btn("保存用户信息", "admin-btn--primary", busy, None, move || {
                    let data = save_state.drill.user_draft.get().unwrap_or_default();
                    save_user_meta(&save_state, uid, data);
                })}
            }
        }
    };
    rsx! {
        div { class: "admin-modal-section admin-modal-section--user-meta",
            div { class: "admin-form-editor",
                ..vec![basic, record, advanced, actions]
            }
        }
    }
}

/// 元数据数字字段的写回闭包。
fn make_meta_setter(st: &AppState, key: &'static str) -> impl Fn(u64) + 'static {
    let set_state = st.clone();
    move |value: u64| set_meta_number(&set_state, key, value)
}

// ---------------------------------------------------------------------------
// 渲染：实例编辑器
// ---------------------------------------------------------------------------

/// 六项属性编辑器（Dioxus `PokemonAttributesEditor`）：两行三列。
fn attributes_editor(st: &AppState, group: &'static str, max: u64, busy: bool) -> Vec<VNode> {
    let d = st.drill.clone();
    let draft = d.pm_draft.get().unwrap_or_default();
    let mut rows: Vec<VNode> = Vec::new();
    for row in 0..2 {
        let mut cols: Vec<VNode> = Vec::new();
        for col in 0..3 {
            let index = row * 3 + col;
            let set_state = st.clone();
            cols.push(hk::col(
                4,
                vec![hk::small_number_input(
                    STAT_LABELS[index],
                    pm_attr(&draft, group, index),
                    max,
                    busy,
                    move |value: u64| set_pm_attr(&set_state, group, index, value),
                )],
            ));
        }
        rows.push(hk::row(cols, "8px"));
    }
    rows
}

/// 「编辑宠物 #N - 种族 #T」（Dioxus `EditPokemonInfoModal`）。
fn pokemon_editor_modal(st: &AppState, uid: u64) -> VNode {
    let d = st.drill.clone();
    let draft = d.pm_draft.get().unwrap_or_default();
    let busy = st.busy.get();
    let id = json_u64(&draft, "id");
    let type_id = json_u64(&draft, "type_id");
    let title = format!("编辑宠物 #{id} - {} #{type_id}", species_name(st, type_id));
    let name = json_str(&draft, "name");
    let sex = json_str(&draft, "sex");
    let site = json_str(&draft, "site");
    let status = json_str(&draft, "status");
    let shiny = json_bool(&draft, "is_shiny");
    let basic = hk::section(
        "基本信息",
        vec![
            hk::row(
                vec![
                    hk::col(
                        4,
                        vec![hk::text_input_cb("昵称", &name, "宠物昵称", busy, {
                            let set_state = st.clone();
                            move |value: String| set_pm_text(&set_state, "name", value)
                        })],
                    ),
                    hk::col(
                        4,
                        vec![hk::select_input_cb(
                            "性别",
                            &sex,
                            SEX_OPTIONS,
                            None,
                            busy,
                            {
                                let set_state = st.clone();
                                move |value: String| set_pm_text(&set_state, "sex", value)
                            },
                        )],
                    ),
                    hk::col(
                        4,
                        vec![hk::switch_input("闪光", shiny, None, busy, {
                            let set_state = st.clone();
                            move |value: bool| set_pm_bool(&set_state, "is_shiny", value)
                        })],
                    ),
                ],
                "12px",
            ),
            hk::row(
                vec![
                    hk::col(
                        6,
                        vec![hk::select_input_cb(
                            "位置",
                            &site,
                            SITE_OPTIONS,
                            None,
                            busy,
                            {
                                let set_state = st.clone();
                                move |value: String| set_pm_text(&set_state, "site", value)
                            },
                        )],
                    ),
                    hk::col(
                        6,
                        vec![hk::select_input_cb(
                            "状态",
                            &status,
                            STATUS_OPTIONS,
                            None,
                            busy,
                            {
                                let set_state = st.clone();
                                move |value: String| set_pm_text(&set_state, "status", value)
                            },
                        )],
                    ),
                ],
                "12px",
            ),
        ],
    );
    let stats = hk::section(
        "数值属性",
        vec![hk::row(
            vec![
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "等级",
                        json_u64(&draft, "level"),
                        Some(1),
                        None,
                        None,
                        None,
                        busy,
                        make_pm_setter(st, "level"),
                    )],
                ),
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "经验值",
                        json_u64(&draft, "experience"),
                        Some(0),
                        None,
                        None,
                        None,
                        busy,
                        make_pm_setter(st, "experience"),
                    )],
                ),
                hk::col(
                    4,
                    vec![hk::number_input_cb(
                        "亲密度",
                        json_u64(&draft, "intimacy"),
                        Some(0),
                        Some(100),
                        None,
                        None,
                        busy,
                        make_pm_setter(st, "intimacy"),
                    )],
                ),
            ],
            "12px",
        )],
    );
    let ivs = hk::section(
        "个体值 (0-31)",
        attributes_editor(st, "statistic", 31, busy),
    );
    let evs = hk::section(
        "努力值 (0-255)",
        attributes_editor(st, "base_points", 255, busy),
    );

    let release_state = st.clone();
    let close_state = st.clone();
    let save_state = st.clone();
    let release_draft = draft.clone();
    let save_draft = draft.clone();
    let actions = hk::form_actions(
        vec![hk::btn(
            "放生宠物",
            "admin-btn--danger",
            busy,
            None,
            move || {
                release_state.drill.pm_draft.inner().set(None);
                release_state
                    .drill
                    .release_pm
                    .inner()
                    .set(Some(release_draft.clone()));
                crate::request_remount();
            },
        )],
        vec![
            hk::btn("取消", "", busy, None, move || {
                close_state.drill.pm_draft.inner().set(None);
                crate::request_remount();
            }),
            hk::btn(
                "保存修改",
                "admin-btn--primary",
                busy,
                None,
                move || save_instance(&save_state, uid, save_draft.clone(), true),
            ),
        ],
    );
    let overlay_close = st.clone();
    let body = rsx! {
        div { class: "admin-form-editor",
            ..vec![basic, stats, ivs, evs, actions]
        }
    };
    hk::action_modal(
        &title,
        false,
        Rc::new(move || {
            overlay_close.drill.pm_draft.inner().set(None);
            crate::request_remount();
        }),
        body,
    )
}

/// 宠物实例数字字段的写回闭包。
fn make_pm_setter(st: &AppState, key: &'static str) -> impl Fn(u64) + 'static {
    let set_state = st.clone();
    move |value: u64| set_pm_number(&set_state, key, value)
}

/// 「编辑物品 #N - 类型 #T」（Dioxus `EditItemInfoModal`）。
fn item_editor_modal(st: &AppState, uid: u64) -> VNode {
    let d = st.drill.clone();
    let draft = d.item_draft.get().unwrap_or_default();
    let busy = st.busy.get();
    let id = json_u64(&draft, "id");
    let type_id = json_u64(&draft, "type_id");
    let type_name = item_type(st, type_id)
        .map(|(name, _)| name)
        .unwrap_or_else(|| "未知".to_string());
    let title = format!("编辑物品 #{id} - {type_name} #{type_id}");
    let type_field = format!("{type_name} #{type_id}");
    let count = json_u64(&draft, "count");
    let count_state = st.clone();
    let form = hk::section(
        "物品信息",
        vec![hk::row(
            vec![
                hk::col(
                    6,
                    vec![hk::text_input_cb("物品类型", &type_field, "", true, |_| {})],
                ),
                hk::col(
                    6,
                    vec![hk::number_input_cb(
                        "数量",
                        count,
                        Some(0),
                        None,
                        None,
                        None,
                        busy,
                        {
                            move |value: u64| {
                                item_update(&count_state, |draft| {
                                    if let Some(obj) = draft.as_object_mut() {
                                        obj.insert("count".to_string(), json!(value));
                                    }
                                })
                            }
                        },
                    )],
                ),
            ],
            "12px",
        )],
    );
    let delete_state = st.clone();
    let close_state = st.clone();
    let save_state = st.clone();
    let delete_draft = draft.clone();
    let save_draft = draft.clone();
    let actions = hk::form_actions(
        vec![hk::btn(
            "删除物品",
            "admin-btn--danger",
            busy,
            None,
            move || {
                let count = json_u64(&delete_draft, "count");
                delete_state.drill.item_draft.inner().set(None);
                delete_state
                    .drill
                    .delete_count
                    .inner()
                    .set(count.to_string());
                delete_state
                    .drill
                    .delete_item
                    .inner()
                    .set(Some(delete_draft.clone()));
                crate::request_remount();
            },
        )],
        vec![
            hk::btn("取消", "", busy, None, move || {
                close_state.drill.item_draft.inner().set(None);
                crate::request_remount();
            }),
            hk::btn(
                "保存修改",
                "admin-btn--primary",
                busy,
                None,
                move || save_instance(&save_state, uid, save_draft.clone(), false),
            ),
        ],
    );
    let overlay_close = st.clone();
    let body = rsx! {
        div { class: "admin-form-editor",
            ..vec![form, actions]
        }
    };
    hk::action_modal(
        &title,
        false,
        Rc::new(move || {
            overlay_close.drill.item_draft.inner().set(None);
            crate::request_remount();
        }),
        body,
    )
}

/// 放生确认（Dioxus `ReleasePokemonConfirmModal`）。
fn release_modal(st: &AppState, uid: u64) -> VNode {
    let d = st.drill.clone();
    let busy = st.busy.get();
    let info = d.release_pm.get().unwrap_or_default();
    let id = json_u64(&info, "id");
    let type_id = json_u64(&info, "type_id");
    let name = json_str(&info, "name");
    let nickname = if name.is_empty() {
        "（未命名）".to_string()
    } else {
        name
    };
    let info_text = format!(
        "宠物 #{id} {nickname} - {} #{type_id} 等级 {}",
        species_name(st, type_id),
        json_u64(&info, "level")
    );
    let confirm_state = st.clone();
    let close_state = st.clone();
    let confirm_info = info.clone();
    let body = rsx! {
        div { class: "admin-confirm-dialog",
            {hk::confirm_warning("确定要放生这只宠物吗？", info_text, "此操作不可撤销！")}
            div { class: "admin-form-actions",
                {hk::btn("取消", "", busy, None, move || {
                    close_state.drill.release_pm.inner().set(None);
                    crate::request_remount();
                })}
                {hk::btn("确认放生", "admin-btn--danger", busy, None, move || {
                    if release_pokemon(&confirm_state, uid, confirm_info.clone()) {
                        confirm_state.drill.release_pm.inner().set(None);
                        crate::request_remount();
                    }
                })}
            }
        }
    };
    let overlay_close = st.clone();
    hk::action_modal(
        "确认放生宠物",
        false,
        Rc::new(move || {
            overlay_close.drill.release_pm.inner().set(None);
            crate::request_remount();
        }),
        body,
    )
}

/// 删除物品（Dioxus `DeleteItemModal`）：数量 + 快捷操作。
fn delete_item_modal(st: &AppState, uid: u64) -> VNode {
    let d = st.drill.clone();
    let busy = st.busy.get();
    let info = d.delete_item.get().unwrap_or_default();
    let max = json_u64(&info, "count");
    let type_id = json_u64(&info, "type_id");
    let type_name = item_type(st, type_id)
        .map(|(name, _)| name)
        .unwrap_or_else(|| "未知".to_string());
    let title = format!("删除物品 - {type_name} (持有 {max} 个)");
    let current: u64 = d.delete_count.get().trim().parse().unwrap_or(0);
    let is_valid = (1..=max).contains(&current);
    let count_state = st.clone();
    let count_help = format!("最大可删除 {max} 个");
    let count_field = hk::number_input_cb(
        "删除数量",
        current,
        Some(1),
        Some(max),
        None,
        Some(count_help.as_str()),
        busy,
        move |value: u64| {
            count_state
                .drill
                .delete_count
                .inner()
                .set(value.min(max).max(1).to_string());
            crate::request_remount();
        },
    );
    let set_count = |value: u64| {
        let set_state = st.clone();
        move || {
            set_state.drill.delete_count.inner().set(value.to_string());
            crate::request_remount();
        }
    };
    let ten = 10u64.min(max);
    let quick = rsx! {
        div { class: "admin-field",
            label { class: "admin-field__label", "快捷操作" }
            div { class: "admin-quick-actions",
                {hk::btn("删除1个", "admin-btn--small", busy || current == 1, None, set_count(1))}
                {hk::btn("删除10个", "admin-btn--small", busy || max <= 10 || current == ten, None, set_count(ten))}
                {hk::btn("全部删除", "admin-btn--small", busy || current == max, None, set_count(max))}
            }
        }
    };
    let form = hk::section(
        "删除数量",
        vec![hk::row(
            vec![hk::col(6, vec![count_field]), hk::col(6, vec![quick])],
            "12px",
        )],
    );
    let confirm_label = if current >= max {
        "全部删除"
    } else {
        "确认删除"
    };
    let confirm_state = st.clone();
    let close_state = st.clone();
    let confirm_info = info.clone();
    let body = rsx! {
        div { class: "admin-confirm-dialog",
            {form}
            div { class: "admin-form-actions",
                {hk::btn("取消", "", busy, None, move || {
                    close_state.drill.delete_item.inner().set(None);
                    crate::request_remount();
                })}
                {hk::btn(confirm_label, "admin-btn--danger", busy || !is_valid, None, move || {
                    if is_valid && delete_item(&confirm_state, uid, confirm_info.clone(), current) {
                        confirm_state.drill.delete_item.inner().set(None);
                        crate::request_remount();
                    }
                })}
            }
        }
    };
    let overlay_close = st.clone();
    hk::action_modal(
        &title,
        false,
        Rc::new(move || {
            overlay_close.drill.delete_item.inner().set(None);
            crate::request_remount();
        }),
        body,
    )
}

// ---------------------------------------------------------------------------
// 渲染：发放向导
// ---------------------------------------------------------------------------

/// 向导第一步：按名称搜类型（Dioxus `SearchBox` 包在 `div.admin-field` 里）。
fn grant_search_step(
    st: &AppState,
    kind: GrantKind,
    section_title: &str,
    label: &'static str,
    placeholder: &'static str,
) -> VNode {
    let g = st.grant.clone();
    let busy = st.busy.get();
    let results = g.results.get();
    let focused = g.search_focused.get();
    let selected = g.picked_id.get().map(|id| (id, g.picked_name.get()));
    let dropdown = if focused && !results.is_empty() {
        Some(g.dropdown_pos.get())
    } else {
        None
    };
    let focus_state = st.clone();
    let blur_state = st.clone();
    let input_state = st.clone();
    let select_state = st.clone();
    let clear_state = st.clone();
    let box_node = hk::search_box(hk::SearchBox {
        placeholder: placeholder.to_string(),
        disabled: busy,
        loading: g.searching.get(),
        value: g.search_value.get(),
        focused,
        results,
        selected,
        dropdown,
        on_focus: Rc::new(move || {
            focus_state.grant.search_focused.inner().set(true);
            // 让还没到期的失焦收起作废（见 on_blur）。
            let counter = focus_state.grant.focus_counter.get() + 1;
            focus_state.grant.focus_counter.inner().set(counter);
            update_search_position(&focus_state);
            crate::request_remount();
        }),
        on_blur: Rc::new(move || {
            // 失焦 200ms 后再收下拉（点到下拉项时焦点先走、click 随后才到）。
            // 这 200ms 里焦点又回到了搜索框的话，这次收起作废。
            let blur_state = blur_state.clone();
            let counter = blur_state.grant.focus_counter.get();
            with_timeout(
                move || {
                    if blur_state.grant.focus_counter.get() != counter {
                        return;
                    }
                    blur_state.grant.search_focused.inner().set(false);
                    crate::request_remount();
                },
                200,
            );
        }),
        on_input: Rc::new(move |value: String| grant_search_input(&input_state, kind, value)),
        on_select: Rc::new(move |id: u64, name: String| {
            select_state.grant.picked_id.inner().set(Some(id));
            select_state.grant.picked_name.inner().set(name);
            crate::request_remount();
        }),
        on_clear: Some(Rc::new(move || {
            clear_state.grant.picked_id.inner().set(None);
            clear_state.grant.picked_name.inner().set(String::new());
            crate::request_remount();
        })),
    });
    let label_text = label;
    let field = rsx! {
        div { class: "admin-field",
            label { class: "admin-field__label", "{label_text}" }
            {box_node}
        }
    };
    hk::section(
        section_title,
        vec![hk::row(vec![hk::col(12, vec![field])], "12px")],
    )
}

/// 向导第二步顶上的只读卡片：已选类型 + 「重新选择」。
fn readonly_picked(
    id: Option<u64>,
    name: &str,
    label: &'static str,
    on_reselect: impl Fn() + 'static,
) -> VNode {
    let picked = format!("#{} {name}", id.unwrap_or(0));
    rsx! {
        div { class: "admin-grant-selected admin-grant-selected--readonly",
            span { class: "admin-grant-selected__label", "{label}" }
            span { class: "admin-grant-selected__name", "{picked}" }
            // 「重新选择」是 hikari Ghost Button（小号）——hikari 的 Link 是纯 <a>，没有回调。
            {hk::btn_labeled("重新选择", "重新选择", hikari_components::ButtonVariant::Ghost, false, None, on_reselect)}
        }
    }
}

/// 「给予宠物给用户 #N」（Dioxus `GrantPokemonModal`）。
fn grant_pokemon_modal(st: &AppState, uid: u64) -> VNode {
    let g = st.grant.clone();
    let busy = st.busy.get();
    let step = g.step.get() as usize;
    let draft = g.poke.get();
    let can_proceed = draft.type_id.is_some();
    let title = format!("给予宠物给用户 #{uid}");
    let children: Vec<VNode> = if step == 0 {
        vec![grant_search_step(
            st,
            GrantKind::Pokemon,
            "选择宠物",
            "搜索宠物",
            "输入宠物名称搜索...",
        )]
    } else {
        grant_pokemon_configure(st, &draft, busy)
    };
    let close_state = st.clone();
    let confirm_state = st.clone();
    let change_state = st.clone();
    hk::wizard_modal(
        &title,
        &["搜索宠物", "设置属性"],
        step,
        can_proceed,
        busy,
        move || close_grant(&close_state, GrantKind::Pokemon),
        move || grant_pokemon_submit(&confirm_state),
        move |next: usize| set_grant_step(&change_state, next as u8),
        children,
    )
}

/// 向导第二步（宠物）：只读卡片 + 属性设置 + 个体值设置。
fn grant_pokemon_configure(st: &AppState, draft: &GrantPokeDraft, busy: bool) -> Vec<VNode> {
    let back_state = st.clone();
    let readonly = readonly_picked(draft.type_id, &draft.type_name, "宠物:", move || {
        set_grant_step(&back_state, 0)
    });
    let site_label = match draft.site.as_str() {
        "header" => "跟随",
        "bag" => "背包",
        _ => "仓库",
    };
    let sex_label = match draft.sex.as_str() {
        "male" => "雄性",
        "female" => "雌性",
        _ => "未知",
    };
    let iv_mode_label = match draft.iv_mode.as_str() {
        "quality" => "按品质随机",
        "manual" => "手动指定",
        _ => "随机",
    };
    let basic = hk::section(
        "属性设置（留空使用随机值）",
        vec![
            hk::row(
                vec![
                    hk::col(
                        6,
                        vec![hk::text_input_cb(
                            "昵称",
                            &draft.name,
                            "留空使用默认名称",
                            busy,
                            {
                                let set_state = st.clone();
                                move |value: String| poke_update(&set_state, |d| d.name = value)
                            },
                        )],
                    ),
                    hk::col(
                        6,
                        vec![hk::number_input_cb(
                            "等级",
                            draft.level.trim().parse().unwrap_or(1),
                            Some(1),
                            Some(100),
                            None,
                            Some("留空默认为1级"),
                            busy,
                            {
                                let set_state = st.clone();
                                move |value: u64| {
                                    poke_update(&set_state, |d| d.level = value.to_string())
                                }
                            },
                        )],
                    ),
                ],
                "12px",
            ),
            hk::row(
                vec![
                    hk::col(
                        4,
                        vec![hk::select_input_cb(
                            "位置",
                            site_label,
                            &[("跟随", "跟随玩家"), ("背包", "背包"), ("仓库", "仓库")],
                            None,
                            busy,
                            {
                                let set_state = st.clone();
                                move |value: String| {
                                    poke_update(&set_state, |d| {
                                        d.site = match value.as_str() {
                                            "跟随" => "header",
                                            "背包" => "bag",
                                            _ => "store",
                                        }
                                        .to_string();
                                    })
                                }
                            },
                        )],
                    ),
                    hk::col(
                        4,
                        vec![hk::select_input_cb(
                            "性别",
                            sex_label,
                            &[("未知", "未知"), ("雄性", "雄性"), ("雌性", "雌性")],
                            None,
                            busy,
                            {
                                let set_state = st.clone();
                                move |value: String| {
                                    poke_update(&set_state, |d| {
                                        d.sex = match value.as_str() {
                                            "雄性" => "male",
                                            "雌性" => "female",
                                            _ => "unknown",
                                        }
                                        .to_string();
                                    })
                                }
                            },
                        )],
                    ),
                    hk::col(
                        4,
                        vec![hk::switch_input(
                            "闪光",
                            draft.is_shiny,
                            Some("是否为闪光宠物"),
                            busy,
                            {
                                let set_state = st.clone();
                                move |value: bool| poke_update(&set_state, |d| d.is_shiny = value)
                            },
                        )],
                    ),
                ],
                "12px",
            ),
            hk::row(
                vec![hk::col(
                    6,
                    vec![hk::number_input_cb(
                        "亲密度",
                        draft.intimacy.trim().parse().unwrap_or(50),
                        Some(0),
                        Some(100),
                        None,
                        Some("留空默认为50"),
                        busy,
                        {
                            let set_state = st.clone();
                            move |value: u64| {
                                poke_update(&set_state, |d| d.intimacy = value.to_string())
                            }
                        },
                    )],
                )],
                "12px",
            ),
        ],
    );

    let mut iv_first: Vec<VNode> = vec![hk::col(
        6,
        vec![hk::select_input_cb(
            "个体值模式",
            iv_mode_label,
            &[
                ("随机", "随机 0-31（同野怪捕捉）"),
                ("按品质随机", "按品质档位随机"),
                ("手动指定", "手动指定六项个体值"),
            ],
            None,
            busy,
            {
                let set_state = st.clone();
                move |value: String| {
                    poke_update(&set_state, |d| {
                        d.iv_mode = match value.as_str() {
                            "按品质随机" => "quality",
                            "手动指定" => "manual",
                            _ => "random",
                        }
                        .to_string();
                    })
                }
            },
        )],
    )];
    if draft.iv_mode == "quality" {
        let quality_options: Vec<(String, String)> = QUALITY_GRADES
            .iter()
            .enumerate()
            .map(|(index, grade)| ((index + 1).to_string(), (*grade).to_string()))
            .collect();
        let quality_label = draft
            .iv_quality
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|rank| (1..=8).contains(rank))
            .map(|rank| rank.to_string())
            .unwrap_or_else(|| "5".to_string());
        let option_refs: Vec<(&str, &str)> = quality_options
            .iter()
            .map(|(value, label)| (value.as_str(), label.as_str()))
            .collect();
        iv_first.push(hk::col(
            6,
            vec![hk::select_input_cb(
                "品质档位",
                &quality_label,
                &option_refs,
                Some("发放的个体值一定落在该品质档位内"),
                busy,
                {
                    let set_state = st.clone();
                    move |value: String| poke_update(&set_state, |d| d.iv_quality = value)
                },
            )],
        ));
    }
    let mut iv_nodes: Vec<VNode> = vec![hk::row(iv_first, "12px")];
    if draft.iv_mode == "manual" {
        for row in 0..2 {
            let mut cols: Vec<VNode> = Vec::new();
            for col in 0..3 {
                let index = row * 3 + col;
                let value = draft.ivs[index].trim().parse::<u64>().unwrap_or(0);
                cols.push(hk::col(
                    4,
                    vec![hk::number_input_cb(
                        STAT_LABELS[index],
                        value,
                        Some(0),
                        Some(31),
                        None,
                        None,
                        busy,
                        {
                            let set_state = st.clone();
                            move |value: u64| {
                                poke_update(&set_state, |d| {
                                    d.ivs[index] = value.min(31).to_string()
                                })
                            }
                        },
                    )],
                ));
            }
            iv_nodes.push(hk::row(cols, "12px"));
        }
    }
    let ivs = hk::section("个体值设置（品质由六项个体值总和判定）", iv_nodes);
    vec![readonly, basic, ivs]
}

/// 「给予物品给用户 #N」（Dioxus `GrantItemModal`）。
fn grant_item_modal(st: &AppState, uid: u64) -> VNode {
    let g = st.grant.clone();
    let busy = st.busy.get();
    let step = g.step.get() as usize;
    let picked_id = g.picked_id.get();
    let picked_name = g.picked_name.get();
    let can_proceed = picked_id.is_some();
    let title = format!("给予物品给用户 #{uid}");
    let children: Vec<VNode> = if step == 0 {
        vec![grant_search_step(
            st,
            GrantKind::Item,
            "选择物品",
            "搜索物品",
            "输入物品名称搜索...",
        )]
    } else {
        let back_state = st.clone();
        let readonly = readonly_picked(picked_id, &picked_name, "物品:", move || {
            set_grant_step(&back_state, 0)
        });
        let count: u64 = g.item_count.get().trim().parse().unwrap_or(1);
        let count_state = st.clone();
        let form = hk::section(
            "数量设置",
            vec![hk::row(
                vec![hk::col(
                    6,
                    vec![hk::number_input_cb(
                        "数量",
                        count,
                        Some(1),
                        Some(9999),
                        None,
                        Some("给予的物品数量"),
                        busy,
                        move |value: u64| {
                            count_state.grant.item_count.inner().set(value.to_string());
                            crate::request_remount();
                        },
                    )],
                )],
                "12px",
            )],
        );
        vec![readonly, form]
    };
    let close_state = st.clone();
    let confirm_state = st.clone();
    let change_state = st.clone();
    hk::wizard_modal(
        &title,
        &["选择物品", "设置数量"],
        step,
        can_proceed,
        busy,
        move || close_grant(&close_state, GrantKind::Item),
        move || grant_item_submit(&confirm_state),
        move |next: usize| set_grant_step(&change_state, next as u8),
        children,
    )
}
