//! 通用弹窗外壳：hikari `Modal` 标准件，观感压回旧版 `.modal-*`。
//!
//! 结构交给 hikari（遮罩 / 面框 / 标题栏 / 关闭键 / 可滚动正文），样式由
//! `styles/main.scss` 的 `.game-modal` 段按旧版 `.modal-overlay` /
//! `.modal-container` / `.modal-header` / `.modal-body` 调回去——皮肤排在
//! hikari 组件表之后，同权重覆盖。点遮罩或关闭键回调 `on_close`；点面框本体
//! 不关闭（hikari 只把遮罩上的点击当成关闭请求）。
//!
//! 没有 Teleport：面框 `position: fixed` 原地渲染，别把它挂在带 transform 的
//! 祖先里。

use std::rc::Rc;

use hikari_components::{Modal, ModalProps};
use tairitsu_macros::rsx;
use tairitsu_vdom::{EventHandler, VNode};

/// 旧版两种宽度的字面值：`modal-container` 600px，`modal-lg` 800px。hikari 把它
/// 落成面框的 `max-width`，外面再套一层「视口减去两侧边距」的上限；边距的
/// 宽度是变量 `--viewport-gutter`，皮肤把它设成旧版的 20px。
const WIDTH: &str = "600px";
const WIDTH_LG: &str = "800px";

/// 一处弹窗在外壳上的差异。默认值就是旧版共用外壳 `Modal` / `ModalLg` 的形状：
/// 宽度按 `large` 取，自带关闭键（没有测试钩子），没有额外的标题栏动作。
/// 旧版三个弹窗外壳（`Modal` / `ModalLg` / `Popup`）的正文一律是
/// `modal-body custom-scrollbar`，所以这边也不设开关。
pub struct ModalSpec<'a> {
    pub title: &'a str,
    pub large: bool,
    /// hikari 自带的关闭键。关掉它就得自己出一枚（`header_actions`）——
    /// 回归脚本要找带 `data-test-*` 的关闭键，而自带的那个没有属性槽。
    pub closable: bool,
    /// 标题右侧的动作槽。自带关闭键时排在它前面。
    pub header_actions: Option<VNode>,
    /// 旧正文自己那一层的类（`.switch-pokemon-modal`、`.modal-map-details` 这些）。
    /// 它是 `modal-body` 里面的一个 div，自己的内边距规则落在这一层，见
    /// [`modal_with`]。
    pub body_class: &'static str,
    /// 旧版外壳的类名与关闭键（见 [`legacy_frame`]）：面框带 `modal-container`、
    /// 标题栏带 `modal-header`，关闭键是「×」字形的 `button.modal-close-btn`。
    /// 回归脚本按旧版的类名与可访问名「×」找它们（如战斗道具详情弹窗）。
    pub legacy: bool,
    /// 落在正文那一层 `div.{body_class}` 上的回归钩子（`data-testid`）；空串不出。
    pub body_testid: &'static str,
    /// 旧版外壳的关闭键上再带一个回归钩子（`legacy` 下才有自带关闭键可改）。
    /// 回归脚本要按 `data-test-*` 找关闭键又要把旧类名留给别的脚本时用；空串不出。
    pub close_hook: &'static str,
}

impl<'a> ModalSpec<'a> {
    pub fn new(title: &'a str, large: bool) -> Self {
        Self {
            title,
            large,
            closable: true,
            header_actions: None,
            body_class: "",
            legacy: false,
            body_testid: "",
            close_hook: "",
        }
    }
}

/// 把 hikari `Modal` 的外壳标成旧版的类名与关闭键（`ModalSpec::legacy`）。
///
/// hikari 自带的关闭键是图标 + `aria-label`（可访问名「关闭」）；旧版是
/// `button.modal-close-btn` 的「×」字形。这里就地把那枚键改成旧版的样子：
/// 去掉 `aria-label`、子节点换成文字「×」、类名补上 `modal-close-btn`
/// （game.css 的旧规则给样式，与皮肤里 `.hk-modal-close` 那组数值相同）。
/// 面框与标题栏分别补上 `modal-container` / `modal-header`（game.css 里这两条
/// 规则的数值与皮肤一致，叠上去不改观感）。遮罩不动：旧版 `.modal-overlay`
/// 带的 `z-index: 1000` 会盖住面框。
fn legacy_frame(mut node: VNode, close_hook: &str) -> VNode {
    fn walk(node: &mut VNode, close_hook: &str) {
        match node {
            VNode::Element(el) => {
                let classes = el.class.to_string();
                if el.tag == "button" && classes.contains("hk-modal-close") {
                    el.attributes.remove("aria-label");
                    if !classes.contains("modal-close-btn") {
                        el.class.static_classes.push_str(" modal-close-btn");
                    }
                    if !close_hook.is_empty() {
                        el.attributes
                            .insert(close_hook.to_string(), "1".to_string());
                    }
                    el.children = vec![VNode::Text(tairitsu_vdom::VText {
                        text: "×".to_string(),
                    })];
                } else if classes.contains("hk-modal-header")
                    && !classes.split_whitespace().any(|c| c == "modal-header")
                {
                    el.class.static_classes.push_str(" modal-header");
                }
                for child in el.children.iter_mut() {
                    walk(child, close_hook);
                }
            }
            VNode::Fragment(children) => {
                for child in children.iter_mut() {
                    walk(child, close_hook);
                }
            }
            _ => {}
        }
    }
    walk(&mut node, close_hook);
    node
}

/// 旧版共用外壳 `Modal` / `ModalLg` 的入口。
pub fn modal(title: &str, large: bool, on_close: Rc<dyn Fn()>, body: Vec<VNode>) -> VNode {
    let on_close = Rc::clone(&on_close);
    modal_with(ModalSpec::new(title, large), move || on_close(), body)
}

/// 同上，差异由 `spec` 给。
///
/// 层级照旧版三个外壳共用的那两层：`div.modal-body.custom-scrollbar`（内边距
/// 20px）里面是正文自己那一层 `div.{body_class}`（旧版各处弹窗传给 Modal 的根
/// 节点），再里面才是调用方给的节点。`body_class` 自己的内边距规则
/// （`.switch-pokemon-modal` / `.faint-replace-modal` 的 `12px 0`）因此落在内层，
/// 叠在正文的 20px 之外——旧版实测正是如此：换宠弹窗正文高 202.97px，内层
/// 162.97px。早先把两者合在同一个元素上，这两个弹窗各矮了 24px。
/// `custom-scrollbar` 设的 `scrollbar-width` / `scrollbar-color` 是可继承属性，
/// 正文里的元素都从它拿。调用方不要再包一层根 div，`body` 里直接放旧
/// `body_class` 那一层的子节点。hikari 正文层的内边距归零（皮肤里
/// `--hk-pad: 0px`），内边距由这两层给。
pub fn modal_with(spec: ModalSpec<'_>, on_close: impl Fn() + 'static, body: Vec<VNode>) -> VNode {
    let close = Rc::new(on_close);
    let with_testid = |mut node: VNode| {
        if !spec.body_testid.is_empty() {
            node = crate::button::with_attrs(node, |el| {
                el.attributes
                    .insert("data-testid".to_string(), spec.body_testid.to_string());
            });
        }
        node
    };
    // 正文根是元素（div）时钩子落在它上面；调用方给的 body 为空、根是空文本
    // 节点时 with_attrs 原样返回，钩子不出。
    let mut children = if spec.body_class.is_empty() {
        with_testid(rsx! {
            div { class: "modal-body game-modal-body custom-scrollbar", ..body }
        })
    } else {
        let body_node = with_testid(rsx! {
            div { class: spec.body_class, ..body }
        });
        rsx! {
            div { class: "modal-body game-modal-body custom-scrollbar", ..vec![body_node] }
        }
    };
    if spec.body_class.is_empty()
        && !spec.body_testid.is_empty()
        && matches!(children, VNode::Text(_))
    {
        // 没有正文层可挂：包一层空 div 承载钩子。
        children = with_testid(rsx! { div { ..vec![children] } });
    }
    let content_class = if spec.legacy {
        "game-modal modal-container"
    } else {
        "game-modal"
    };
    let modal = Modal(ModalProps {
        open: true,
        title: Some(spec.title.to_string()),
        closable: spec.closable,
        header_actions: spec.header_actions,
        width: if spec.large { WIDTH_LG } else { WIDTH }.to_string(),
        content_class: content_class.to_string(),
        children,
        on_close: Some(EventHandler::new(
            move |_event: tairitsu_vdom::MouseEvent| close(),
        )),
        ..Default::default()
    });
    if spec.legacy {
        legacy_frame(modal, spec.close_hook)
    } else {
        modal
    }
}

/// 关闭键要带回归钩子的弹窗。`close_button` 是调用方用
/// [`hook_close_button`] 出的那一枚；点遮罩与点它走同一个 `on_close`。
/// `spec` 照常给（标题、宽度、`body_class`），这里只把自带关闭键换掉。
pub fn modal_hooked(
    spec: ModalSpec<'_>,
    close_button: VNode,
    on_close: impl Fn() + 'static,
    body: Vec<VNode>,
) -> VNode {
    let spec = ModalSpec {
        closable: false,
        header_actions: Some(close_button),
        ..spec
    };
    modal_with(spec, on_close, body)
}

/// 出一枚带回归钩子的关闭键，长相与 hikari 自带的那枚相同（同一个图标、同一
/// 组类名，皮肤按 `.game-modal .hk-modal-close` 调）。`hook` 是 `data-test-*` 的
/// 属性名；`on_close` 是点击时调用的闭包（要 `move`，它得活得比渲染久）。
///
/// ```ignore
/// hook_close_button("data-test-ev-close", move || close_ev_modal(&state))
/// ```
///
/// 有意不是 hikari `Button`：它是 Modal 的外壳部件，布局来自 hikari 的
/// window-close 表和皮肤，不是 game.css——换成 `Button` 的话皮肤里给旧观感按钮
/// 准备的撤销层会把这些一起退掉。这里就是 hikari 自带关闭键的那份标记，多一个属性。
pub fn hook_close_button(hook: &'static str, on_close: impl Fn() + 'static) -> VNode {
    crate::button::with_attrs(
        tairitsu_macros::rsx! {
            button {
                class: "hk-window-close hk-modal-close",
                r#type: "button",
                "aria-label": "关闭",
                onclick: move |_| on_close(),
                {hikari_components::prelude::Icon(hikari_components::prelude::IconProps {
                    icon: hikari_components::prelude::MdiIcon::Close,
                    size: 16,
                    ..Default::default()
                })}
            }
        },
        |el| {
            el.attributes.insert(hook.to_string(), "1".to_string());
        },
    )
}
