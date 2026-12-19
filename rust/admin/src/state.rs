//! 后台持久状态。

use tairitsu_hooks::{use_signal, ReactiveSignal};

/// 后台路由（对齐 Dioxus 版 AdminRoute；未移植页面在导航中占位）。
#[derive(Clone, Copy, PartialEq)]
pub enum AdminRoute {
    GlobalConfig,
    PokemonData,
    ItemData,
    MapData,
    UserData,
    EvolutionData,
    SkillType,
    EffectData,
}

impl AdminRoute {
    pub fn key(self) -> &'static str {
        match self {
            AdminRoute::GlobalConfig => "global-config",
            AdminRoute::PokemonData => "pokemon-data",
            AdminRoute::ItemData => "item-data",
            AdminRoute::MapData => "map-data",
            AdminRoute::UserData => "user-data",
            AdminRoute::EvolutionData => "evolution-data",
            AdminRoute::SkillType => "skill-type",
            AdminRoute::EffectData => "effect-data",
        }
    }

    /// 导航文案：与 Dioxus 版 `router.rs` 的 `all_routes` 逐字一致（浏览器
    /// 回归按 `getByRole('button', { name: '地图设定' })` 点导航）。
    pub fn title(self) -> &'static str {
        match self {
            AdminRoute::GlobalConfig => "全局配置",
            AdminRoute::PokemonData => "宠物数据",
            AdminRoute::ItemData => "道具数据",
            AdminRoute::MapData => "地图设定",
            AdminRoute::UserData => "用户数据",
            AdminRoute::EvolutionData => "进化路线",
            AdminRoute::SkillType => "技能数据",
            AdminRoute::EffectData => "效果管理",
        }
    }

    /// 该路由是否已移植到 tairitsu。
    pub fn ported(self) -> bool {
        // 八个数据页都已移植（切片 1-7）；保留该函数是为了后续新增路由
        // 时导航徽章仍能自动生效。
        true
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

/// 一条应用级提示（Dioxus `AdminToast`）。
#[derive(Clone, PartialEq, Debug)]
pub struct AdminToast {
    pub id: u64,
    pub kind: ToastKind,
    pub message: String,
}

thread_local! {
    /// 提示栈：Dioxus 版是 `ADMIN_TOASTS` 全局信号，这里是对应的线程局部。
    static TOASTS: std::cell::RefCell<Vec<AdminToast>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static TOAST_COUNTER: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// 当前提示栈的快照（提示宿主每帧读一次）。
pub fn toasts() -> Vec<AdminToast> {
    TOASTS.with(|list| list.borrow().clone())
}

pub fn hide_toast(id: u64) {
    TOASTS.with(|list| list.borrow_mut().retain(|toast| toast.id != id));
    remount();
}

/// 入栈一条提示（Dioxus `push_toast`）：错误提示替换掉已有的错误提示；
/// 满 3 条时挤掉最旧的；错误提示不自动消失，其余 3 秒后收起。
pub fn push_toast(kind: ToastKind, message: String) {
    let id = TOASTS.with(|list| {
        let mut list = list.borrow_mut();
        if kind == ToastKind::Error {
            list.retain(|toast| toast.kind != ToastKind::Error);
        }
        if list.len() >= 3 {
            list.remove(0);
        }
        let id = TOAST_COUNTER.with(|counter| {
            let next = counter.get();
            counter.set(next + 1);
            next
        });
        list.push(AdminToast { id, kind, message });
        id
    });
    if kind != ToastKind::Error {
        schedule_hide(id, 3000);
    }
    remount();
}

#[cfg(target_family = "wasm")]
fn schedule_hide(id: u64, delay_ms: i32) {
    use tairitsu_vdom::platform::TimerOps;
    if let Ok(platform) = tairitsu_web::WitPlatform::new() {
        platform.set_timeout(Box::new(move || hide_toast(id)), delay_ms);
    }
}

#[cfg(not(target_family = "wasm"))]
fn schedule_hide(_id: u64, _delay_ms: i32) {}

fn remount() {
    #[cfg(target_family = "wasm")]
    crate::request_remount();
}

/// 弹一条应用级提示。第一个参数保留是为了不动调用点的形状；提示已归
/// 应用级的提示栈（见 [`push_toast`]），页面状态自己不再各存一份。
pub fn show_toast_silent(_state: &GlobalConfigState, kind: ToastKind, message: String) {
    push_toast(kind, message);
}

/// 全局配置页状态（对齐 Dioxus `GlobalConfigState`）。
///
/// 配置以 JSON 文本承载：`saved_json` 是服务端最后一次给的，`draft` 是
/// 表单当前内容；`initialized` 为假表示还没成功读过一次，此时表单整块
/// 禁用、也不能保存（防止把默认值当配置写回去）。
#[derive(Clone)]
pub struct GlobalConfigState {
    pub component_id: std::cell::Cell<u32>,
    /// 成功读取过一次配置。
    pub initialized: ReactiveSignal<bool>,
    /// 读取 / 保存进行中。
    pub loading: ReactiveSignal<bool>,
    /// 最近一次读取失败的原因；有值时页面不自动重试（对齐 Dioxus 版：用户
    /// 点「重新读取配置」才再发请求）。
    pub load_error: ReactiveSignal<Option<String>>,
    /// 服务端返回的原文（美化后）。
    pub saved_json: ReactiveSignal<String>,
    /// 编辑框当前内容。
    pub draft: ReactiveSignal<String>,
}

impl GlobalConfigState {
    pub fn new() -> Self {
        Self {
            component_id: std::cell::Cell::new(0),
            initialized: use_signal(|| false),
            loading: use_signal(|| false),
            load_error: use_signal(|| None),
            saved_json: use_signal(String::new),
            draft: use_signal(String::new),
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.initialized.get() && self.draft.get() != self.saved_json.get()
    }
}

impl Default for GlobalConfigState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for GlobalConfigState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlobalConfigState").finish()
    }
}

/// 新闻公告条目（config.news_announcements 的元素）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewsAnnouncement {
    pub title: String,
    pub url: String,
}

/// 全局配置的分节表单状态（切片 14）。
///
/// Dioxus 版的配置页是分节表单 + 一个新闻公告列表编辑器；admin 先前只有
/// 裸 JSON 文本框。这里补上表单化：字段用字符串信号承载（输入框直绑），
/// 提交时按原始配置对象的键写回，未在表单里建模的键原样保留。
///
/// 关于 JSON 树：Dioxus 的 `JsonPanel` / `JsonEditorField` 从初始 commit
/// 起就没有任何渲染调用点（只在文件里定义），属于死代码，因此不移植。
#[derive(Clone)]
pub struct ConfigFormState {
    /// 公告列表编辑弹窗是否打开。
    pub ann_open: ReactiveSignal<bool>,
    /// 正在编辑的条目下标；None = 新增。
    pub ann_editing: ReactiveSignal<Option<usize>>,
    pub ann_title: ReactiveSignal<String>,
    pub ann_url: ReactiveSignal<String>,
    /// 表单模式 / 原始 JSON 模式。
    pub raw_mode: ReactiveSignal<bool>,
}

impl ConfigFormState {
    pub fn new() -> Self {
        Self {
            ann_open: use_signal(|| false),
            ann_editing: use_signal(|| None),
            ann_title: use_signal(String::new),
            ann_url: use_signal(String::new),
            raw_mode: use_signal(|| false),
        }
    }
}

impl Default for ConfigFormState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ConfigFormState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigFormState").finish()
    }
}

/// 通用数据列表页状态（切片 2 定型、切片 3 起复用）。
///
/// 与 Dioxus 版 ListPageState 对应：rows 保留原始 JSON（显示字段渲染时
/// 取，缺字段回退），装载守卫是 busy + loaded 组合（防重挂活锁）。
#[derive(Clone)]
pub struct ListState {
    pub component_id: std::cell::Cell<u32>,
    /// None = 首次加载中；Some(Err) = 加载失败。
    pub loaded: ReactiveSignal<Option<Result<(), String>>>,
    pub rows: ReactiveSignal<Vec<serde_json::Value>>,
    pub total: ReactiveSignal<u64>,
    pub loaded_count: ReactiveSignal<u64>,
    pub busy: ReactiveSignal<bool>,
    /// 筛选中（filter 结果不分页，隐藏加载更多）。
    pub filtered: ReactiveSignal<bool>,
    pub err: ReactiveSignal<Option<String>>,
    // 筛选输入：ID（equal）+ 名称（contains）+ 两个实体特定筛选。
    pub f_id: ReactiveSignal<String>,
    pub f_name: ReactiveSignal<String>,
    pub f_a: ReactiveSignal<String>,
    pub f_b: ReactiveSignal<String>,
    /// 折叠筛选面板是否展开（Dioxus 各数据页的局部信号 `show_filter_modal`）：
    /// 由底部 dock 的「筛选」按钮切换，默认收起。每张表各一份，换页互不影响。
    pub filter_open: ReactiveSignal<bool>,
    /// 四个筛选字段是否启用（Dioxus `FilterFieldState.enabled`；下标顺序同
    /// 四个输入：ID / 名称 / a / b）。未启用的字段不参与筛选、控件禁用；初始
    /// 全关，「重置筛选」也全关——与 Dioxus 一致。
    pub f_on: ReactiveSignal<[bool; 4]>,
    /// 四个筛选字段当前的 operator 键（Dioxus `field.operator`，顺序同上）。
    /// None = 沿用 `EntitySpec` 给的默认 operator；用户在下拉里改过才有值。
    pub f_op: ReactiveSignal<[Option<String>; 4]>,
}

impl ListState {
    pub fn new() -> Self {
        Self {
            component_id: std::cell::Cell::new(0),
            loaded: use_signal(|| None),
            rows: use_signal(Vec::new),
            total: use_signal(|| 0u64),
            loaded_count: use_signal(|| 0u64),
            busy: use_signal(|| false),
            filtered: use_signal(|| false),
            err: use_signal(|| None),
            f_id: use_signal(String::new),
            f_name: use_signal(String::new),
            f_a: use_signal(String::new),
            f_b: use_signal(String::new),
            filter_open: use_signal(|| false),
            f_on: use_signal(|| [false; 4]),
            f_op: use_signal(|| std::array::from_fn(|_| None::<String>)),
        }
    }

    /// 第 `slot` 个筛选字段（0 ID / 1 名称 / 2 a / 3 b）是否启用。
    pub fn filter_enabled(&self, slot: usize) -> bool {
        self.f_on.get().get(slot).copied().unwrap_or(false)
    }

    pub fn set_filter_enabled(&self, slot: usize, enabled: bool) {
        let mut flags = self.f_on.get();
        if let Some(flag) = flags.get_mut(slot) {
            *flag = enabled;
            self.f_on.inner().set(flags);
        }
    }

    /// 第 `slot` 个筛选字段当前选中的 operator；None = 用 `EntitySpec` 的默认。
    pub fn filter_operator(&self, slot: usize) -> Option<String> {
        self.f_op.get().get(slot).cloned().flatten()
    }

    pub fn set_filter_operator(&self, slot: usize, operator: Option<String>) {
        let mut ops = self.f_op.get();
        if let Some(op) = ops.get_mut(slot) {
            *op = operator;
            self.f_op.inner().set(ops);
        }
    }
}

impl Default for ListState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ListState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ListState").finish()
    }
}

/// 实体列表配置：动作名 + 实体特定筛选（f_a/f_b）的服务端 tag 与
/// operator + 输入框占位文案。切片 3 起每个数据页一份。
#[derive(Clone, Copy)]
pub struct EntitySpec {
    /// 如 "pokemon_type"（拼进 list::/count::/filter::）。
    pub entity: &'static str,
    pub title: &'static str,
    /// f_a 筛选；None 则该输入框不渲染。
    pub a: Option<FilterSpec>,
    pub b: Option<FilterSpec>,
    /// ID 筛选的服务端 tag（绝大多数实体是「ID」，用户页是「UID」）。
    pub id_tag: &'static str,
    /// 名称筛选的服务端 tag（绝大多数实体是「名称」，用户页是「昵称」）。
    pub name_tag: &'static str,
    /// 名称筛选的 operator（默认 contains；用户页昵称也用 contains）。
    pub name_operator: &'static str,
    /// 名称输入框占位（如「名称（包含）」；进化页是「进化来源」）。
    pub name_placeholder: &'static str,
}

#[derive(Clone, Copy)]
pub struct FilterSpec {
    /// 服务端 filter 的 tag（如「宠物类型」「类型」）。
    pub tag: &'static str,
    pub operator: &'static str,
    pub placeholder: &'static str,
    /// 字段类型（Dioxus `FilterConditionType`）：决定筛选面板里 operator
    /// 下拉的选项与值输入框的类型。
    pub kind: FilterKind,
}

/// 筛选字段的类型（Dioxus `FilterConditionType`，只保留数据页用到的三种）。
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FilterKind {
    /// 主键：operator 只有「=」。
    Id,
    /// 文本：operator「包含 / 不包含」，文本输入框。
    Text,
    /// 数字：operator =, ≠, >, ≥, <, ≤，数字输入框。
    Number,
}

/// 宝可梦数据（切片 2 实例化）。
pub const POKEMON_SPEC: EntitySpec = EntitySpec {
    entity: "pokemon_type",
    title: "宠物数据",
    a: Some(FilterSpec {
        tag: "宠物类型",
        operator: "contains",
        placeholder: "属性（如火）",
        kind: FilterKind::Text,
    }),
    b: None,
    id_tag: "ID",
    name_tag: "名称",
    name_operator: "contains",
    name_placeholder: "名称（包含）",
};

/// 道具数据（切片 3 实例化）。类型筛选对数字列（1药品/2球/3素材/4强化/5装备）。
/// 标题与 Dioxus 页头的 h2 一致（「道具数据」）。
pub const ITEM_SPEC: EntitySpec = EntitySpec {
    entity: "item_type",
    title: "道具数据",
    a: Some(FilterSpec {
        tag: "类型",
        operator: "contains",
        placeholder: "类型（1药品/2球/3素材/4强化/5装备）",
        kind: FilterKind::Text,
    }),
    b: Some(FilterSpec {
        tag: "价格",
        operator: "greater_or_equal",
        placeholder: "价格 ≥",
        kind: FilterKind::Number,
    }),
    id_tag: "ID",
    name_tag: "名称",
    name_operator: "contains",
    name_placeholder: "名称（包含）",
};

/// 地图设定（切片 4 实例化）。地形筛选传英文 snake_case 名
/// （服务端 translate_map_full_name_to_alpha 转单字符）；等级筛选走数字列。
/// 标题与 Dioxus 页头的 h2 一致（「地图设定」）。
pub const MAP_SPEC: EntitySpec = EntitySpec {
    entity: "map_info",
    title: "地图设定",
    a: Some(FilterSpec {
        tag: "地形类型",
        operator: "equal",
        placeholder: "地形（如 plain/grass/sea/cave）",
        kind: FilterKind::Text,
    }),
    b: Some(FilterSpec {
        tag: "野怪最低等级",
        operator: "greater_or_equal",
        placeholder: "最低等级 ≥",
        kind: FilterKind::Number,
    }),
    id_tag: "ID",
    name_tag: "名称",
    name_operator: "contains",
    name_placeholder: "名称（包含）",
};

/// 用户数据（切片 5 实例化）。ID 筛选的 tag 是「UID」，名称是「昵称」
/// （服务端按 common_member.username 反查 uid）；胜场/金钱走数字列。
pub const USER_SPEC: EntitySpec = EntitySpec {
    entity: "user_info",
    title: "用户数据",
    a: Some(FilterSpec {
        tag: "胜场",
        operator: "greater_or_equal",
        placeholder: "胜场 ≥",
        kind: FilterKind::Number,
    }),
    b: Some(FilterSpec {
        tag: "金钱",
        operator: "greater_or_equal",
        placeholder: "金钱 ≥",
        kind: FilterKind::Number,
    }),
    id_tag: "UID",
    name_tag: "昵称",
    name_operator: "contains",
    name_placeholder: "用户名（包含）",
};

/// 进化链数据（切片 6 实例化）。无「名称」概念：name 槽位承载「进化来源」，
/// a 槽位承载「进化目标」（两者服务端都按 pm_data.name 反查 id）。
pub const EVOLUTION_SPEC: EntitySpec = EntitySpec {
    entity: "evolution_info",
    title: "进化链数据",
    a: Some(FilterSpec {
        tag: "进化目标",
        operator: "contains",
        placeholder: "进化目标（宠物名）",
        kind: FilterKind::Text,
    }),
    b: None,
    id_tag: "ID",
    name_tag: "进化来源",
    name_operator: "contains",
    name_placeholder: "进化来源（宠物名）",
};

/// 技能数据（切片 7a 实例化）。「可用此的种族」是数字 ID（服务端按
/// available_pokemons 里的 ",id," 模式匹配）。
pub const SKILL_SPEC: EntitySpec = EntitySpec {
    entity: "skill_type",
    title: "技能数据",
    a: Some(FilterSpec {
        tag: "可用此的种族",
        operator: "contains",
        placeholder: "种族 ID（如 25 皮卡丘）",
        kind: FilterKind::Text,
    }),
    b: None,
    id_tag: "ID",
    name_tag: "名称",
    name_operator: "contains",
    name_placeholder: "名称（包含）",
};

/// 效果数据（切片 7b 实例化）。服务端没有 filter_effect_data，
/// 前端也不提供筛选（与 Dioxus 版一致，只 list/count + 分页）。
pub const EFFECT_SPEC: EntitySpec = EntitySpec {
    entity: "effect_data",
    title: "效果数据",
    a: None,
    b: None,
    id_tag: "ID",
    name_tag: "名称",
    name_operator: "contains",
    name_placeholder: "名称（包含）",
};

/// 宝可梦编辑弹窗状态（切片 8）。
///
/// 表单值以字符串/布尔的扁平结构保存（输入框直接绑定），提交时组装成
/// 服务端要求的完整 PokemonType JSON；`extra_json` 兜底承载表单未覆盖的
/// 字段（map_ids/evolution_info_ids/drop_money_range 等），保持载荷完整。
#[derive(Clone)]
pub struct PokemonEditorState {
    pub open: ReactiveSignal<bool>,
    /// None = 新增；Some(id) = 编辑现有。
    pub editing_id: ReactiveSignal<Option<u64>>,
    pub name: ReactiveSignal<String>,
    pub description: ReactiveSignal<String>,
    pub cost: ReactiveSignal<String>,
    pub is_selling: ReactiveSignal<bool>,
    /// 六项初始个体值（0-255）。
    pub stat: ReactiveSignal<[String; 6]>,
    /// 六项初始努力值（0-3）。
    pub base: ReactiveSignal<[String; 6]>,
    /// 双属性（中文名，空串 = 无）。
    pub kind1: ReactiveSignal<String>,
    pub kind2: ReactiveSignal<String>,
    pub is_legendary: ReactiveSignal<bool>,
    /// 表单未覆盖字段的 JSON 原文（新建时给出默认骨架）。
    pub extra_json: ReactiveSignal<String>,
    pub saving: ReactiveSignal<bool>,
    pub err: ReactiveSignal<Option<String>>,
}

impl PokemonEditorState {
    pub fn new() -> Self {
        Self {
            open: use_signal(|| false),
            editing_id: use_signal(|| None),
            name: use_signal(String::new),
            description: use_signal(String::new),
            cost: use_signal(String::new),
            is_selling: use_signal(|| false),
            stat: use_signal(|| std::array::from_fn(|_| String::new())),
            base: use_signal(|| std::array::from_fn(|_| String::new())),
            kind1: use_signal(String::new),
            kind2: use_signal(String::new),
            is_legendary: use_signal(|| false),
            extra_json: use_signal(|| "{}".to_string()),
            saving: use_signal(|| false),
            err: use_signal(|| None),
        }
    }
}

impl Default for PokemonEditorState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for PokemonEditorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PokemonEditorState").finish()
    }
}

/// 物品编辑弹窗状态（切片 9）。
///
/// 服务端 `item_type` 的载荷分四块：基本信息、tag（带附加值的枚举）、
/// limits、effects。effects 是 11 个数值，用定长数组承载，键序见
/// `ITEM_EFFECT_KEYS`。
///
/// 注意：Dioxus 版的「恢复技能 PP / 恢复 PP 数量」两个输入框在服务端
/// 没有对应列（`new_item_effects` 不读、`set_item_type` 不写），属于
/// 从不落库的死字段，这里不移植。
#[derive(Clone)]
pub struct ItemEditorState {
    pub open: ReactiveSignal<bool>,
    pub editing_id: ReactiveSignal<Option<u64>>,
    pub name: ReactiveSignal<String>,
    pub img_name: ReactiveSignal<String>,
    pub description: ReactiveSignal<String>,
    pub price: ReactiveSignal<String>,
    pub is_selling: ReactiveSignal<bool>,
    /// 类型：drug/ball/evolution/armor/special（服务端只认这五种；
    /// Dioxus 选项里的 enhance 没有 translator 分支，提交必报错）。
    pub tag_kind: ReactiveSignal<String>,
    /// 类型附加值：球/素材 ID、装备部位（head/necklace/weapon/armor）、
    /// 特殊物品标识文本；药品忽略。
    pub tag_value: ReactiveSignal<String>,
    pub min_level: ReactiveSignal<String>,
    /// 种族限制（中文名，空串 = 无）。
    pub kind_require: ReactiveSignal<String>,
    pub effects: ReactiveSignal<[String; 11]>,
    pub saving: ReactiveSignal<bool>,
    pub err: ReactiveSignal<Option<String>>,
}

impl ItemEditorState {
    pub fn new() -> Self {
        Self {
            open: use_signal(|| false),
            editing_id: use_signal(|| None),
            name: use_signal(String::new),
            img_name: use_signal(String::new),
            description: use_signal(String::new),
            price: use_signal(String::new),
            is_selling: use_signal(|| false),
            tag_kind: use_signal(|| "drug".to_string()),
            tag_value: use_signal(String::new),
            min_level: use_signal(String::new),
            kind_require: use_signal(String::new),
            effects: use_signal(|| std::array::from_fn(|_| "0".to_string())),
            saving: use_signal(|| false),
            err: use_signal(|| None),
        }
    }
}

impl Default for ItemEditorState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ItemEditorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ItemEditorState").finish()
    }
}

/// 地图编辑弹窗状态（切片 10）。
///
/// 服务端载荷是扁平的：`{name, area_type, is_enabled, min_level, max_level,
/// min_quality, mode, experience, experience_increase_times, bosses}`，
/// `translate_map_mode_to_db_fields` 按 mode 决定写 experience=-1（boss）
/// 还是写倍率（wild），bosses 只在 boss/hybrid 下被读。
///
/// Boss 配置走二级弹窗（宠物搜索 + 等级 + 六个体值 + 倍率 + 编辑/删除，
/// UX 对等 A）；bosses_json 仍是提交时的数组存储，只是不再直接编辑原文。
#[derive(Clone)]
pub struct MapEditorState {
    pub open: ReactiveSignal<bool>,
    pub editing_id: ReactiveSignal<Option<u64>>,
    pub name: ReactiveSignal<String>,
    /// 地形单字符（l/g/p/…，服务端 translate_map_alpha_to_full_name 认的码）。
    pub area_type: ReactiveSignal<String>,
    pub is_enabled: ReactiveSignal<bool>,
    pub min_level: ReactiveSignal<String>,
    pub max_level: ReactiveSignal<String>,
    pub min_quality: ReactiveSignal<String>,
    /// 世界地图标记坐标（0-100 百分比，50/50 = 地图中心）。
    pub pos_x: ReactiveSignal<String>,
    pub pos_y: ReactiveSignal<String>,
    /// wild / boss / hybrid
    pub mode: ReactiveSignal<String>,
    pub experience: ReactiveSignal<String>,
    pub experience_increase_times: ReactiveSignal<String>,
    /// bosses 数组的 JSON 原文（boss/hybrid 模式下参与提交）。
    pub bosses_json: ReactiveSignal<String>,
    // -- Boss 管理（UX 对等 A：二级弹窗，对齐 Dioxus 的 MapBoss 编辑器） --
    pub boss_open: ReactiveSignal<bool>,
    /// Some(i) = 编辑 bosses_json[i]；None = 新增。
    pub boss_editing_idx: ReactiveSignal<Option<usize>>,
    /// 0 = 未选物种。
    pub boss_species_id: ReactiveSignal<u64>,
    pub boss_species_name: ReactiveSignal<String>,
    pub boss_query: ReactiveSignal<String>,
    /// 物种搜索结果（filter_pokemon_type contains）。
    pub boss_results: ReactiveSignal<Vec<(u64, String)>>,
    pub boss_searching: ReactiveSignal<bool>,
    pub boss_level: ReactiveSignal<String>,
    /// 六项个体值文本（HP/攻/防/特攻/特防/速，0-255）。
    pub boss_ivs: ReactiveSignal<[String; 6]>,
    /// 属性倍率文本（1.0-5.0）。
    pub boss_mult: ReactiveSignal<String>,
    pub boss_err: ReactiveSignal<Option<String>>,
    // -- 野怪管理（切片 18，direct_actions；仅已保存的地图可用） --
    /// (pokemon_type_id, name) 当前地图的野怪。
    pub wild: ReactiveSignal<Vec<(u64, String)>>,
    pub wild_loading: ReactiveSignal<bool>,
    pub wild_err: ReactiveSignal<Option<String>>,
    pub wild_query: ReactiveSignal<String>,
    /// 搜索结果（filter_pokemon_type contains）。
    pub wild_results: ReactiveSignal<Vec<(u64, String)>>,
    pub wild_searching: ReactiveSignal<bool>,
    pub saving: ReactiveSignal<bool>,
    pub err: ReactiveSignal<Option<String>>,
}

impl MapEditorState {
    pub fn new() -> Self {
        Self {
            open: use_signal(|| false),
            editing_id: use_signal(|| None),
            name: use_signal(String::new),
            area_type: use_signal(|| "l".to_string()),
            is_enabled: use_signal(|| true),
            min_level: use_signal(|| "1".to_string()),
            max_level: use_signal(|| "10".to_string()),
            min_quality: use_signal(|| "0".to_string()),
            pos_x: use_signal(|| "50".to_string()),
            pos_y: use_signal(|| "50".to_string()),
            mode: use_signal(|| "wild".to_string()),
            experience: use_signal(|| "0".to_string()),
            experience_increase_times: use_signal(|| "0".to_string()),
            bosses_json: use_signal(|| "[]".to_string()),
            boss_open: use_signal(|| false),
            boss_editing_idx: use_signal(|| None),
            boss_species_id: use_signal(|| 0),
            boss_species_name: use_signal(String::new),
            boss_query: use_signal(String::new),
            boss_results: use_signal(Vec::new),
            boss_searching: use_signal(|| false),
            boss_level: use_signal(|| "50".to_string()),
            boss_ivs: use_signal(|| std::array::from_fn(|_| "0".to_string())),
            boss_mult: use_signal(|| "1.5".to_string()),
            boss_err: use_signal(|| None),
            wild: use_signal(Vec::new),
            wild_loading: use_signal(|| false),
            wild_err: use_signal(|| None),
            wild_query: use_signal(String::new),
            wild_results: use_signal(Vec::new),
            wild_searching: use_signal(|| false),
            saving: use_signal(|| false),
            err: use_signal(|| None),
        }
    }
}

impl Default for MapEditorState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for MapEditorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MapEditorState").finish()
    }
}

/// 技能编辑弹窗状态（切片 11）。
///
/// 服务端 `pm_skill` 只保存 category（物攻/特攻/其他）、element（中文属性）、
/// power 三元组，外加名称/描述/等级/次数/可学种族/effect_id。效果对象形态是
/// `{"physical_damage":[属性, 威力]}`，translator 只认这三种 category——
/// 治疗/状态等加值效果在库层面没有列，提交会直接被拒。
#[derive(Clone)]
pub struct SkillEditorState {
    pub open: ReactiveSignal<bool>,
    pub editing_id: ReactiveSignal<Option<u64>>,
    pub name: ReactiveSignal<String>,
    pub description: ReactiveSignal<String>,
    pub min_level_limit: ReactiveSignal<String>,
    pub use_times_limit: ReactiveSignal<String>,
    /// physical_damage / special_damage / others
    pub category: ReactiveSignal<String>,
    /// 中文属性名（空串 = 无，对应服务端 kind 翻译的 null 分支）。
    pub element: ReactiveSignal<String>,
    pub power: ReactiveSignal<String>,
    /// 可学种族 ID 列表（逗号分隔文本，chip 选择器的存储形态：服务端
    /// 载荷是数字数组，提交时排序去重）。
    pub available: ReactiveSignal<String>,
    // -- 可学种族 chip 选择器（UX 对等 B：对齐 Dioxus 的搜索 + chip 列表） --
    pub species_query: ReactiveSignal<String>,
    /// 搜索结果（filter_pokemon_type 名称 contains）。
    pub species_results: ReactiveSignal<Vec<(u64, String)>>,
    pub species_searching: ReactiveSignal<bool>,
    /// id → 名称缓存（chip 显示用：搜索点选即写入；编辑器打开时对既有
    /// id 后台逐个解析，上限 40 个，超出的 chip 只显示 #id）。
    pub species_names: ReactiveSignal<std::collections::BTreeMap<u64, String>>,
    /// 战斗引擎 2.0 效果模板 ID（0 = 不绑定）。
    pub effect_id: ReactiveSignal<String>,
    /// 「附加效果模板」下拉的数据源（Dioxus `use_resource(list_all_effect_data)`）：
    /// None = 尚未加载 / 加载中。
    pub effect_templates: ReactiveSignal<Option<Result<Vec<serde_json::Value>, String>>>,
    pub saving: ReactiveSignal<bool>,
    pub err: ReactiveSignal<Option<String>>,
}

impl SkillEditorState {
    pub fn new() -> Self {
        Self {
            open: use_signal(|| false),
            editing_id: use_signal(|| None),
            name: use_signal(String::new),
            description: use_signal(String::new),
            min_level_limit: use_signal(|| "0".to_string()),
            use_times_limit: use_signal(|| "0".to_string()),
            category: use_signal(|| "physical_damage".to_string()),
            element: use_signal(String::new),
            power: use_signal(|| "0".to_string()),
            available: use_signal(String::new),
            species_query: use_signal(String::new),
            species_results: use_signal(Vec::new),
            species_searching: use_signal(|| false),
            species_names: use_signal(std::collections::BTreeMap::new),
            effect_id: use_signal(|| "0".to_string()),
            effect_templates: use_signal(|| None),
            saving: use_signal(|| false),
            err: use_signal(|| None),
        }
    }
}

impl Default for SkillEditorState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for SkillEditorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SkillEditorState").finish()
    }
}

/// 进化链编辑弹窗状态（切片 12）。
///
/// 条件在载荷里是单键对象，服务端 translator 按哪个键在就取哪个（顺序是
/// min_level → use_item → min_intimacy → compare_attack_and_defense →
/// random → sex → is_bag_have_chairs），所以这里用「条件类型 + 值」两个
/// 控件表达，提交时再还原成单键对象。
#[derive(Clone)]
pub struct EvolutionEditorState {
    pub open: ReactiveSignal<bool>,
    pub editing_id: ReactiveSignal<Option<u64>>,
    pub source_id: ReactiveSignal<String>,
    pub target_id: ReactiveSignal<String>,
    pub priority: ReactiveSignal<String>,
    /// level / item / good / comp_atk_def / random / sex / chairs
    pub cond_kind: ReactiveSignal<String>,
    /// 条件值。语义随 cond_kind：等级数 / 道具 ID / 亲密度 /
    /// greater|less|equal / 概率小数 / male|female|unknown / true|false。
    pub cond_value: ReactiveSignal<String>,
    pub saving: ReactiveSignal<bool>,
    pub err: ReactiveSignal<Option<String>>,
}

impl EvolutionEditorState {
    pub fn new() -> Self {
        Self {
            open: use_signal(|| false),
            editing_id: use_signal(|| None),
            source_id: use_signal(String::new),
            target_id: use_signal(String::new),
            priority: use_signal(|| "0".to_string()),
            cond_kind: use_signal(|| "level".to_string()),
            cond_value: use_signal(|| "0".to_string()),
            saving: use_signal(|| false),
            err: use_signal(|| None),
        }
    }
}

impl Default for EvolutionEditorState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for EvolutionEditorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EvolutionEditorState").finish()
    }
}

/// 用户发放弹窗状态（切片 13）。
///
/// 对应 Dioxus 版的 GrantPokemonModal / GrantItemModal 两个两步向导。这里
/// 合成一个弹窗、用 `mode` 区分：两边的第一步都是「按名称搜类型 → 选中」，
/// 第二步才分叉（宠物是属性配置，物品只是数量）。
///
/// 发放宠物走 `insert::pokemon_info`，载荷字段由服务端硬校验（type_id 必须
/// 存在、skills 数组、site/status/sex 是固定串），个体值三档模式与 Dioxus
/// 一致：随机 0-31 / 按品质档位随机 / 手动指定。
#[derive(Clone)]
pub struct GrantPokeDraft {
    pub type_id: Option<u64>,
    pub type_name: String,
    pub name: String,
    pub level: String,
    /// header / bag / store
    pub site: String,
    /// male / female / unknown
    pub sex: String,
    pub is_shiny: bool,
    pub intimacy: String,
    /// random / quality / manual
    pub iv_mode: String,
    /// 1-8（E..SS+）
    pub iv_quality: String,
    pub ivs: [String; 6],
    /// 手动模式下的努力值（0-3）。Dioxus 版固定为 0，这里保留可编辑。
    pub base_points: [String; 6],
}

impl GrantPokeDraft {
    pub fn blank() -> Self {
        Self {
            type_id: None,
            type_name: String::new(),
            name: String::new(),
            level: "1".to_string(),
            site: "store".to_string(),
            sex: "unknown".to_string(),
            is_shiny: false,
            intimacy: "50".to_string(),
            iv_mode: "random".to_string(),
            iv_quality: "5".to_string(),
            ivs: std::array::from_fn(|_| "0".to_string()),
            base_points: std::array::from_fn(|_| "0".to_string()),
        }
    }
}

#[derive(Clone)]
pub struct GrantState {
    /// 「给予物品」向导是否打开（Dioxus `show_grant_item`）。
    pub show_item: ReactiveSignal<bool>,
    /// 「给予宠物」向导是否打开（Dioxus `show_grant_pokemon`）。
    pub show_pokemon: ReactiveSignal<bool>,
    /// 被发放的用户 UID（从用户下钻弹窗带上来的）
    pub owner_uid: ReactiveSignal<u64>,
    /// 0 = 搜索选择类型，1 = 配置（Dioxus `step`）。
    pub step: ReactiveSignal<u8>,
    pub picked_id: ReactiveSignal<Option<u64>>,
    pub picked_name: ReactiveSignal<String>,
    // SearchBox 的本地状态（Dioxus 里是组件内的 use_signal）
    pub search_focused: ReactiveSignal<bool>,
    /// 搜索框的聚焦次数：失焦 200ms 内又聚焦回去，上次失焦的收起作废。
    pub focus_counter: ReactiveSignal<u32>,
    pub search_value: ReactiveSignal<String>,
    pub debounce_counter: ReactiveSignal<u32>,
    /// 下拉的 (left, top, min-width)。
    pub dropdown_pos: ReactiveSignal<(i32, i32, u32)>,
    pub results: ReactiveSignal<Vec<(u64, String)>>,
    pub searching: ReactiveSignal<bool>,
    // 第二步（宠物）
    pub poke: ReactiveSignal<GrantPokeDraft>,
    // 第二步（物品）
    pub item_count: ReactiveSignal<String>,
}

impl GrantState {
    pub fn new() -> Self {
        Self {
            show_item: use_signal(|| false),
            show_pokemon: use_signal(|| false),
            owner_uid: use_signal(|| 0u64),
            step: use_signal(|| 0u8),
            picked_id: use_signal(|| None),
            picked_name: use_signal(String::new),
            search_focused: use_signal(|| false),
            focus_counter: use_signal(|| 0u32),
            search_value: use_signal(String::new),
            debounce_counter: use_signal(|| 0u32),
            dropdown_pos: use_signal(|| (0i32, 0i32, 0u32)),
            results: use_signal(Vec::new),
            searching: use_signal(|| false),
            poke: use_signal(GrantPokeDraft::blank),
            item_count: use_signal(|| "1".to_string()),
        }
    }
}

impl Default for GrantState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for GrantState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GrantState").finish()
    }
}

/// 行删除确认弹窗状态（切片 15）。
///
/// 六个数据实体（宝可梦/物品/地图/进化链/技能/效果）共用一个确认弹窗：
/// 行按钮只带 `page:id`，实体名与行名在打开时从列表状态里解析，确认后
/// 按 page 键路由到对应实体的 `delete::` 端点并整表刷新。
/// 用户数据页没有行删除（Dioxus 版同样没有 delete::user_info 调用）。
#[derive(Clone)]
pub struct DeleteState {
    pub open: ReactiveSignal<bool>,
    /// 页键：pk / it / mp / ev / sk / ef。
    pub page: ReactiveSignal<String>,
    pub id: ReactiveSignal<Option<u64>>,
    /// 确认弹窗里展示的行名（解析不到时退化为 #id）。
    pub label: ReactiveSignal<String>,
    pub busy: ReactiveSignal<bool>,
    pub err: ReactiveSignal<Option<String>>,
}

impl DeleteState {
    pub fn new() -> Self {
        Self {
            open: use_signal(|| false),
            page: use_signal(String::new),
            id: use_signal(|| None),
            label: use_signal(String::new),
            busy: use_signal(|| false),
            err: use_signal(|| None),
        }
    }
}

impl Default for DeleteState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for DeleteState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeleteState").finish()
    }
}

/// 效果数据编辑弹窗状态（切片 15）。
///
/// 服务端载荷：`{id, code, kind, hooks, params, description, version}`。
/// `hooks` 必须是非空数组（触发时机），`params` 必须是含 `code` 键的对象
/// （核心效果码）——两者都以 JSON 文本框承载，校验交给服务端的
/// `build_effect_declaration`，前端只拦 JSON 解析失败与空 code。
/// 效果模板编辑器状态（对齐 Dioxus `EffectEditor` 的草稿）。
///
/// 参数按模板类型建模：`stages_boost`（能力阶级变化）与 `status_inflict`
/// （附加异常状态）两种可编辑，其余原样保留为 `unsupported_json`。
/// 数字输入框另有文本信号（`*_input`）：输入过程中间态（空串、超范围）
/// 要能留在框里并让保存按钮禁用，而不是被解析失败的旧值顶回去。
#[derive(Clone)]
pub struct EffectEditorState {
    pub open: ReactiveSignal<bool>,
    /// None = 新增。
    pub editing_id: ReactiveSignal<Option<u64>>,
    pub code: ReactiveSignal<String>,
    /// move / ability / item / weather / field / status
    pub kind: ReactiveSignal<String>,
    pub hooks: ReactiveSignal<Vec<String>>,
    /// stages_boost / status_inflict / unsupported
    pub params_kind: ReactiveSignal<String>,
    pub stat: ReactiveSignal<String>,
    pub stages_input: ReactiveSignal<String>,
    pub target: ReactiveSignal<String>,
    pub status: ReactiveSignal<String>,
    pub chance_input: ReactiveSignal<String>,
    /// 未支持模板的原始 JSON（提交时原样带回）。
    pub unsupported_json: ReactiveSignal<String>,
    pub description: ReactiveSignal<String>,
    pub version_input: ReactiveSignal<String>,
    /// 保存失败的原因（`effect-error`）。
    pub error: ReactiveSignal<Option<String>>,
}

impl EffectEditorState {
    pub fn new() -> Self {
        Self {
            open: use_signal(|| false),
            editing_id: use_signal(|| None),
            code: use_signal(String::new),
            kind: use_signal(|| "move".to_string()),
            hooks: use_signal(|| vec!["on_after_move".to_string()]),
            params_kind: use_signal(|| "stages_boost".to_string()),
            stat: use_signal(|| "atk".to_string()),
            stages_input: use_signal(|| "1".to_string()),
            target: use_signal(|| "self".to_string()),
            status: use_signal(|| "burn".to_string()),
            chance_input: use_signal(|| "100".to_string()),
            unsupported_json: use_signal(|| "null".to_string()),
            description: use_signal(String::new),
            version_input: use_signal(|| "1".to_string()),
            error: use_signal(|| None),
        }
    }
}

impl Default for EffectEditorState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for EffectEditorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EffectEditorState").finish()
    }
}

/// 效果管理页的页面级状态（Dioxus `EffectDataPage` 里的局部信号）。
#[derive(Clone)]
pub struct EffectPageState {
    /// 页面级错误（`effect-page-error`）。
    pub error: ReactiveSignal<Option<String>>,
    /// 正在删除确认的效果（`deleting`）。
    pub deleting: ReactiveSignal<Option<serde_json::Value>>,
    /// 删除确认框里的错误（`effect-delete-error`）。
    pub delete_error: ReactiveSignal<Option<String>>,
    pub busy: ReactiveSignal<bool>,
}

impl EffectPageState {
    pub fn new() -> Self {
        Self {
            error: use_signal(|| None),
            deleting: use_signal(|| None),
            delete_error: use_signal(|| None),
            busy: use_signal(|| false),
        }
    }
}

impl Default for EffectPageState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for EffectPageState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EffectPageState").finish()
    }
}

/// 用户下钻弹窗状态（切片 16；对齐 Dioxus `UserDataPage` 的局部信号）。
///
/// 打开某用户的附属数据时：`uid` 是当前用户，`generation` 是这一轮请求的
/// 代号——关掉弹窗或换人都会让代号递增，旧请求回来时对不上就整包丢弃，
/// 不会把新用户的数据覆盖掉；`owns_busy` 记着全局忙状态是不是这一轮自己
/// 拉起的（是的话关弹窗就顺手放掉，哪怕是请求还挂着）。
#[derive(Clone)]
pub struct UserDrillState {
    /// 当前打开的用户（Dioxus `selected_user`）；None = 弹窗关着。
    pub uid: ReactiveSignal<Option<u64>>,
    pub generation: ReactiveSignal<u64>,
    pub owns_busy: ReactiveSignal<bool>,
    /// 用户元数据编辑器的草稿（打开时取用户表那一行；保存成功后按返回值更新）。
    pub user_draft: ReactiveSignal<Option<serde_json::Value>>,
    pub meta_err: ReactiveSignal<Option<String>>,
    pub pm_rows: ReactiveSignal<Vec<serde_json::Value>>,
    pub item_rows: ReactiveSignal<Vec<serde_json::Value>>,
    /// (id, name) 种族目录。
    pub pm_catalog: ReactiveSignal<Vec<(u64, String)>>,
    /// (id, name, tag_kind) 物品目录——tab 过滤按 tag。
    pub item_catalog: ReactiveSignal<Vec<(u64, String, String)>>,
    pub catalog_loaded: ReactiveSignal<bool>,
    /// 目录请求在途（页面每次重挂都会问一次「要不要预载」，用它挡重入）。
    pub catalog_loading: ReactiveSignal<bool>,
    /// all / bag / store
    pub pm_tab: ReactiveSignal<String>,
    /// all / drug / ball / evolution / enhance / armor / special
    pub item_tab: ReactiveSignal<String>,
    /// 宠物实例编辑器的草稿（`pokemon_editor_data`）。
    pub pm_draft: ReactiveSignal<Option<serde_json::Value>>,
    pub pm_err: ReactiveSignal<Option<String>>,
    /// 物品实例编辑器的草稿（`item_editor_data`）。
    pub item_draft: ReactiveSignal<Option<serde_json::Value>>,
    pub item_err: ReactiveSignal<Option<String>>,
    /// 放生确认（`release_pokemon_data`）。
    pub release_pm: ReactiveSignal<Option<serde_json::Value>>,
    /// 删除物品确认（`delete_item_data`）与要删的数量。
    pub delete_item: ReactiveSignal<Option<serde_json::Value>>,
    pub delete_count: ReactiveSignal<String>,
}

impl UserDrillState {
    pub fn new() -> Self {
        Self {
            uid: use_signal(|| None),
            generation: use_signal(|| 0u64),
            owns_busy: use_signal(|| false),
            user_draft: use_signal(|| None),
            meta_err: use_signal(|| None),
            pm_rows: use_signal(Vec::new),
            item_rows: use_signal(Vec::new),
            pm_catalog: use_signal(Vec::new),
            item_catalog: use_signal(Vec::new),
            catalog_loaded: use_signal(|| false),
            catalog_loading: use_signal(|| false),
            pm_tab: use_signal(|| "all".to_string()),
            item_tab: use_signal(|| "all".to_string()),
            pm_draft: use_signal(|| None),
            pm_err: use_signal(|| None),
            item_draft: use_signal(|| None),
            item_err: use_signal(|| None),
            release_pm: use_signal(|| None),
            delete_item: use_signal(|| None),
            delete_count: use_signal(String::new),
        }
    }
}

impl Default for UserDrillState {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for UserDrillState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserDrillState").finish()
    }
}

/// 页面数据：PHP 挂在 `#app` 的 `data-pm-*` 上，启动时读一次（见 lib.rs 的
/// `read_boot_info`）。只放数据，不放任何样式或类名——那些归前端。
#[derive(Clone, Default)]
pub struct BootInfo {
    pub site_name: String,
    pub user_id: String,
    pub user_name: String,
    pub user_group: String,
    pub avatar: String,
    pub plugin_version: String,
    pub forum_url: String,
    pub game_url: String,
    pub logout_url: String,
}

/// 头像下拉的锚点：头像按钮的视口矩形，打开下拉时量一次。
#[derive(Clone, Copy, PartialEq, Default)]
pub struct MenuAnchor {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// 外壳状态。
///
/// hikari 的壳组件自己不存状态（`FaceShell` / `AdminHeader` 头注里的
/// STATE CONTRACT）：抽屉开合、头像下拉、视口宽度全是受控 props，由这里
/// 持有，`shell.rs` 只负责把状态映射成 props、把回调写回状态。
#[derive(Clone)]
pub struct ShellState {
    pub boot: BootInfo,
    /// 视口宽度（px）；0 = 尚未测量，壳按桌面布局渲染（不会闪一下抽屉）。
    pub viewport_width: ReactiveSignal<f64>,
    /// 移动端导航抽屉是否打开。
    pub mobile_open: ReactiveSignal<bool>,
    /// 头像下拉是否打开（桌面）。
    pub user_menu_open: ReactiveSignal<bool>,
    pub menu_anchor: ReactiveSignal<Option<MenuAnchor>>,
    /// 头像图片加载失败过：退回首字母，不再反复重试。
    pub avatar_failed: ReactiveSignal<bool>,
}

impl ShellState {
    pub fn new(boot: BootInfo) -> Self {
        Self {
            boot,
            viewport_width: use_signal(|| 0.0),
            mobile_open: use_signal(|| false),
            user_menu_open: use_signal(|| false),
            menu_anchor: use_signal(|| None),
            avatar_failed: use_signal(|| false),
        }
    }
}

impl std::fmt::Debug for ShellState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShellState").finish()
    }
}

/// 表格「管理」列的行操作菜单：哪一行（主键）+ 触发按钮的视口矩形。
/// 菜单由宿主渲染（hikari 的表格只发出「哪一行要管理」，不自带菜单）。
#[derive(Clone, PartialEq)]
pub struct RowMenu {
    pub key: String,
    pub anchor: MenuAnchor,
}

// ---------------------------------------------------------------------------
// 与服务器的同步情况（状态栏左下角的指示灯）
// ---------------------------------------------------------------------------

/// 指示灯的三态。绿 = 已同步；黄 = 有请求在途（或本地有还没送出去的改动，
/// 由壳另行判定）；红 = 上一次请求没到达服务器（断网、登录过期之类），直到
/// 下一次请求成功才回绿。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyncState {
    Synced,
    Syncing,
    Lost,
}

thread_local! {
    /// 在途请求数：api 层每发一个加一、回来减一。
    static IN_FLIGHT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// 上一次到达服务器的请求之后，有没有哪一次没到达。
    static LINK_FAILED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// 恢复的绿闪还亮着（[`sync_changed`] 点亮，定时器熄灭）。
    static RECOVERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// api 层发请求之前。
pub fn sync_begin() {
    IN_FLIGHT.with(|count| count.set(count.get().saturating_add(1)));
    sync_changed();
}

/// api 层收到答复之后。`reached` = 服务器答上了（哪怕答的是 `success: false`：
/// 校验不过说明连接是通的）；没连上、或答的不是信封才算丢。
pub fn sync_end(reached: bool) {
    IN_FLIGHT.with(|count| count.set(count.get().saturating_sub(1)));
    let was_lost = LINK_FAILED.with(|failed| failed.get());
    LINK_FAILED.with(|failed| failed.set(!reached));
    // 恢复闪只认「红过之后回绿」。hikari 的 `status_bar_recover_flash` 把
    // 在途的黄 → 绿也算一次恢复（它的连接态里 connecting 是断线重连）；这里
    // 的黄是普通请求在途，不算失联，所以「见过绿」直接换成「上一单丢过」。
    let (flash, _) =
        hikari_components::status_bar_recover_flash(sync_connection(sync_state()), was_lost);
    if flash {
        RECOVERED.with(|recovered| recovered.set(true));
        schedule_recovered_off();
    }
    sync_changed();
}

/// 此刻的同步情况：有在途的请求就是黄灯，否则看上一次有没有丢。
pub fn sync_state() -> SyncState {
    if IN_FLIGHT.with(|count| count.get()) > 0 {
        SyncState::Syncing
    } else if LINK_FAILED.with(|failed| failed.get()) {
        SyncState::Lost
    } else {
        SyncState::Synced
    }
}

/// 同步情况落到 hikari 状态灯的连接态上：灯色、在途时的呼吸底色都从它来。
pub fn sync_connection(state: SyncState) -> hikari_components::StatusBarConnection {
    use hikari_components::StatusBarConnection;
    match state {
        SyncState::Synced => StatusBarConnection::Connected,
        SyncState::Syncing => StatusBarConnection::Connecting,
        SyncState::Lost => StatusBarConnection::Disconnected,
    }
}

/// 恢复的绿闪是否还亮着（hikari `.s-status-bar-tag-recovered`）。
pub fn sync_recovered() -> bool {
    RECOVERED.with(|recovered| recovered.get())
}

fn sync_changed() {
    #[cfg(target_family = "wasm")]
    crate::request_remount();
}

#[cfg(target_family = "wasm")]
fn schedule_recovered_off() {
    use tairitsu_vdom::platform::TimerOps;
    if let Ok(platform) = tairitsu_web::WitPlatform::new() {
        platform.set_timeout(
            Box::new(|| {
                RECOVERED.with(|recovered| recovered.set(false));
                sync_changed();
            }),
            1100,
        );
    }
}

#[cfg(not(target_family = "wasm"))]
fn schedule_recovered_off() {}

/// 应用级状态。
#[derive(Clone)]
pub struct AppState {
    pub component_id: std::cell::Cell<u32>,
    pub route: ReactiveSignal<AdminRoute>,
    /// 全局忙标志（Dioxus `ADMIN_BUSY`）：任一请求进行中为真——壳据此铺
    /// `.admin-fullscreen-overlay` 并禁用导航。与 Dioxus 版一样是布尔而非
    /// 计数：谁置的真由谁复位，用户下钻那一套另有 `owns_busy` 记归属。
    pub busy: ReactiveSignal<bool>,
    pub shell: ShellState,
    pub row_menu: ReactiveSignal<Option<RowMenu>>,
    /// 当前打开的下拉（hikari Select）：是哪一个字段 + 触发钮的视口矩形。
    /// 一次只开一个，与行操作菜单同一套锚点记录。
    pub select_ui: ReactiveSignal<Option<RowMenu>>,
    pub config: GlobalConfigState,
    pub pokemon: ListState,
    pub item: ListState,
    pub map: ListState,
    pub user: ListState,
    pub evolution: ListState,
    pub skill: ListState,
    pub effect: ListState,
    pub pokemon_editor: PokemonEditorState,
    pub item_editor: ItemEditorState,
    pub map_editor: MapEditorState,
    pub skill_editor: SkillEditorState,
    pub evolution_editor: EvolutionEditorState,
    pub grant: GrantState,
    pub config_form: ConfigFormState,
    pub delete: DeleteState,
    pub effect_editor: EffectEditorState,
    pub effect_page: EffectPageState,
    pub drill: UserDrillState,
}

impl AppState {
    pub fn new(boot: BootInfo) -> Self {
        Self {
            component_id: std::cell::Cell::new(0),
            route: use_signal(|| AdminRoute::GlobalConfig),
            busy: use_signal(|| false),
            shell: ShellState::new(boot),
            row_menu: use_signal(|| None),
            select_ui: use_signal(|| None),
            config: GlobalConfigState::new(),
            pokemon: ListState::new(),
            item: ListState::new(),
            map: ListState::new(),
            user: ListState::new(),
            evolution: ListState::new(),
            skill: ListState::new(),
            effect: ListState::new(),
            pokemon_editor: PokemonEditorState::new(),
            item_editor: ItemEditorState::new(),
            map_editor: MapEditorState::new(),
            skill_editor: SkillEditorState::new(),
            evolution_editor: EvolutionEditorState::new(),
            grant: GrantState::new(),
            config_form: ConfigFormState::new(),
            delete: DeleteState::new(),
            effect_editor: EffectEditorState::new(),
            effect_page: EffectPageState::new(),
            drill: UserDrillState::new(),
        }
    }
}

impl AppState {
    /// 置全局忙标志并请求重挂（Dioxus `set_busy`）。
    pub fn set_busy(&self, busy: bool) {
        self.busy.inner().set(busy);
        #[cfg(target_family = "wasm")]
        crate::request_remount();
    }
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState").finish()
    }
}
