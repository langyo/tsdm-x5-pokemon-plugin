//! 悬浮提示（旧版各页的悬浮提示）：hikari `Popover` 的锚定分支承接。
//!
//! 旧版里跟着指针走的那几层说明——装备槽 / 物品栏卡片
//! （`EquipmentTooltipInline`）、商店的商品瓦片（`ShopItemTooltip`）、战斗页的
//! 道具卡（`BattleItemTooltip`）——已按反馈整体移除：内容与卡片本体重复，悬停
//! 反馈交给指针样式。本模块现在只剩商店宠物瓦片（`PetTooltip`）一层：指针进入
//! 时记下坐标，挂出一个 `position: fixed`、内联 `left` / `top`、
//! `pointer-events: none` 的 div，指针离开时摘掉。
//!
//! 端口把它们收成应用级的一席（`AppState::hover_tip`），面板一律挂在应用根部
//! （[`provider`]）：旧版卡片外面没有变换，固定定位就是视口坐标；落点由各页自己
//! 算好。面板是 `Popover`，零尺寸锚点加 `BottomStart`、偏移 0，左上角正好落在那个
//! 点上；`class` 给旧版的类名，底色、阴影、内边距、宽度上下限、层叠和
//! `pointer-events: none` 都是 game.css 里那条旧规则给的。不要背板、不要 Esc、
//! 也不要「点外部关闭」（`close_on_backdrop: false`，hikari 的 Popover 只在它开着
//! 时装外部点击的护盾）：旧版的提示只跟指针走，指针离开才收。各页只管三件事：
//! 定位函数、正文、进入 / 离开时调用 [`show`] / [`hide`]。
//!
//! 商店瓦片的提示旧版曾画在瓦片里面：瓦片悬停时上移（带 `transform`），固定定位
//! 于是相对瓦片落位，提示掉到瓦片下方。旧版已把它挪到瓦片外面（同级的
//! `.shop-tile-cell` 包一层 `display: contents`），端口一律挂根部，两边一致。
//!
//! 两处旧版提示没有挪过来：侧栏迷你格的 `.pm-mini-tooltip` 和战斗页玩家块的
//! `.pokemon-tooltip` 是 CSS 就地定位的（前者 `position: fixed` 不带偏移、留在流内
//! 位置，后者 `position: absolute` 挂在块右侧），不跟指针走，也不需要一层浮出来
//! 的面板——它们照旧是卡片里的 Dioxus 标记。
//!
//! 为什么不是 hikari `Tooltip`（`feedback/tooltip.rs`）：
//! - 气泡只有一段文字（`text` 属性），装不下旧版的内容（图标 + 名称 + 描述 +
//!   加成标签 + 一行提示）；
//! - 它按触发元素的盒子居中锚定，还要把触发元素包进 `span.hk-tooltip-wrapper` /
//!   `span.hk-tooltip-trigger`；旧版跟指针走，卡片外面什么也不多包。
//! - `Popover` 不碰平台层，位置全由 `anchor` 给。

use hikari_components::{Popover, PopoverAnchorRect, PopoverPlacement, PopoverProps};
use tairitsu_vdom::VNode;

use crate::app_state::AppState;
use crate::state::HoverTip;

/// 指针进入卡片：挂出提示。`content` 在每次渲染时调用，页面数据变了内容跟着变。
pub fn show(state: &AppState, tip: HoverTip) {
    state.hover_tip.inner().set(Some(tip));
    crate::request_remount();
}

/// 指针离开卡片：收起。卡片被换掉（切标签页、换页、开详情弹窗）时也调它——
/// 那时鼠标未必「离开」过卡片，而旧版的提示是随卡片组件一起销毁的。
pub fn hide(state: &AppState) {
    if state.hover_tip.get().is_some() {
        state.hover_tip.inner().set(None);
        crate::request_remount();
    }
}

/// 一层提示的面板：hikari `Popover` 的锚定分支，带着旧类名，左上角落在 `(x, y)`。
fn surface(tip: &HoverTip) -> VNode {
    Popover(PopoverProps {
        open: true,
        placement: PopoverPlacement::BottomStart,
        offset: 0.0,
        // 说明层不挡页面：没有背板，也不参与外部点击与 Esc。
        backdrop: false,
        close_on_backdrop: false,
        close_on_escape: false,
        // 外观全由 game.css 里带旧类名的那条规则给。
        glass: false,
        anchor: Some(PopoverAnchorRect {
            x: tip.x,
            y: tip.y,
            width: 0.0,
            height: 0.0,
        }),
        class: tip.class.to_string(),
        children: (tip.content)(),
        ..Default::default()
    })
}

/// 应用根部常驻的一席：有卡片被悬浮才出节点（旧版 `if *show_tooltip.read() { … }`）。
pub fn provider(state: &AppState) -> Option<VNode> {
    let tip = state.hover_tip.get()?;
    Some(surface(&tip))
}

// 旧版装备槽 / 物品栏卡片（`EquipmentTooltipInline`）与战斗道具卡
// （`BattleItemTooltip`）的跟随提示已按反馈移除：内容与卡片本体重复，悬停反馈
// 交给指针样式；本模块现在只剩商店宠物瓦片的提示。
