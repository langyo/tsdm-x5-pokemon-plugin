//! 商店 API 客户端（tairitsu 版）。
//!
//! 与 Dioxus 版 `NewApiClient` 同一套端点约定：
//! `plugin.php?id=pokemon:pokemon&endpoint=shop&action=<action>&...`
//! 响应是 `{success, data, error, code}` 信封，这里只解出 data 并映射为
//! state 里的展示类型（wire 类型带 serde derive，state 类型保持纯净）。
//!
//! WASI 侧没有 async/await（fetch 是回调桥），调用方在回调里 set 信号。
//!
//! 两套请求核心：一般端点走 `request`（`fetch-promise`，只解信封；按旧版口径
//! 可带 15 秒超时，见 [`Timeout`]）；战斗端点走 `http_request`（带状态码与
//! 15 秒期限，见 `storage.rs` 的桥）。

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::state::{ItemEffect, ShopItem, ShopPet};

/// 回调通用形状：成功带 T，失败带错误文案（不走 `Envelope` 的接口用它）。
pub type VecDone<T> = Box<dyn FnOnce(Result<T, String>)>;
/// 进行中的回调格：取走后置 None，保证只跑一次。
type DoneCell<T> =
    std::rc::Rc<std::cell::RefCell<Option<Box<dyn FnOnce(Result<Envelope<T>, String>)>>>>;
/// 背包各分类件数 `(type_id, count)`。
pub type BagCounts = Vec<(u64, i64)>;

// ---- wire 类型（与 rust/utils/src/types/api_shop.rs 字段一致） ----

#[derive(Deserialize)]
struct ShopItemDto {
    id: u64,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    type_name: String,
    /// 物品图标文件名（tpname，不带扩展名）。
    #[serde(default)]
    image: String,
    price: i64,
    #[serde(default)]
    effect: ItemEffectDto,
    can_buy: bool,
}

#[derive(Default, Deserialize)]
struct ItemEffectDto {
    #[serde(default)]
    addhp: i64,
    #[serde(default)]
    addexp: i64,
    #[serde(default)]
    addlv: i64,
}

#[derive(Deserialize)]
struct ShopListDto {
    #[serde(default)]
    items: Vec<ShopItemDto>,
    #[serde(default)]
    total_pages: usize,
}

#[derive(Deserialize)]
struct ShopPetDto {
    id: u64,
    name: String,
    type_1: String,
    #[serde(default)]
    type_2: Option<String>,
    #[serde(default)]
    hp: u32,
    #[serde(default)]
    atk: u32,
    #[serde(default)]
    def: u32,
    #[serde(default)]
    spatk: u32,
    #[serde(default)]
    spdef: u32,
    #[serde(default)]
    speed: u32,
    price: i64,
    #[serde(default)]
    can_buy: bool,
}

#[derive(Deserialize)]
struct ShopPetListDto {
    #[serde(default)]
    pets: Vec<ShopPetDto>,
    #[serde(default)]
    total_pages: usize,
}

#[derive(Deserialize)]
struct BuyItemDto {
    #[serde(default)]
    remaining_money: i64,
}

#[derive(Deserialize)]
struct BuyPetDto {
    #[serde(default)]
    remaining_money: i64,
    #[serde(default)]
    site: u64,
}

#[derive(Serialize)]
struct BuyItemRequest {
    item_id: u64,
    quantity: u64,
}

#[derive(Serialize)]
struct BuyPetRequest {
    pokemon_type_id: u64,
}

/// 解析后的公开载荷。
pub struct ShopList {
    pub items: Vec<ShopItem>,
    pub total_pages: usize,
}

pub struct ShopPetList {
    pub pets: Vec<ShopPet>,
    pub total_pages: usize,
}

pub struct BuyOutcome {
    pub remaining_money: i64,
    pub site: u64,
}

// ---- 请求核心 ----

/// API 统一信封。`data` 用 `default = "none_option"`：泛型字段上的
/// `#[serde(default)]` 会生成 `Default::default()` 并要求 `T: Default`。
fn none_option<T>() -> Option<T> {
    None
}

#[derive(Deserialize)]
struct Envelope<T> {
    success: bool,
    #[serde(default = "none_option")]
    data: Option<T>,
    #[serde(default = "none_option")]
    error: Option<String>,
    /// PHP `api_error` 把 HTTP 状态同时写进 `code`：fetch 桥不可用、状态码
    /// 丢失时退而读它。
    #[serde(default)]
    code: Option<u16>,
}

/// 旧版两条超时口径。读走「battle_timeout」（文案「连接超时…」）；写走
/// 「player_mutation」，它把超时改写成「请求超时…」。没包超时的端点（旧版
/// reqwest 默认不超时）传 None。
#[derive(Clone, Copy)]
pub enum Timeout {
    Read,
    Write,
}

/// 读请求超时的文案（旧版 battle_timeout）。
pub const TIMEOUT_READ: &str = "连接超时，请重试确认结果";
/// 写请求超时的文案（旧版 player_mutation）。
pub const TIMEOUT_WRITE: &str = "请求超时，操作结果尚未确认。请先检查最新资料，避免重复操作。";

/// 发请求并解出信封里的 data（旧版 parse_envelope）。不超时。
fn request<T: DeserializeOwned + 'static>(
    endpoint: &str,
    action_and_query: &str,
    body: Option<String>,
    on_done: Box<dyn FnOnce(Result<T, String>)>,
) {
    request_timed(endpoint, action_and_query, body, None, on_done)
}

/// 同 request，按旧版的口径带超时。
fn request_timed<T: DeserializeOwned + 'static>(
    endpoint: &str,
    action_and_query: &str,
    body: Option<String>,
    timeout: Option<Timeout>,
    on_done: Box<dyn FnOnce(Result<T, String>)>,
) {
    send(
        endpoint,
        action_and_query,
        body,
        timeout,
        Box::new(move |result| {
            on_done(
                result
                    .and_then(Envelope::into_result)
                    .and_then(|data| data.ok_or_else(|| "响应缺少 data".to_string())),
            )
        }),
    );
}

/// 只校验信封 success、不看 data 的写操作（旧版 post_unit /
/// post_empty_unit：改名、遗忘、放生、设为首位、移动——服务端对它们回
/// success:true, data:null）。
fn request_unit(
    endpoint: &str,
    action_and_query: &str,
    body: Option<String>,
    timeout: Option<Timeout>,
    on_done: Box<dyn FnOnce(Result<(), String>)>,
) {
    send::<serde_json::Value>(
        endpoint,
        action_and_query,
        body,
        timeout,
        Box::new(move |result| on_done(result.and_then(Envelope::into_result).map(|_| ()))),
    );
}

/// 请求核心：发 fetch，把信封交给回调。带超时的请求另起一个定时器，谁先到
/// 谁交卷（done 槽只取一次），晚到的一方静默丢弃——超时后到的响应不能再
/// 改状态。
fn send<T: DeserializeOwned + 'static>(
    endpoint: &str,
    action_and_query: &str,
    body: Option<String>,
    timeout: Option<Timeout>,
    on_done: Box<dyn FnOnce(Result<Envelope<T>, String>)>,
) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use tairitsu_vdom::platform::TimerOps;

    let url =
        format!("/plugin.php?id=pokemon:pokemon&endpoint={endpoint}&action={action_and_query}");
    let options = match &body {
        Some(payload) => serde_json::json!({ "method": "POST", "body": payload }).to_string(),
        None => r#"{"method":"GET"}"#.to_string(),
    };
    let done: DoneCell<T> = Rc::new(RefCell::new(Some(on_done)));
    if let Some(kind) = timeout {
        let message = match kind {
            Timeout::Read => TIMEOUT_READ,
            Timeout::Write => TIMEOUT_WRITE,
        }
        .to_string();
        let slot = Rc::clone(&done);
        if let Ok(platform) = tairitsu_web::WitPlatform::new() {
            platform.set_timeout(
                Box::new(move || {
                    let Some(callback) = slot.borrow_mut().take() else {
                        return;
                    };
                    callback(Err(message));
                }),
                BATTLE_TIMEOUT_MS,
            );
        }
    }
    let slot = Rc::clone(&done);
    tairitsu_web::fetch_text_with_options(
        &url,
        &options,
        Box::new(move |resp| {
            let Some(callback) = slot.borrow_mut().take() else {
                return;
            };
            callback(match resp {
                Ok(text) => serde_json::from_str::<Envelope<T>>(&text)
                    .map_err(|e| format!("响应解析失败: {e}")),
                Err(e) => Err(format!("网络错误: {e}")),
            });
        }),
    );
}

impl<T> Envelope<T> {
    /// 旧版 `parse_envelope` 的判定：success 为假给出服务端的 error，否则
    /// 给出 data（可能为 None）。
    fn into_result(self) -> Result<Option<T>, String> {
        if !self.success {
            return Err(self.error.unwrap_or_else(|| "未知错误".to_string()));
        }
        Ok(self.data)
    }
}

/// 旧版 `parse_envelope`：按信封解出 data（战斗端点拿到正文后用）。
fn parse_envelope<T: DeserializeOwned>(body: &str) -> Result<T, String> {
    let env: Envelope<T> = serde_json::from_str(body).map_err(|e| format!("响应解析失败: {e}"))?;
    if !env.success {
        return Err(env.error.unwrap_or_else(|| "未知错误".to_string()));
    }
    env.data.ok_or_else(|| "响应缺少 data".to_string())
}

/// RFC 3986 百分号编码（与 Dioxus 版一致）：中文与保留字符
/// 出现在查询串时原样送达，服务端按字面子串匹配。
pub fn encode_query_component(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

// ---- 端点方法 ----

pub fn shop_items(
    item_type: Option<u32>,
    page: u32,
    keyword: &str,
    on_done: Box<dyn FnOnce(Result<ShopList, String>)>,
) {
    let type_param = item_type.map(|t| format!("&type={t}")).unwrap_or_default();
    let keyword_param = if keyword.is_empty() {
        String::new()
    } else {
        format!("&keyword={}", encode_query_component(keyword))
    };
    request_timed(
        "shop",
        &format!("list&page={page}{type_param}{keyword_param}"),
        None,
        Some(Timeout::Read),
        Box::new(move |result: Result<ShopListDto, String>| {
            on_done(result.map(|dto| {
                ShopList {
                    items: dto
                        .items
                        .into_iter()
                        .map(|i| ShopItem {
                            id: i.id,
                            name: i.name,
                            description: i.description,
                            type_name: i.type_name,
                            image: i.image,
                            price: i.price,
                            effect: ItemEffect {
                                addhp: i.effect.addhp,
                                addexp: i.effect.addexp,
                                addlv: i.effect.addlv,
                            },
                            can_buy: i.can_buy,
                        })
                        .collect(),
                    total_pages: dto.total_pages,
                }
            }))
        }),
    );
}

pub fn shop_pets(page: u32, keyword: &str, on_done: Box<dyn FnOnce(Result<ShopPetList, String>)>) {
    let keyword_param = if keyword.is_empty() {
        String::new()
    } else {
        format!("&keyword={}", encode_query_component(keyword))
    };
    request_timed(
        "shop",
        &format!("pets&page={page}{keyword_param}"),
        None,
        Some(Timeout::Read),
        Box::new(move |result: Result<ShopPetListDto, String>| {
            on_done(result.map(|dto| {
                ShopPetList {
                    pets: dto
                        .pets
                        .into_iter()
                        .map(|p| ShopPet {
                            id: p.id,
                            name: p.name,
                            type_1: p.type_1,
                            type_2: p.type_2,
                            hp: p.hp,
                            atk: p.atk,
                            def: p.def,
                            spatk: p.spatk,
                            spdef: p.spdef,
                            speed: p.speed,
                            price: p.price,
                            can_buy: p.can_buy,
                        })
                        .collect(),
                    total_pages: dto.total_pages,
                }
            }))
        }),
    );
}

pub fn buy_item(item_id: u64, on_done: Box<dyn FnOnce(Result<BuyOutcome, String>)>) {
    let body = serde_json::to_string(&BuyItemRequest {
        item_id,
        quantity: 1,
    })
    .unwrap_or_default();
    request_timed(
        "shop",
        "buy",
        Some(body),
        Some(Timeout::Write),
        Box::new(|result: Result<BuyItemDto, String>| {
            on_done(result.map(|dto| BuyOutcome {
                remaining_money: dto.remaining_money,
                site: 0,
            }))
        }),
    );
}

pub fn buy_pet(pokemon_type_id: u64, on_done: Box<dyn FnOnce(Result<BuyOutcome, String>)>) {
    let body = serde_json::to_string(&BuyPetRequest { pokemon_type_id }).unwrap_or_default();
    request_timed(
        "shop",
        "buy_pet",
        Some(body),
        Some(Timeout::Write),
        Box::new(|result: Result<BuyPetDto, String>| {
            on_done(result.map(|dto| BuyOutcome {
                remaining_money: dto.remaining_money,
                site: dto.site,
            }))
        }),
    );
}

// ===========================================================================
// 用户与话题端点（welcome/home 页）
// ===========================================================================

// ---- wire 类型 ----

#[derive(Deserialize)]
struct TopicDto {
    id: u64,
    title: String,
    #[serde(default)]
    is_pinned: bool,
}

#[derive(Deserialize)]
struct TopicsDto {
    #[serde(default)]
    news_announcements: Vec<NewsDto>,
    #[serde(default)]
    topics: Vec<TopicDto>,
}

#[derive(Deserialize)]
struct NewsDto {
    #[serde(default)]
    title: String,
    #[serde(default)]
    url: String,
}

#[derive(Deserialize)]
struct OnlinePlayerDto {
    uid: u64,
    username: String,
}

#[derive(Deserialize)]
struct OnlineDto {
    #[serde(default)]
    total: usize,
    #[serde(default)]
    players: Vec<OnlinePlayerDto>,
}

#[derive(Deserialize)]
struct InitializeDto {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    message: String,
}

// ---- 公开载荷 ----

use crate::app_state::{OnlinePlayer, TopicItem};

pub struct TopicsList {
    pub items: Vec<TopicItem>,
}

pub struct OnlineList {
    pub total: usize,
    pub players: Vec<OnlinePlayer>,
}

pub struct InitializeOutcome {
    pub success: bool,
    pub message: String,
}

// ---- 端点方法 ----

/// 话题+新闻合并列表（对齐 Dioxus 版 Home 的 use_memo 合并规则：
/// 新闻在前，话题补足到 6 条）。
pub fn topics(on_done: Box<dyn FnOnce(Result<TopicsList, String>)>) {
    request(
        "topics",
        "list&limit=6",
        None,
        Box::new(|result: Result<TopicsDto, String>| {
            on_done(result.map(|dto| {
                let mut items = Vec::new();
                for news in &dto.news_announcements {
                    if !news.title.is_empty() {
                        items.push(TopicItem::News {
                            title: news.title.clone(),
                            url: news.url.clone(),
                        });
                    }
                }
                let remaining = 6usize.saturating_sub(items.len());
                for topic in dto.topics.iter().take(remaining) {
                    items.push(TopicItem::Topic {
                        id: topic.id,
                        title: topic.title.clone(),
                        is_pinned: topic.is_pinned,
                    });
                }
                TopicsList { items }
            }))
        }),
    );
}

pub fn online_players(on_done: Box<dyn FnOnce(Result<OnlineList, String>)>) {
    request(
        "user",
        "online_players",
        None,
        Box::new(|result: Result<OnlineDto, String>| {
            on_done(result.map(|dto| {
                OnlineList {
                    total: dto.total,
                    players: dto
                        .players
                        .into_iter()
                        .map(|p| OnlinePlayer {
                            uid: p.uid,
                            username: p.username,
                        })
                        .collect(),
                }
            }))
        }),
    );
}

pub fn initialize_player(on_done: Box<dyn FnOnce(Result<InitializeOutcome, String>)>) {
    request_timed(
        "user",
        "initialize",
        Some(String::new()),
        Some(Timeout::Write),
        Box::new(|result: Result<InitializeDto, String>| {
            on_done(result.map(|dto| InitializeOutcome {
                success: dto.success,
                message: dto.message,
            }))
        }),
    );
}

// ---- 启动路由判定（user/profile） ----

#[derive(Deserialize)]
struct ProfileDto {
    #[serde(default)]
    uid: u64,
    #[serde(default)]
    username: String,
    #[serde(default)]
    is_new_player: bool,
    #[serde(default)]
    total_pokemons: Option<u64>,
    #[serde(default)]
    is_admin: bool,
    #[serde(default)]
    money: i64,
    #[serde(default)]
    strength_level: u32,
    #[serde(default)]
    wins: u32,
    #[serde(default)]
    losses: u32,
    /// 战斗中的 NPC / 野怪 ID（battle 期间 > 0，结束后清零）。
    #[serde(default)]
    npcid: u64,
}

/// 拉取用户资料并判定欢迎页条件（对齐 Dioxus 版 Layout：
/// is_new_player 或 total_pokemons==0 → Welcome，否则 Home）。
pub fn profile(on_done: Box<dyn FnOnce(Result<crate::state::UserProfile, String>)>) {
    request_timed(
        "user",
        "profile",
        None,
        Some(Timeout::Read),
        Box::new(|result: Result<ProfileDto, String>| {
            on_done(result.map(|dto| crate::state::UserProfile {
                needs_welcome: dto.is_new_player || dto.total_pokemons.unwrap_or(0) == 0,
                uid: dto.uid,
                username: dto.username,
                is_admin: dto.is_admin,
                money: dto.money,
                strength_level: dto.strength_level,
                wins: dto.wins,
                losses: dto.losses,
                npcid: dto.npcid,
            }))
        }),
    );
}

/// 背包各分类的件数 `(type_id, count)`（侧栏背包迷你卡用，对齐 Dioxus 版
/// `get_inventory_stats`）。
pub fn inventory_stats(on_done: VecDone<BagCounts>) {
    #[derive(Deserialize)]
    struct CategoryDto {
        #[serde(default)]
        type_id: u64,
        #[serde(default)]
        count: i64,
    }
    #[derive(Deserialize)]
    struct StatsDto {
        #[serde(default)]
        categories: Vec<CategoryDto>,
    }
    request(
        "user",
        "inventory_stats",
        None,
        Box::new(|result: Result<StatsDto, String>| {
            on_done(result.map(|dto| {
                dto.categories
                    .into_iter()
                    .map(|c| (c.type_id, c.count))
                    .collect()
            }))
        }),
    );
}

// ===========================================================================
// 背包端点（inventory 页）
// ===========================================================================

#[derive(Deserialize)]
struct InventoryItemDto {
    id: u64,
    #[serde(default)]
    type_id: u64,
    #[serde(default)]
    item_type: u64,
    #[serde(default)]
    use_target: Option<String>,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    image: String,
    #[serde(default)]
    quantity: i64,
    #[serde(default)]
    type_name: String,
}

#[derive(Deserialize)]
struct InventoryDto {
    #[serde(default)]
    items: Vec<InventoryItemDto>,
    #[serde(default)]
    total: usize,
    #[serde(default)]
    total_pages: usize,
}

#[derive(Deserialize)]
struct UsablePokemonDto {
    id: u64,
    #[serde(default)]
    type_id: u64,
    #[serde(default)]
    nickname: String,
    #[serde(default)]
    level: u64,
    #[serde(default)]
    hp: i64,
    #[serde(default)]
    max_hp: i64,
    #[serde(default)]
    is_shiny: bool,
    #[serde(default)]
    iv_total: Option<u64>,
    #[serde(default)]
    quality_rank: Option<u8>,
    #[serde(default)]
    quality_grade: Option<String>,
    #[serde(default)]
    ev_total: Option<u64>,
}

#[derive(Deserialize)]
struct UsableListDto {
    #[serde(default)]
    item_name: String,
    #[serde(default)]
    item_module: String,
    #[serde(default)]
    usable_pokemon: Vec<UsablePokemonDto>,
    #[serde(default)]
    unusable_count: usize,
}

#[derive(Deserialize)]
struct PokemonUpdateDto {
    #[serde(default)]
    id: u64,
    hp: Option<i64>,
    max_hp: Option<i64>,
    state: Option<u64>,
    #[serde(default)]
    old_quality_grade: Option<String>,
    #[serde(default)]
    new_quality_grade: Option<String>,
    #[serde(default)]
    old_iv_total: Option<u64>,
    #[serde(default)]
    new_iv_total: Option<u64>,
}

#[derive(Deserialize)]
struct UseItemDto {
    #[serde(default)]
    message: String,
    #[serde(default)]
    item_remaining: Option<i64>,
    pokemon_updated: Option<PokemonUpdateDto>,
}

/// use_item 的公开载荷。
pub struct UseItemOutcome {
    pub message: String,
    pub item_remaining: Option<i64>,
    /// 目标宠物的更新（旧版 `PokemonUpdate`）：品质重洗药带前后品质与个体值总和。
    pub pokemon_updated: Option<crate::state::PokemonUpdate>,
}

pub struct InventoryList {
    pub items: Vec<crate::state::InventoryItem>,
    pub total: usize,
    pub total_pages: usize,
}

pub fn inventory(
    item_type: Option<u32>,
    page: u32,
    search: &str,
    on_done: Box<dyn FnOnce(Result<InventoryList, String>)>,
) {
    let category = item_type.map(|t| format!("&type={t}")).unwrap_or_default();
    // 旧版 get_user_inventory_search 恒带 search（空串也带）。
    let search_param = format!("&search={}", encode_query_component(search));
    request(
        "user",
        &format!("inventory&page={page}{category}{search_param}"),
        None,
        Box::new(|result: Result<InventoryDto, String>| {
            on_done(result.map(|dto| {
                InventoryList {
                    items: dto
                        .items
                        .into_iter()
                        .map(|i| crate::state::InventoryItem {
                            id: i.id,
                            type_id: i.type_id,
                            item_type: i.item_type,
                            use_target: i.use_target,
                            name: i.name,
                            description: i.description,
                            image: i.image,
                            quantity: i.quantity,
                            type_name: i.type_name,
                        })
                        .collect(),
                    total: dto.total,
                    total_pages: dto.total_pages,
                }
            }))
        }),
    );
}

pub fn usable_pokemon(
    item_id: u64,
    on_done: Box<dyn FnOnce(Result<crate::state::UsablePokemonList, String>)>,
) {
    request(
        "user",
        &format!("get_usable_pokemon&item_id={item_id}"),
        None,
        Box::new(|result: Result<UsableListDto, String>| {
            on_done(result.map(|dto| {
                crate::state::UsablePokemonList {
                    item_name: dto.item_name,
                    item_module: dto.item_module,
                    unusable_count: dto.unusable_count,
                    usable_pokemon: dto
                        .usable_pokemon
                        .into_iter()
                        .map(|p| crate::state::UsablePokemon {
                            id: p.id,
                            type_id: p.type_id,
                            nickname: p.nickname,
                            level: p.level,
                            hp: p.hp,
                            max_hp: p.max_hp,
                            is_shiny: p.is_shiny,
                            iv_total: p.iv_total,
                            quality_rank: p.quality_rank,
                            quality_grade: p.quality_grade,
                            ev_total: p.ev_total,
                        })
                        .collect(),
                }
            }))
        }),
    );
}

pub fn use_item(
    item_id: u64,
    pokemon_id: Option<u64>,
    on_done: Box<dyn FnOnce(Result<UseItemOutcome, String>)>,
) {
    let body = serde_json::json!({ "item_id": item_id, "pokemon_id": pokemon_id }).to_string();
    request(
        "user",
        "use_item",
        Some(body),
        Box::new(|result: Result<UseItemDto, String>| {
            on_done(result.map(|dto| UseItemOutcome {
                message: dto.message,
                item_remaining: dto.item_remaining,
                pokemon_updated: dto.pokemon_updated.map(|u| crate::state::PokemonUpdate {
                    id: u.id,
                    hp: u.hp,
                    max_hp: u.max_hp,
                    state: u.state,
                    old_quality_grade: u.old_quality_grade,
                    new_quality_grade: u.new_quality_grade,
                    old_iv_total: u.old_iv_total,
                    new_iv_total: u.new_iv_total,
                }),
            }))
        }),
    );
}

// ===========================================================================
// 宠物列表 / 治疗（宠物中心页）
// ===========================================================================

#[derive(Deserialize)]
struct PokemonSkillDto {
    #[serde(default)]
    type_id: u64,
    #[serde(default)]
    pp: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    skill_type: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    level: u32,
    #[serde(default)]
    power: u32,
    #[serde(default)]
    max_pp: i64,
    #[serde(default)]
    can_forget: bool,
}

#[derive(Deserialize)]
struct PokemonBaseInfoDto {
    #[serde(default)]
    type_1: String,
    #[serde(default)]
    type_2: Option<String>,
    #[serde(default)]
    is_legendary: bool,
}

#[derive(Deserialize)]
struct PokemonBasicDto {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    nickname: Option<String>,
    #[serde(default)]
    type_id: u64,
    #[serde(default)]
    level: u64,
    #[serde(default)]
    hp: i64,
    #[serde(default)]
    max_hp: i64,
    #[serde(default)]
    is_shiny: bool,
    #[serde(default)]
    site: u8,
    #[serde(default)]
    state: u8,
    #[serde(default)]
    state_text: String,
    #[serde(default)]
    state_class: String,
    #[serde(default)]
    iv_total: Option<u64>,
    #[serde(default)]
    quality_rank: Option<u8>,
    #[serde(default)]
    quality_grade: Option<String>,
    #[serde(default)]
    skills: Vec<PokemonSkillDto>,
    #[serde(default)]
    base_info: Option<PokemonBaseInfoDto>,
    #[serde(default)]
    exp: u64,
    #[serde(default)]
    exp_for_current_level: u64,
    #[serde(default)]
    exp_for_next_level: u64,
}

#[derive(Deserialize)]
struct PokemonListDto {
    #[serde(default)]
    pokemons: Vec<PokemonBasicDto>,
    #[serde(default)]
    #[allow(dead_code)]
    total: usize,
}

#[derive(Deserialize)]
struct HealDto {
    #[serde(default)]
    cost: i64,
    #[serde(default)]
    message: String,
}

pub struct HealOutcome {
    pub cost: i64,
    pub message: String,
}

pub fn pokemon_list(on_done: Box<dyn FnOnce(Result<Vec<crate::state::PokemonBasic>, String>)>) {
    request_timed(
        "pokemon",
        "list",
        None,
        Some(Timeout::Read),
        Box::new(|result: Result<PokemonListDto, String>| {
            on_done(result.map(|dto| {
                dto.pokemons
                    .into_iter()
                    .map(|p| {
                        let skills = p
                            .skills
                            .into_iter()
                            .map(|s| crate::state::PokemonSkill {
                                type_id: s.type_id,
                                pp: s.pp.max(0) as u64,
                                max_pp: s.max_pp.max(0) as u64,
                                name: s.name,
                                skill_type: s.skill_type,
                                category: s.category,
                                level: s.level,
                                power: s.power,
                                can_forget: s.can_forget,
                            })
                            .collect();
                        crate::state::PokemonBasic {
                            id: p.id,
                            name: p.name,
                            nickname: p.nickname,
                            type_id: p.type_id,
                            level: p.level,
                            hp: p.hp,
                            max_hp: p.max_hp,
                            is_shiny: p.is_shiny,
                            site: p.site,
                            state: p.state,
                            state_text: p.state_text,
                            state_class: p.state_class,
                            iv_total: p.iv_total,
                            quality_rank: p.quality_rank,
                            quality_grade: p.quality_grade,
                            skills,
                            type_1: p
                                .base_info
                                .as_ref()
                                .map(|b| b.type_1.clone())
                                .unwrap_or_default(),
                            type_2: p.base_info.as_ref().and_then(|b| b.type_2.clone()),
                            is_legendary: p.base_info.map(|b| b.is_legendary).unwrap_or(false),
                            exp: p.exp,
                            exp_for_current_level: p.exp_for_current_level,
                            exp_for_next_level: p.exp_for_next_level,
                        }
                    })
                    .collect()
            }))
        }),
    );
}

/// 治疗一只宠物（服务端当前免费，cost 仍透传）。`flee=true` 走脱战治疗。
pub fn heal_pokemon(
    pokemon_id: u64,
    flee: bool,
    on_done: Box<dyn FnOnce(Result<HealOutcome, String>)>,
) {
    let action = if flee { "heal_and_flee" } else { "heal" };
    request_timed(
        "user",
        &format!("{action}&pokemon_id={pokemon_id}"),
        // 旧版 post_empty：无请求体的 POST。
        Some(String::new()),
        Some(Timeout::Write),
        Box::new(|result: Result<HealDto, String>| {
            on_done(result.map(|dto| HealOutcome {
                cost: dto.cost,
                message: dto.message,
            }))
        }),
    );
}

// ===========================================================================
// 宠物详情 / 改名（我的宝可梦页）
// ===========================================================================

#[derive(Deserialize)]
struct PokemonIvsDto {
    #[serde(default, alias = "hit_points")]
    hp: u64,
    #[serde(default)]
    attack: u64,
    #[serde(default)]
    defense: u64,
    #[serde(default, rename = "sp_attack", alias = "special_attack")]
    sp_attack: u64,
    #[serde(default, rename = "sp_defense", alias = "special_defense")]
    sp_defense: u64,
    #[serde(default)]
    speed: u64,
}

#[derive(Deserialize)]
struct PokemonStatsDto {
    #[serde(default)]
    attack: i64,
    #[serde(default)]
    defense: i64,
    #[serde(default, rename = "sp_attack", alias = "special_attack")]
    sp_attack: i64,
    #[serde(default, rename = "sp_defense", alias = "special_defense")]
    sp_defense: i64,
    #[serde(default)]
    speed: i64,
}

#[derive(Deserialize)]
struct PokemonDetailBaseDto {
    #[serde(default)]
    type_1: String,
    #[serde(default)]
    type_2: Option<String>,
    #[serde(default)]
    is_legendary: bool,
}

#[derive(Deserialize)]
struct PokemonDetailDto {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    nickname: Option<String>,
    #[serde(default)]
    type_id: u64,
    #[serde(default)]
    level: u64,
    #[serde(default)]
    exp: u64,
    #[serde(default)]
    exp_for_current_level: u64,
    #[serde(default)]
    exp_for_next_level: u64,
    #[serde(default)]
    hp: i64,
    #[serde(default)]
    max_hp: i64,
    #[serde(default)]
    gender: u8,
    #[serde(default)]
    is_shiny: bool,
    #[serde(default)]
    state: u8,
    #[serde(default)]
    state_text: String,
    #[serde(default)]
    state_class: String,
    #[serde(default)]
    affection: u32,
    #[serde(default)]
    ivs: Option<PokemonIvsDto>,
    #[serde(default)]
    quality_rank: Option<u8>,
    #[serde(default)]
    quality_grade: Option<String>,
    #[serde(default)]
    stats: Option<PokemonStatsDto>,
    #[serde(default)]
    base_info: Option<PokemonDetailBaseDto>,
}

pub fn pokemon_detail(
    pokemon_id: u64,
    on_done: Box<dyn FnOnce(Result<crate::state::PokemonDetail, String>)>,
) {
    request(
        "pokemon",
        &format!("detail&pokemon_id={pokemon_id}"),
        None,
        Box::new(|result: Result<PokemonDetailDto, String>| {
            on_done(result.map(|d| {
                crate::state::PokemonDetail {
                    id: d.id,
                    name: d.name,
                    nickname: d.nickname,
                    type_id: d.type_id,
                    level: d.level,
                    exp: d.exp,
                    exp_for_current_level: d.exp_for_current_level,
                    exp_for_next_level: d.exp_for_next_level,
                    hp: d.hp,
                    max_hp: d.max_hp,
                    gender: d.gender,
                    is_shiny: d.is_shiny,
                    state: d.state,
                    state_text: d.state_text,
                    state_class: d.state_class,
                    affection: d.affection,
                    ivs: d.ivs.map(|i| {
                        [
                            i.hp,
                            i.attack,
                            i.defense,
                            i.sp_attack,
                            i.sp_defense,
                            i.speed,
                        ]
                    }),
                    quality_rank: d.quality_rank,
                    quality_grade: d.quality_grade,
                    stats: d
                        .stats
                        .map(|s| [s.attack, s.defense, s.sp_attack, s.sp_defense, s.speed]),
                    type_1: d
                        .base_info
                        .as_ref()
                        .map(|b| b.type_1.clone())
                        .unwrap_or_default(),
                    type_2: d.base_info.as_ref().and_then(|b| b.type_2.clone()),
                    is_legendary: d.base_info.map(|b| b.is_legendary).unwrap_or(false),
                }
            }))
        }),
    );
}

/// 改名：POST `{id, name}`（服务端限 20 字节，前端限 14 字）。
pub fn rename_pokemon(pokemon_id: u64, name: &str, on_done: Box<dyn FnOnce(Result<(), String>)>) {
    let body = serde_json::json!({ "id": pokemon_id, "name": name }).to_string();
    // 旧版 post_unit：只看 success（服务端回 data:null）。
    request_unit(
        "pokemon",
        "rename",
        Some(body),
        Some(Timeout::Write),
        on_done,
    );
}

// ===========================================================================
// 装备（我的宝可梦「装备」标签页）
// ===========================================================================

#[derive(Deserialize)]
struct EquipmentItemDto {
    #[serde(default)]
    myitem_id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    image: String,
    #[serde(default)]
    equipment_hp: i32,
    #[serde(default)]
    equipment_atk: i32,
    #[serde(default)]
    equipment_def: i32,
    #[serde(default)]
    equipment_spatk: i32,
    #[serde(default)]
    equipment_spdef: i32,
    #[serde(default)]
    equipment_sd: i32,
    #[serde(default)]
    is_equipped: bool,
    #[serde(default)]
    equipped_count: u32,
    #[serde(default)]
    available_count: u32,
}

#[derive(Deserialize)]
struct EquipmentSlotDto {
    #[serde(default)]
    slot_index: u32,
    #[serde(default)]
    item: Option<EquipmentItemDto>,
}

#[derive(Deserialize)]
struct EquipmentResponseDto {
    #[serde(default)]
    equipment_slots: Vec<EquipmentSlotDto>,
    #[serde(default)]
    owned_items: Vec<EquipmentItemDto>,
}

fn map_equipment_item(d: EquipmentItemDto) -> crate::state::EquipmentItem {
    crate::state::EquipmentItem {
        myitem_id: d.myitem_id,
        name: d.name,
        description: d.description,
        image: d.image,
        equipment_hp: d.equipment_hp,
        equipment_atk: d.equipment_atk,
        equipment_def: d.equipment_def,
        equipment_spatk: d.equipment_spatk,
        equipment_spdef: d.equipment_spdef,
        equipment_sd: d.equipment_sd,
        is_equipped: d.is_equipped,
        equipped_count: d.equipped_count,
        available_count: d.available_count,
    }
}

pub fn equipment(
    pokemon_id: u64,
    on_done: Box<dyn FnOnce(Result<crate::state::EquipmentData, String>)>,
) {
    request_timed(
        "pokemon",
        &format!("equipment&pokemon_id={pokemon_id}"),
        None,
        Some(Timeout::Read),
        Box::new(|result: Result<EquipmentResponseDto, String>| {
            on_done(result.map(|dto| {
                let mut slots: Vec<crate::state::EquipmentSlotData> = dto
                    .equipment_slots
                    .into_iter()
                    .map(|s| crate::state::EquipmentSlotData {
                        slot_index: s.slot_index,
                        item: s.item.map(map_equipment_item),
                    })
                    .collect();
                // 恒定补齐到 4 槽（对齐 Dioxus 版）。
                for i in slots.len()..4 {
                    slots.push(crate::state::EquipmentSlotData {
                        slot_index: i as u32,
                        item: None,
                    });
                }
                crate::state::EquipmentData {
                    slots,
                    owned: dto
                        .owned_items
                        .into_iter()
                        .map(map_equipment_item)
                        .collect(),
                }
            }))
        }),
    );
}

pub fn equip_item(
    pokemon_id: u64,
    myitem_id: u64,
    slot_index: u32,
    on_done: Box<dyn FnOnce(Result<(), String>)>,
) {
    let body = serde_json::json!({
        "pokemon_id": pokemon_id,
        "myitem_id": myitem_id,
        "slot_index": slot_index,
    })
    .to_string();
    request_timed(
        "pokemon",
        "equip_item",
        Some(body),
        Some(Timeout::Write),
        Box::new(move |result: Result<serde_json::Value, String>| on_done(result.map(|_| ()))),
    );
}

pub fn unequip_item(
    pokemon_id: u64,
    slot_index: u32,
    on_done: Box<dyn FnOnce(Result<(), String>)>,
) {
    let body =
        serde_json::json!({ "pokemon_id": pokemon_id, "slot_index": slot_index }).to_string();
    request_timed(
        "pokemon",
        "unequip_item",
        Some(body),
        Some(Timeout::Write),
        Box::new(move |result: Result<serde_json::Value, String>| on_done(result.map(|_| ()))),
    );
}

// ===========================================================================
// 技能（我的宝可梦「技能」标签页）
// ===========================================================================

#[derive(Deserialize)]
struct LearnableSkillDto {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(rename = "type", default)]
    skill_type: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    power: u32,
    #[serde(default)]
    max_pp: u32,
    #[serde(default)]
    required_level: u32,
    #[serde(default)]
    is_available: bool,
}

#[derive(Deserialize)]
struct LearnableResponseDto {
    #[serde(default)]
    available_skills: Vec<LearnableSkillDto>,
    #[serde(default)]
    unlocked_skills: Vec<LearnableSkillDto>,
}

fn map_learnable(d: LearnableSkillDto) -> crate::state::LearnableSkill {
    crate::state::LearnableSkill {
        id: d.id,
        name: d.name,
        description: d.description,
        skill_type: d.skill_type,
        category: d.category,
        power: d.power,
        max_pp: d.max_pp,
        required_level: d.required_level,
        is_available: d.is_available,
    }
}

/// 可学习技能列表：返回 (可学习, 等级不足)。
pub fn learnable_skills(pokemon_id: u64, on_done: VecDone<crate::state::LearnableSplit>) {
    request_timed(
        "pokemon",
        &format!("learnable_skills&pokemon_id={pokemon_id}"),
        None,
        Some(Timeout::Read),
        Box::new(|result: Result<LearnableResponseDto, String>| {
            on_done(result.map(|dto| {
                (
                    dto.available_skills
                        .into_iter()
                        .map(map_learnable)
                        .collect(),
                    dto.unlocked_skills.into_iter().map(map_learnable).collect(),
                )
            }))
        }),
    );
}

pub fn learn_skill(pokemon_id: u64, skill_id: u64, on_done: Box<dyn FnOnce(Result<(), String>)>) {
    let body = serde_json::json!({ "pokemon_id": pokemon_id, "skill_id": skill_id }).to_string();
    request_timed(
        "pokemon",
        "learn_skill",
        Some(body),
        Some(Timeout::Write),
        Box::new(move |result: Result<serde_json::Value, String>| on_done(result.map(|_| ()))),
    );
}

pub fn forget_skill(pokemon_id: u64, skill_id: u64, on_done: Box<dyn FnOnce(Result<(), String>)>) {
    let body = serde_json::json!({ "pokemon_id": pokemon_id, "skill_id": skill_id }).to_string();
    // 旧版 post_unit：只看 success（服务端回 data:null）。
    request_unit(
        "pokemon",
        "forget_skill",
        Some(body),
        Some(Timeout::Write),
        on_done,
    );
}

// ===========================================================================
// 进化（我的宝可梦「属性」页弹窗）
// ===========================================================================

#[derive(Deserialize, Default)]
struct EvoConditionDetailsDto {
    #[serde(default, rename = "level_requirement")]
    level_requirement: Option<u64>,
    #[serde(default, rename = "intimacy_requirement")]
    intimacy_requirement: Option<u64>,
}

#[derive(Deserialize)]
struct EvoConditionsDto {
    #[serde(default)]
    reason: String,
    #[serde(default)]
    details: EvoConditionDetailsDto,
}

#[derive(Deserialize)]
struct AvailableEvolutionDto {
    #[serde(default)]
    to_id: u64,
    #[serde(default)]
    to_name: String,
    #[serde(default)]
    evolution_type: String,
    #[serde(default)]
    can_evolve: bool,
    #[serde(default)]
    conditions: Option<EvoConditionsDto>,
    #[serde(default)]
    condition_display: Option<String>,
}

#[derive(Deserialize)]
struct EvolutionCheckDto {
    #[serde(default)]
    available_evolutions: Vec<AvailableEvolutionDto>,
}

/// 进化条件检查（可进化路线列表，条件文案服务端拼好或按类型回退）。
pub fn evolution_check(
    pet_id: u64,
    on_done: Box<dyn FnOnce(Result<Vec<crate::state::AvailableEvolution>, String>)>,
) {
    request(
        "evolution",
        &format!("check&pet_id={pet_id}"),
        None,
        Box::new(|result: Result<EvolutionCheckDto, String>| {
            on_done(result.map(|dto| {
                dto.available_evolutions
                    .into_iter()
                    .map(|e| {
                        let (reason, condition_display) = match e.conditions {
                            Some(c) => {
                                let fallback =
                                    e.condition_display.clone().unwrap_or_else(|| {
                                        match e.evolution_type.as_str() {
                                            "level" => format!(
                                                "等级达到 Lv.{}",
                                                c.details.level_requirement.unwrap_or(0)
                                            ),
                                            "item" => "需要使用进化道具".to_string(),
                                            "good" => format!(
                                                "亲密度达到 {}",
                                                c.details.intimacy_requirement.unwrap_or(0)
                                            ),
                                            _ => c.reason.clone(),
                                        }
                                    });
                                (c.reason, Some(fallback))
                            }
                            None => (String::new(), e.condition_display.clone()),
                        };
                        crate::state::AvailableEvolution {
                            to_id: e.to_id,
                            to_name: e.to_name,
                            can_evolve: e.can_evolve,
                            reason,
                            condition_display,
                        }
                    })
                    .collect()
            }))
        }),
    );
}

#[derive(Deserialize)]
struct EvoPathNodeDto {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    type_1: String,
    #[serde(default)]
    type_2: Option<String>,
    #[serde(default)]
    condition_display: String,
}

#[derive(Deserialize)]
struct EvoPathResponseDto {
    #[serde(default)]
    pokemon_id: u64,
    #[serde(default)]
    pokemon_name: String,
    #[serde(default)]
    pokemon_type1: String,
    #[serde(default)]
    pokemon_type2: Option<String>,
    #[serde(default)]
    forward: Vec<EvoPathNodeDto>,
    #[serde(default)]
    backward: Vec<EvoPathNodeDto>,
}

/// 进化路径（pmid = 物种 ID，非宠物实例 ID）。
pub fn evolution_path(
    pmid: u64,
    on_done: Box<dyn FnOnce(Result<crate::state::EvolutionPathData, String>)>,
) {
    fn node(n: EvoPathNodeDto) -> crate::state::EvolutionPathNode {
        crate::state::EvolutionPathNode {
            id: n.id,
            name: n.name,
            type_1: n.type_1,
            type_2: n.type_2,
            condition_display: n.condition_display,
        }
    }
    request(
        "evolution",
        &format!("evolution_path&pmid={pmid}"),
        None,
        Box::new(|result: Result<EvoPathResponseDto, String>| {
            on_done(result.map(|dto| crate::state::EvolutionPathData {
                pokemon_id: dto.pokemon_id,
                pokemon_name: dto.pokemon_name,
                pokemon_type1: dto.pokemon_type1,
                pokemon_type2: dto.pokemon_type2,
                forward: dto.forward.into_iter().map(node).collect(),
                backward: dto.backward.into_iter().map(node).collect(),
            }))
        }),
    );
}

/// 执行进化（to_id 指定目标形态；返回新形态名）。
pub fn evolve(pet_id: u64, to_id: u64, on_done: Box<dyn FnOnce(Result<String, String>)>) {
    let body = serde_json::json!({ "pet_id": pet_id, "to_id": to_id }).to_string();
    #[derive(Deserialize)]
    struct EvolveDto {
        #[serde(default)]
        new_name: String,
    }
    request(
        "evolution",
        "evolve",
        Some(body),
        Box::new(|result: Result<EvolveDto, String>| on_done(result.map(|d| d.new_name))),
    );
}

// ===========================================================================
// 仓库（放生 / 设为首位 / 移动）
// ===========================================================================

/// 放生：POST `{id}`。
pub fn release_pokemon(pokemon_id: u64, on_done: Box<dyn FnOnce(Result<(), String>)>) {
    let body = serde_json::json!({ "id": pokemon_id }).to_string();
    request_unit("pokemon", "release", Some(body), None, on_done);
}

/// 设为首位。
pub fn set_first_pokemon(pokemon_id: u64, on_done: Box<dyn FnOnce(Result<(), String>)>) {
    // 旧版 post_empty_unit：无请求体的 POST，只看 success。
    request_unit(
        "pokemon",
        &format!("set_first&pokemon_id={pokemon_id}"),
        Some(String::new()),
        None,
        on_done,
    );
}

/// 移动宠物：site 2 = 背包队伍，3 = 仓库。
pub fn move_pokemon_to_site(
    pokemon_id: u64,
    site: u8,
    on_done: Box<dyn FnOnce(Result<(), String>)>,
) {
    // 旧版 post_empty_unit：无请求体的 POST，只看 success。
    request_unit(
        "pokemon",
        &format!("move_pokemon&pokemon_id={pokemon_id}&site={site}"),
        Some(String::new()),
        None,
        on_done,
    );
}

// ===========================================================================
// 战斗（adventure + battle）
// ===========================================================================

/// 旧版 `battle_timeout` 的期限（毫秒）：战斗端点与带 [`Timeout`] 的一般端点
/// 都按它判超时。
pub const BATTLE_TIMEOUT_MS: i32 = 15_000;

/// 一次 HTTP 响应：状态码 + 正文。`status` 为 None 表示桥不可用、走了
/// `fetch-promise`（状态码丢失）且信封里也没有 `code`。
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: Option<u16>,
    pub body: String,
}

/// 传输层失败：网络断开、超时、响应不成形。
#[derive(Debug, Clone, PartialEq)]
pub enum HttpError {
    Network(String),
    Timeout,
    Malformed(String),
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HttpError::Network(message) => write!(f, "网络错误: {message}"),
            // 旧版 battle_timeout 超时文案
            HttpError::Timeout => f.write_str("连接超时，请重试确认结果"),
            HttpError::Malformed(message) => f.write_str(message),
        }
    }
}

/// 战斗端点的请求核心：带状态码、15 秒期限（旧版 `battle_timeout`）。
///
/// 状态码经 `storage::fetch_with_status`（内联脚本桥）拿到；桥不可用时退回
/// `fetch-promise`，状态码改读信封里的 `code`（PHP `api_error` 把 HTTP 状态
/// 同时写进 `code`），再没有就是 None。
pub fn http_request(
    endpoint: &str,
    action_and_query: &str,
    body: Option<&str>,
    on_done: Box<dyn FnOnce(Result<HttpResponse, HttpError>)>,
) {
    let url =
        format!("/plugin.php?id=pokemon:pokemon&endpoint={endpoint}&action={action_and_query}");
    let options = match body {
        Some(payload) => serde_json::json!({ "method": "POST", "body": payload }).to_string(),
        None => r#"{"method":"GET"}"#.to_string(),
    };
    if crate::storage::available() {
        crate::storage::fetch_with_status(&url, &options, on_done);
        return;
    }
    tairitsu_web::fetch_text_with_options(
        &url,
        &options,
        Box::new(move |resp| {
            on_done(match resp {
                Ok(text) => {
                    let status = serde_json::from_str::<Envelope<serde_json::Value>>(&text)
                        .ok()
                        .and_then(|env| env.code);
                    Ok(HttpResponse { status, body: text })
                }
                Err(e) => Err(HttpError::Network(e)),
            })
        }),
    );
}

/// 非 2xx 时的错误文案（旧版 `send_ok`）：优先取信封里的 `error` 字段，
/// 解析不出就回退为带状态码与正文预览的 HTTP 错误。
fn http_error(status: u16, body: &str) -> String {
    if let Ok(env) = serde_json::from_str::<Envelope<serde_json::Value>>(body) {
        if let Some(error) = env.error {
            return error;
        }
    }
    format!(
        "HTTP error {}: {}",
        status,
        body.chars().take(200).collect::<String>()
    )
}

/// 战斗相关的读（恢复 / 地图 / 道具 / 精灵球 / 战报）：带状态码与期限的 GET，
/// 非 2xx 折成信封 error，其余按信封解包 data。
fn battle_get<T: DeserializeOwned + 'static>(
    endpoint: &str,
    action_and_query: &str,
    on_done: Box<dyn FnOnce(Result<T, String>)>,
) {
    http_request(
        endpoint,
        action_and_query,
        None,
        Box::new(|result| {
            on_done(result.map_err(|e| e.to_string()).and_then(|resp| {
                if let Some(status) = resp.status.filter(|s| !(200..300).contains(s)) {
                    return Err(http_error(status, &resp.body));
                }
                parse_envelope(&resp.body)
            }))
        }),
    );
}

/// 战斗动作结果：新场景或 PP 恢复道具的技能选择。
#[derive(Clone)]
// 两个变体只在动作回调里各构造一次、立刻被匹配掉，装 Box 省下的栈空间不值得
// 多一次分配与解引用。
#[allow(clippy::large_enum_variant)]
pub enum BattleMutation {
    Scene(crate::battle_types::BattleScene),
    Selection(crate::battle_types::SkillSelection),
}

fn parse_battle_mutation(v: serde_json::Value) -> Result<BattleMutation, String> {
    if v.get("requires_skill_selection").is_some() {
        let sel: crate::battle_types::SkillSelection =
            serde_json::from_value(v).map_err(|e| format!("响应解析失败: {e}"))?;
        Ok(BattleMutation::Selection(sel))
    } else {
        let scene: crate::battle_types::BattleScene =
            serde_json::from_value(v).map_err(|e| format!("响应解析失败: {e}"))?;
        Ok(BattleMutation::Scene(scene))
    }
}

/// 恢复当前战斗：Ok(None) = 没有进行中的战斗。
///
/// 与 Dioxus 版 `recover_current_battle` 同一套判定：按 HTTP 状态码 404 折成
/// None（不看错误文案——PHP 回 'No active battle'，测试夹具回中文）；其余
/// 非 2xx 取信封 error；连接失败是「无法连接服务器」。
pub fn recover_current_battle(
    on_done: Box<dyn FnOnce(Result<Option<crate::battle_types::BattleScene>, String>)>,
) {
    http_request(
        "battle",
        "recover",
        None,
        Box::new(|result| {
            let outcome = match result {
                Err(HttpError::Network(_)) => Err("无法连接服务器".to_string()),
                Err(e) => Err(e.to_string()),
                Ok(resp) => {
                    if resp.status == Some(404) {
                        Ok(None)
                    } else if let Some(status) = resp.status.filter(|s| !(200..300).contains(s)) {
                        Err(http_error(status, &resp.body))
                    } else {
                        parse_envelope::<crate::battle_types::BattleScene>(&resp.body).map(Some)
                    }
                }
            };
            on_done(outcome)
        }),
    );
}

/// 战斗动作失败。`uncertain` 为真表示网络断线、超时或响应不完整——服务端
/// 可能已执行，必须保留原 request_id 供重试确认；否则是服务端明确拒绝
/// （状态冲突、参数错误），清掉待确认动作即可。
#[derive(Debug, Clone, PartialEq)]
pub struct BattleActionError {
    pub message: String,
    pub uncertain: bool,
}

impl std::fmt::Display for BattleActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// 执行战斗动作（start/turn/flee/capture/use_item/use_item_on_skill/
/// switch_pokemon/replace_pokemon），按状态码分流（旧版
/// `perform_battle_action`）：
/// - 传输失败 / 超时 / 401 / 403 / 响应不成形 / 5xx → uncertain；
/// - `success:false` 或 4xx → 信封 error（缺省「战斗状态已改变，请重新同步。」）；
/// - 其余按 data 解析，解不出 → uncertain（「服务器返回的战斗资料不完整。」）。
pub fn perform_battle_action(
    pending: &crate::state::PendingBattleAction,
    on_done: Box<dyn FnOnce(Result<BattleMutation, BattleActionError>)>,
) {
    let body = serde_json::to_string(&pending.request).unwrap_or_default();
    let uncertain = |message: String| BattleActionError {
        message,
        uncertain: true,
    };
    http_request(
        "battle",
        &pending.action,
        Some(&body),
        Box::new(move |result| {
            let (status, text) = match result {
                Ok(resp) => (resp.status, resp.body),
                Err(HttpError::Network(_)) => {
                    return on_done(Err(uncertain("连接中断，操作结果尚未确认。".to_string())));
                }
                Err(HttpError::Timeout) => {
                    return on_done(Err(uncertain("连接超时，请重试确认结果".to_string())));
                }
                Err(HttpError::Malformed(message)) => return on_done(Err(uncertain(message))),
            };
            if matches!(status, Some(401) | Some(403)) {
                return on_done(Err(uncertain(
                    "登录或验证已过期，请重新登录并刷新页面，再重试确认原操作结果。".to_string(),
                )));
            }
            let envelope: Envelope<serde_json::Value> = match serde_json::from_str(&text) {
                Ok(envelope) => envelope,
                Err(_) => {
                    return on_done(Err(uncertain(
                        "服务器响应不完整，操作结果尚未确认。".to_string(),
                    )));
                }
            };
            if status.is_some_and(|s| s >= 500) {
                return on_done(Err(uncertain(
                    "服务器暂时无法回应，操作结果尚未确认。".to_string(),
                )));
            }
            if !envelope.success || status.is_some_and(|s| s >= 400) {
                return on_done(Err(BattleActionError {
                    message: envelope
                        .error
                        .unwrap_or_else(|| "战斗状态已改变，请重新同步。".to_string()),
                    uncertain: false,
                }));
            }
            match parse_battle_mutation(envelope.data.unwrap_or(serde_json::Value::Null)) {
                Ok(mutation) => on_done(Ok(mutation)),
                Err(_) => on_done(Err(uncertain("服务器返回的战斗资料不完整。".to_string()))),
            }
        }),
    );
}

#[derive(Deserialize)]
struct MapsResponseDto {
    #[serde(default)]
    maps: Vec<crate::battle_types::MapInfo>,
}

pub fn get_maps(on_done: Box<dyn FnOnce(Result<Vec<crate::battle_types::MapInfo>, String>)>) {
    battle_get(
        "battle",
        "maps",
        Box::new(|result: Result<MapsResponseDto, String>| on_done(result.map(|dto| dto.maps))),
    );
}

#[derive(Deserialize)]
struct BattleItemsDto {
    #[serde(default)]
    items: Vec<crate::battle_types::BattleItem>,
}

pub fn get_battle_items(
    on_done: Box<dyn FnOnce(Result<Vec<crate::battle_types::BattleItem>, String>)>,
) {
    battle_get(
        "battle",
        "get_battle_items",
        Box::new(|result: Result<BattleItemsDto, String>| on_done(result.map(|dto| dto.items))),
    );
}

/// 战斗球结果别名。
pub type BattleBallsResult = Result<Vec<crate::state::InventoryItem>, String>;

/// 战斗精灵球：背包接口 type=2 的第一页（id 为物品类型 ID）。
pub fn get_battle_balls(on_done: Box<dyn FnOnce(BattleBallsResult)>) {
    battle_get(
        "user",
        "inventory&page=1&type=2",
        Box::new(|result: Result<InventoryDto, String>| {
            on_done(result.map(|dto| {
                dto.items
                    .into_iter()
                    .map(|i| crate::state::InventoryItem {
                        id: i.id,
                        type_id: i.type_id,
                        item_type: i.item_type,
                        use_target: i.use_target,
                        name: i.name,
                        description: i.description,
                        image: i.image,
                        quantity: i.quantity,
                        type_name: i.type_name,
                    })
                    .collect()
            }))
        }),
    );
}

/// 战报结果：完整响应（含逐回合分组与可复制的 bbcode）。
pub type BattleLogResult = Result<crate::battle_types::BattleLogResponse, String>;

pub fn get_battle_log(battle_id: u64, on_done: Box<dyn FnOnce(BattleLogResult)>) {
    battle_get(
        "battle",
        &format!("battle_log&battle_id={battle_id}"),
        Box::new(|result: Result<crate::battle_types::BattleLogResponse, String>| on_done(result)),
    );
}

// ===========================================================================
// 帖子徽章（刷新 / 隐藏），对齐 Dioxus 版 sidebar 的 refresh_forum_badge
// ===========================================================================

#[derive(Clone, Debug, Default, Deserialize)]
pub struct BadgeStatus {
    #[serde(default)]
    pub hidden: bool,
}

/// 刷新帖子侧栏徽章；`hide=true` 清空徽章数据（隐藏宠物）。
pub fn refresh_forum_badge(hide: bool, on_done: Box<dyn FnOnce(Result<BadgeStatus, String>)>) {
    request_timed(
        "user",
        "refresh_badge",
        Some(serde_json::json!({ "hide": hide }).to_string()),
        Some(Timeout::Write),
        Box::new(|result: Result<BadgeStatus, String>| on_done(result)),
    );
}

/// 查询徽章当前是否隐藏。
pub fn badge_status(on_done: Box<dyn FnOnce(Result<BadgeStatus, String>)>) {
    request_timed(
        "user",
        "badge_status",
        None,
        Some(Timeout::Read),
        Box::new(|result: Result<BadgeStatus, String>| on_done(result)),
    );
}
