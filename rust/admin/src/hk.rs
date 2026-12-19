//! hikari 标准件的宿主适配层。
//!
//! hikari 的 Rust 镜像组件都是受控的（见各组件头注的 STATE CONTRACT）：开合、
//! 锚点、按下后做什么，全由宿主给，组件只负责渲染。页面代码不该为每个控件
//! 重复「造 props、包 EventHandler」的样板，所以这里收成几个小函数——页面
//! 只描述「放什么、点了做什么」：
//!
//! - [`HkAction`]：一个动作（标签 + 外观 + 回调），按钮、菜单行、弹窗页脚共用；
//! - [`button`]：hikari `Button`；
//! - [`modal`]：弹窗（Dioxus `ActionModal` 的外壳，见 `dx.rs`）；
//! - [`anchored_menu`]：贴着锚点展开的动作菜单，行语法沿用 hikari `HkMenu`
//!   （表格的「管理」列触发后弹的就是它）；
//! - [`section_card`] / [`page_header`] / [`alert`] / [`spinner`]：版面与状态；
//! - [`form_field`]：标签 + 控件 + 说明的一格表单；
//! - [`text_field`] / [`textarea_field`] / [`switch`] / [`select_field`]：表单字段，
//!   可选项（占位文字、透传属性、禁用态）收在 [`FieldOpts`]。

use std::rc::Rc;

use crate::lucide::LucideIcon;
use hikari_components::feedback::popover::{
    popover_position_style, PopoverAnchorRect, PopoverPlacement,
};
use hikari_components::{
    AdminTablePage, AdminTablePageProps, Alert, AlertProps, AlertVariant, Button, ButtonProps,
    ButtonSize, ButtonVariant, Card, CardProps, FormField, FormFieldProps, IconButton,
    IconButtonProps, IconButtonSize, IconButtonVariant, Input, InputProps, LoadingVeil,
    LoadingVeilProps, Modal, ModalProps, PageHeader, PageHeaderProps, RadioDirection, RadioGroup,
    RadioGroupProps, RadioOption, SectionCard, SectionCardProps, Select, SelectOption, SelectProps,
    Spinner, SpinnerProps, Stepper, StepperDirection, StepperProps, Switch, SwitchProps, Textarea,
    TextareaProps,
};
use tairitsu_macros::rsx;
use tairitsu_vdom::{EventHandler, VNode, VText};

use crate::app_state::AppState;
use crate::state::{AdminToast, MenuAnchor, RowMenu, ToastKind};

/// 一个动作：标签 + 外观 + 按下后做什么（菜单行可带一个图标）。
#[derive(Clone)]
pub struct HkAction {
    pub label: String,
    pub variant: ButtonVariant,
    pub disabled: bool,
    pub icon: Option<LucideIcon>,
    /// 落在按钮上的 `data-testid`：弹窗页脚的「保存」要带它，浏览器回归按
    /// testid 找按钮（`skill-save`）。菜单行不收它。
    pub testid: Option<String>,
    pub run: Rc<dyn Fn()>,
}

impl HkAction {
    pub fn new(label: &str, variant: ButtonVariant, run: impl Fn() + 'static) -> Self {
        Self {
            label: label.to_string(),
            variant,
            disabled: false,
            icon: None,
            testid: None,
            run: Rc::new(run),
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn icon(mut self, icon: LucideIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// 给按钮挂 `data-testid`（弹窗页脚用）。
    pub fn testid(mut self, testid: &str) -> Self {
        self.testid = Some(testid.to_string());
        self
    }
}

fn event_handler(run: Rc<dyn Fn()>) -> EventHandler<tairitsu_vdom::MouseEvent> {
    EventHandler::new(move |_event: tairitsu_vdom::MouseEvent| run())
}

/// hikari `Button`。
pub fn button(
    label: &str,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    run: impl Fn() + 'static,
) -> VNode {
    Button(ButtonProps {
        variant,
        size,
        disabled,
        children: VNode::Text(VText::new(label)),
        onclick: Some(event_handler(Rc::new(run))),
        ..Default::default()
    })
}

/// 带图标的 hikari `Button`（页头动作用：刷新 / 新增）。图标走 hikari 的
/// `icon` 槽，文案进 children。
pub fn icon_button(
    icon: LucideIcon,
    label: &str,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    testid: Option<&str>,
    run: impl Fn() + 'static,
) -> VNode {
    let _ = testid;
    Button(ButtonProps {
        variant,
        size,
        disabled,
        icon: Some(crate::lucide::lucide(icon, 16, "")),
        children: VNode::Text(VText::new(label)),
        onclick: Some(event_handler(Rc::new(run))),
        ..Default::default()
    })
}

/// 带无障碍名的 hikari `Button`（行内动作用：文案给眼睛、aria-label 给套件）。
pub fn btn_labeled(
    label: &str,
    aria_label: &str,
    variant: ButtonVariant,
    disabled: bool,
    testid: Option<&str>,
    run: impl Fn() + 'static,
) -> VNode {
    let mut attrs = vec![("aria-label".to_string(), aria_label.to_string())];
    if let Some(id) = testid {
        attrs.push(("data-testid".to_string(), id.to_string()));
    }
    Button(ButtonProps {
        variant,
        size: ButtonSize::Sm,
        disabled,
        children: VNode::Text(VText::new(label)),
        onclick: Some(event_handler(Rc::new(run))),
        attrs,
        ..Default::default()
    })
}

/// 带 lucide 字形的 hikari `IconButton`。
///
/// hikari 的 `icon` 属性只收 MDI，而后台图标统一走 lucide（见 `crate::lucide`），
/// 所以字形走 `children` 默认槽。`class` 非空时叠在 hikari 的尺寸 / 变体类之后；
/// 点击不冒泡（它们是行 / 卡片内部的动作）。
pub fn icon_button_lucide(
    icon: LucideIcon,
    aria_label: &str,
    variant: IconButtonVariant,
    size: IconButtonSize,
    class: &str,
    title: Option<String>,
    run: Rc<dyn Fn()>,
) -> VNode {
    IconButton(IconButtonProps {
        variant,
        size,
        class: class.to_string(),
        aria_label: Some(aria_label.to_string()),
        title,
        children: crate::lucide::lucide(icon, size.glyph_px(), ""),
        onclick: Some(EventHandler::new(
            move |event: tairitsu_vdom::MouseEvent| {
                event.stop_propagation();
                run();
            },
        )),
        ..Default::default()
    })
}

/// 同 [`btn_labeled`]，但点击不冒泡（表格行自己也有 onclick 时用）。
pub fn btn_labeled_stop(
    label: &str,
    aria_label: &str,
    variant: ButtonVariant,
    disabled: bool,
    testid: Option<&str>,
    run: impl Fn() + 'static,
) -> VNode {
    let mut attrs = vec![("aria-label".to_string(), aria_label.to_string())];
    if let Some(id) = testid {
        attrs.push(("data-testid".to_string(), id.to_string()));
    }
    Button(ButtonProps {
        variant,
        size: ButtonSize::Sm,
        disabled,
        children: VNode::Text(VText::new(label)),
        onclick: Some(EventHandler::new(
            move |event: tairitsu_vdom::MouseEvent| {
                event.stop_propagation();
                run();
            },
        )),
        attrs,
        ..Default::default()
    })
}

/// hikari `Button` 的三档尺寸（对齐旧 `dx::IconBtnSize`）。
#[derive(Clone, Copy, PartialEq)]
pub enum IconBtnSize {
    Default,
    Small,
    ExtraSmall,
}

/// 只有图标的 hikari `Button`，签名对齐旧的 `dx::icon_button`（图标 / 提示 /
/// 禁用 / 尺寸 / 附加类 / 按下）：`title` 与 `aria-label` 都是提示文案，
/// 验收脚本按这个无障碍名找按钮（「新增地图」「给予物品」……）。
pub fn icon_button_dx(
    icon: LucideIcon,
    tooltip: &str,
    disabled: bool,
    size: IconBtnSize,
    extra_class: Option<&str>,
    run: impl Fn() + 'static,
) -> VNode {
    let size = match size {
        IconBtnSize::Default => ButtonSize::Md,
        IconBtnSize::Small => ButtonSize::Sm,
        IconBtnSize::ExtraSmall => ButtonSize::Xs,
    };
    let class = extra_class.unwrap_or("").trim().to_string();
    Button(ButtonProps {
        variant: ButtonVariant::Ghost,
        size,
        disabled,
        aria_label: Some(tooltip.to_string()),
        icon: Some(crate::lucide::lucide(icon, 16, "")),
        children: VNode::empty(),
        onclick: Some(event_handler(Rc::new(run))),
        attrs: vec![("title".to_string(), tooltip.to_string())],
        class,
        ..Default::default()
    })
}

/// 只有图标的 hikari `Button`（无障碍名走 `aria_label`）。
pub fn icon_only_button(
    icon: LucideIcon,
    aria_label: &str,
    variant: ButtonVariant,
    size: ButtonSize,
    disabled: bool,
    run: impl Fn() + 'static,
) -> VNode {
    Button(ButtonProps {
        variant,
        size,
        disabled,
        aria_label: Some(aria_label.to_string()),
        icon: Some(crate::lucide::lucide(icon, 16, "")),
        children: VNode::empty(),
        onclick: Some(event_handler(Rc::new(run))),
        ..Default::default()
    })
}

/// 页头 chrome 的一个图标按钮（hikari 的 page-chrome 语法：右上角是清一色
/// ghost 图标按钮，同一个尺寸档，16px 字形；按钮在正文里本来的文案变成无障碍
/// 名和原生提示）。页面的动作全从这里出，混一个别的尺寸进去就像换了一族按钮。
pub struct ChromeAction {
    icon: LucideIcon,
    label: String,
    size: IconButtonSize,
    disabled: bool,
    /// 开关类的动作报开合（筛选面板展开着没有）。
    expanded: Option<bool>,
    /// 按钮角上的状态点（筛选生效中）：hikari `IconButton` 自己的点，画在按钮
    /// 的盒子里，和控制件读成同一个轮廓。
    dot: Option<String>,
    /// 落在包着按钮的那一层上的 `data-testid`——hikari `IconButton` 不收透传属性。
    testid: Option<String>,
}

impl ChromeAction {
    /// `size` 走 [`crate::shell::chrome_action_size`] 那一档。
    pub fn new(icon: LucideIcon, label: &str, size: IconButtonSize) -> Self {
        Self {
            icon,
            label: label.to_string(),
            size,
            disabled: false,
            expanded: None,
            dot: None,
            testid: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// 角上的状态点，`label` 是读给读屏的状态说明。
    pub fn dot(mut self, label: &str) -> Self {
        self.dot = Some(label.to_string());
        self
    }

    pub fn testid(mut self, testid: &str) -> Self {
        self.testid = Some(testid.to_string());
        self
    }

    pub fn render(self, run: impl Fn() + 'static) -> VNode {
        let ChromeAction {
            icon,
            label,
            size,
            disabled,
            expanded,
            dot,
            testid,
        } = self;
        let run: Rc<dyn Fn()> = Rc::new(run);
        let button = IconButton(IconButtonProps {
            variant: IconButtonVariant::Ghost,
            size,
            disabled,
            aria_label: Some(label.clone()),
            title: Some(label),
            aria_expanded: expanded,
            dot: dot.is_some(),
            dot_variant: hikari_components::IconButtonDotVariant::Success,
            dot_label: dot,
            // 字形钉 16px：hikari IconButton 自带的字形在 32 档是 20px，页头
            // chrome 两档都是 16px。
            children: crate::lucide::lucide(icon, 16, ""),
            onclick: Some(EventHandler::new(
                move |event: tairitsu_vdom::MouseEvent| {
                    event.stop_propagation();
                    run();
                },
            )),
            ..Default::default()
        });
        match testid {
            Some(testid) => rsx! {
                div { class: "admin-chrome-action", "data-testid": testid.as_str(), ..vec![button] }
            },
            None => button,
        }
    }
}

/// 一个滚动区，按 hikari 覆盖式滚动条的宿主约定包两层：外层（`data-hk-scroll`）
/// 恰好包着视口、只管定位——滚动条的轨道挂在它末尾；内层
/// （`data-hk-scroll-viewport`）才是滚动的那个。`class` 落在外层上，`axis`
/// 是 `"vertical"` / `"horizontal"` / `"both"`。轨道由宿主 chrome
/// （rust/admin/host/admin-chrome.js，hikari `useOverlayScrollbar` 的移植）挂。
pub fn scroll_region(class: &str, axis: &str, children: Vec<VNode>) -> VNode {
    rsx! {
        div { class: class, "data-hk-scroll": "true", "data-hk-scroll-axis": axis,
            div { class: "hk-scroll-viewport", "data-hk-scroll-viewport": "true", ..children }
        }
    }
}

/// 选择器加上「不在退场中的窗口里」。窗口被 vdom 摘掉之后会原地停一下演完
/// 退场（admin-chrome.js），这期间它还在 DOM 里，类名和 testid 都还是原来的；
/// 按「第一个命中」去量的查询得跳过它，免得量到一副正在淡出的旧窗口上。
fn live(selector: &str) -> String {
    format!("{selector}:not([data-hk-leaving] *)")
}

/// 列表页的壳：hikari `AdminTablePage`。页头（标题 + 右侧动作）、筛选槽、
/// 加载 / 出错 / 空三态都由它出；`body` 槽放调用方的表格卡片。
pub fn admin_table_page(props: AdminTablePageProps) -> VNode {
    AdminTablePage(props)
}

/// hikari `Card`。
pub fn card(children: VNode, id: Option<&str>) -> VNode {
    Card(CardProps {
        padded: false,
        class: "adm-list-card".to_string(),
        children: match id {
            // 表格卡片是一个滚动区：带 id 的那层只管定位（滚动条的轨道挂在它
            // 末尾），里面的 .adm-list-card__scroll 才滚。
            Some(id) => rsx! {
                div { "id": id, "data-hk-scroll": "true", ..vec![children] }
            },
            None => children,
        },
        ..Default::default()
    })
}

/// 由一个 [`HkAction`] 渲染的按钮：hikari `Button`，`testid` 经 `attrs` 落在
/// `<button>` 根元素上（浏览器套件的 toBeDisabled / toBeEnabled 读的就是它）。
pub fn action_button(action: &HkAction) -> VNode {
    Button(ButtonProps {
        variant: action.variant,
        size: ButtonSize::Md,
        disabled: action.disabled,
        children: VNode::Text(VText::new(action.label.as_str())),
        onclick: Some(event_handler(action.run.clone())),
        attrs: action
            .testid
            .as_deref()
            .map(|id| vec![("data-testid".to_string(), id.to_string())])
            .unwrap_or_default(),
        ..Default::default()
    })
}

/// hikari `Button`，签名对齐旧的 `dx::btn`（标签 / 附加类 / 禁用 / testid /
/// 按下）：调用点只换前缀。附加类里只认 `admin-btn--primary` / `--danger`
/// 两个修饰键，映射成 hikari variant；其余附加类原样追加到 `class`。
pub fn btn(
    label: &str,
    extra_class: &str,
    disabled: bool,
    testid: Option<&str>,
    run: impl Fn() + 'static,
) -> VNode {
    let (variant, rest): (ButtonVariant, Vec<&str>) = extra_class.split_whitespace().fold(
        (ButtonVariant::Secondary, Vec::new()),
        |(v, mut r), c| match c {
            "admin-btn--primary" => (ButtonVariant::Primary, r),
            "admin-btn--danger" => (ButtonVariant::Danger, r),
            "admin-btn--ghost" => (ButtonVariant::Ghost, r),
            other => {
                r.push(other);
                (v, r)
            }
        },
    );
    Button(ButtonProps {
        variant,
        size: ButtonSize::Md,
        disabled,
        children: VNode::Text(VText::new(label)),
        onclick: Some(event_handler(Rc::new(run))),
        attrs: testid
            .map(|id| vec![("data-testid".to_string(), id.to_string())])
            .unwrap_or_default(),
        class: rest.join(" "),
        ..Default::default()
    })
}

/// 弹窗。调用方只在弹窗该开着的时候渲染它；关闭走 `on_close`（遮罩、✕
/// 都汇到那里）。
///
/// 外壳是 Dioxus `ActionModal` 的 DOM（`.admin-action-modal`、`h3` 标题、
/// 无障碍名「关闭」的 ✕）：浏览器回归按这些数弹窗、找标题、关弹窗，而
/// hikari `Modal` 的 ✕ 文案钉死在 i18n 键 `hikari::modal.close` 上（查表用的
/// 是点号分段，这个键永远查不到，落到英文 "Close"），没有参数可改。页脚
/// 按钮是 Dioxus 的 `button.admin-btn`（`--primary` / `--danger` / `--ghost`）。
pub fn modal(
    title: &str,
    width: &str,
    on_close: impl Fn() + 'static,
    body: VNode,
    footer: Vec<HkAction>,
) -> VNode {
    let wide = width == "lg" || width == "xl";
    let footer_nodes: Vec<VNode> = footer.iter().map(action_button).collect();
    let frame = rsx! {
        div { class: "adm-modal-body",
            ..vec![body]
            div { class: "admin-form-actions", ..footer_nodes }
        }
    };
    action_modal(title, wide, Rc::new(on_close), frame)
}

/// 量一个元素的视口矩形：从 `#app` 起按选择器找第一个命中。
pub fn measure(selector: &str) -> Option<MenuAnchor> {
    use tairitsu_vdom::platform::{DomOps, LayoutOps};
    let platform = tairitsu_web::WitPlatform::new().ok()?;
    let app = crate::element_handle("app")?;
    let app = tairitsu_web::WitElement::from_raw(app);
    let element = platform.query_selector_on(&app, &live(selector))?;
    let rect = platform.get_bounding_client_rect(&element);
    Some(MenuAnchor {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    })
}

/// 在 `position: fixed` 的坐标系里量一个元素，附带要不要盯着它接着重量。
///
/// hikari 的 Select / Popover 面板是 fixed 定位。fixed 的坐标系默认是视口，
/// 但祖先只要带 transform / filter / `contain: layout` 这类属性，就成了 fixed
/// 后代的包含块，left / top 改从它的 padding box 左上角算起——hikari Modal
/// 的面板（`.hk-modal-content`）桌面靠 translate 居中、窄屏变成底部弹层后靠
/// contain: layout，都是这种祖先。所以这里不认具体的 class：沿祖先链按计算
/// 样式找最近的包含块，没有就是视口坐标。
///
/// 包含块或它上层的祖先被缩放 / 旋转时（弹窗入场动画的 scale 0.97 → 1，或者
/// 干脆带着常驻的缩放），屏幕上的矩形是变了形的，直接相减得到的偏移也带着这个
/// 形变。所以把各层变换的线性部分合起来求逆，用外接框的中心和大小反推本地
/// 矩形（[`exact_anchor`]）：量一次就是对的，与动画走到哪一帧无关。映射不是
/// 仿射的（透视、offset-path）时反推不了，退回直接相减，第二个值给
/// `true`，由 [`track_fixed`] 盯着变换追到它停下。
fn measure_fixed(selector: &str) -> Option<(MenuAnchor, bool)> {
    use tairitsu_vdom::platform::{DomOps, LayoutOps};
    use tairitsu_web::wit_platform::wasm_impl::bindings::tairitsu_browser::full::element;
    let platform = tairitsu_web::WitPlatform::new().ok()?;
    let app = crate::element_handle("app")?;
    let app = tairitsu_web::WitElement::from_raw(app);
    let trigger = platform.query_selector_on(&app, &live(selector))?;
    let rect = platform.get_bounding_client_rect(&trigger);
    let rect = ScreenRect::of(rect.x, rect.y, rect.width, rect.height);
    let mut anchor = MenuAnchor {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    };
    let Some(block) = fixed_containing_block(&platform, trigger.as_raw()) else {
        // 一路上谁都没变换过（变了就成了包含块），屏幕坐标就是视口坐标。触发元素
        // 自己的变换照样褪掉，和弹窗里贴的是同一个盒子。
        return match layout_box(&platform, trigger.as_raw(), rect) {
            Some(anchor) => Some((anchor, false)),
            // 褪不掉（带着透视，或者斜着转）：贴屏幕上的外接框，它还在变就追。
            None => Some((anchor, being_transformed(&platform, trigger.as_raw()))),
        };
    };
    // 包含块从 padding box 算起，而 get_bounding_client_rect 量的是 border box。
    let border = (
        css_px(&computed_style(&platform, block, "border-left-width")),
        css_px(&computed_style(&platform, block, "border-top-width")),
    );
    let block_rect = element::get_bounding_client_rect(block);
    let block_rect = ScreenRect::of(
        block_rect.x,
        block_rect.y,
        block_rect.width,
        block_rect.height,
    );
    match exact_anchor(&platform, trigger.as_raw(), block, rect, block_rect, border) {
        Some(local) => Some((local, false)),
        None => {
            anchor.x -= block_rect.x + border.0;
            anchor.y -= block_rect.y + border.1;
            let follow = being_transformed(&platform, trigger.as_raw());
            Some((anchor, follow))
        }
    }
}

/// 把触发元素和包含块在屏幕上的外接框换算回包含块 padding box 的本地坐标。
///
/// 外接框的中心就是矩形中心的像，所以中心之差只差一个线性变换；外接框的大小
/// 是矩形大小被各系数的绝对值撑出来的（[`Linear::unbounding`]），解开就有矩形
/// 自己的大小。映射不是仿射的、或者矩阵退化（缩放到了 0）时 `None`。
fn exact_anchor(
    platform: &tairitsu_web::WitPlatform,
    trigger: u64,
    block: u64,
    rect: ScreenRect,
    block_rect: ScreenRect,
    border: (f64, f64),
) -> Option<MenuAnchor> {
    let space = fixed_space(platform, trigger, block)?;
    let inverse = space.ancestors.inverse()?;
    let ((rect_x, rect_y), (block_x, block_y)) = (rect.center(), block_rect.center());
    let (center_x, center_y) = inverse.apply(rect_x - block_x, rect_y - block_y);
    let (block_width, block_height) = space
        .ancestors
        .unbounding(block_rect.width, block_rect.height)?;
    let (width, height) = outline(&space, rect)?;
    Some(MenuAnchor {
        x: center_x + block_width / 2.0 - border.0 - width / 2.0,
        y: center_y + block_height / 2.0 - border.1 - height / 2.0,
        width,
        height,
    })
}

/// 没有包含块祖先时用：触发元素自己的变换只沿坐标轴缩放的话，褪掉它、取布局
/// 盒子（视口坐标），和 [`outline`] 在弹窗里贴的是同一个盒子。被旋转 / 斜切的
/// 触发元素直接贴屏幕上的外接框，不用换算：`None`。
fn layout_box(
    platform: &tairitsu_web::WitPlatform,
    trigger: u64,
    rect: ScreenRect,
) -> Option<MenuAnchor> {
    let own = own_linear(platform, trigger)?;
    if !own.is_axis_aligned() {
        return None;
    }
    let (width, height) = own.unbounding(rect.width, rect.height)?;
    let (x, y) = rect.center();
    Some(MenuAnchor {
        x: x - width / 2.0,
        y: y - height / 2.0,
        width,
        height,
    })
}

/// 触发元素要贴的那个盒子在包含块坐标系里的宽高。它自己的变换只沿坐标轴缩放时
/// 贴布局盒子（悬停放大的按钮，下拉不跟着忽大忽小）；被旋转 / 斜切了就贴它
/// 旋转之后的轮廓。
fn outline(space: &FixedSpace, rect: ScreenRect) -> Option<(f64, f64)> {
    // 先褪掉祖先，得到屏幕外接框在包含坐标系里对应的那块；自身只沿坐标轴缩放时
    // 那只是放大的布局盒子，再褪掉它。被旋转 / 斜切的就贴这块——它正是触发元素
    // 旋转之后的轮廓（祖先也带着旋转时，取屏幕外接框对应的那个盒子），不去解它
    // 那个在 45° 上退化的矩阵。
    let (width, height) = space.ancestors.unbounding(rect.width, rect.height)?;
    if space.own.is_axis_aligned() {
        space.own.unbounding(width, height)
    } else {
        Some((width, height))
    }
}

/// 屏幕上的一个矩形：变换之后的外接框。
#[derive(Clone, Copy)]
struct ScreenRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl ScreenRect {
    fn of(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    fn center(self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

/// 包含块坐标系 → 屏幕的线性部分。
struct FixedSpace {
    /// 包含块自己和它所有祖先的变换，由内到外合成。
    ancestors: Linear,
    /// 触发元素自己的变换。
    own: Linear,
}

/// 触发元素到根的任何一层带透视 / preserve-3d / offset-path，映射就不再是仿射
/// 的：`None`。
fn fixed_space(
    platform: &tairitsu_web::WitPlatform,
    trigger: u64,
    block: u64,
) -> Option<FixedSpace> {
    use tairitsu_web::wit_platform::wasm_impl::bindings::tairitsu_browser::full::node;
    let mut current = Some(trigger);
    while let Some(raw) = current {
        if !is_initial(&computed_style(platform, raw, "perspective"), "none")
            || !is_initial(&computed_style(platform, raw, "transform-style"), "flat")
            || !is_initial(&computed_style(platform, raw, "offset-path"), "none")
        {
            return None;
        }
        current = node::get_parent_element(raw);
    }
    let mut ancestors = Linear::IDENTITY;
    let mut current = Some(block);
    while let Some(raw) = current {
        ancestors = ancestors.then(own_linear(platform, raw)?);
        current = node::get_parent_element(raw);
    }
    Some(FixedSpace {
        ancestors,
        own: own_linear(platform, trigger)?,
    })
}

/// 计算样式是不是它的 CSS 初始值（宿主不认识的属性读作空串，也算）。
fn is_initial(value: &str, initial: &str) -> bool {
    value.is_empty() || value == initial
}

/// 元素自己的变换里线性（不平移）的那部分，按规范的次序 transform → rotate →
/// scale；translate 是纯平移，不在线性里。哪种值算不了（带透视的 matrix3d、读
/// 不懂的 rotate）就 `None`。
fn own_linear(platform: &tairitsu_web::WitPlatform, raw: u64) -> Option<Linear> {
    Some(
        matrix_transform(&computed_style(platform, raw, "transform"))?
            .then(rotation(&computed_style(platform, raw, "rotate"))?)
            .then(stretch(&computed_style(platform, raw, "scale"))?),
    )
}

/// 2×2 线性变换（行主序）：x' = m11·x + m12·y，y' = m21·x + m22·y。
///
/// 各层变换按 2×2 相乘就够了，哪怕中间有 rotateX / rotateY：transform-style 是
/// flat 时（不是 flat 的 [`fixed_space`] 直接放弃），每层转完都先压回自己的
/// 平面，下一层作用的还是平面上的 x / y，z 轴不往下传——两层 rotateX(30°)
/// 在浏览器里量到的是压到 cos30·cos30，不是 cos60。所以这里只留每层变换作用
/// 在平面上的那一块；带透视的（那是除法，不是线性变换）不收。
#[derive(Clone, Copy, PartialEq)]
struct Linear {
    m11: f64,
    m12: f64,
    m21: f64,
    m22: f64,
}

impl Linear {
    const IDENTITY: Self = Self {
        m11: 1.0,
        m12: 0.0,
        m21: 0.0,
        m22: 1.0,
    };

    /// 先做 `self`、再做 `outer`。
    fn then(self, outer: Self) -> Self {
        Self {
            m11: outer.m11 * self.m11 + outer.m12 * self.m21,
            m12: outer.m11 * self.m12 + outer.m12 * self.m22,
            m21: outer.m21 * self.m11 + outer.m22 * self.m21,
            m22: outer.m21 * self.m12 + outer.m22 * self.m22,
        }
    }

    fn apply(self, x: f64, y: f64) -> (f64, f64) {
        (self.m11 * x + self.m12 * y, self.m21 * x + self.m22 * y)
    }

    fn inverse(self) -> Option<Self> {
        let det = self.m11 * self.m22 - self.m12 * self.m21;
        if det.abs() < 1e-9 {
            return None;
        }
        Some(Self {
            m11: self.m22 / det,
            m12: -self.m12 / det,
            m21: -self.m21 / det,
            m22: self.m11 / det,
        })
    }

    /// 宽 `width`、高 `height` 的矩形经这个变换后的外接框，反过来问矩形有多大：
    /// 外接框是 `|a|·width + |b|·height` 这样线性长出来的，解开就行。退化（压成了
    /// 一条线）时 `None`。
    fn unbounding(self, width: f64, height: f64) -> Option<(f64, f64)> {
        let (a, b) = (self.m11.abs(), self.m12.abs());
        let (c, d) = (self.m21.abs(), self.m22.abs());
        let det = a * d - b * c;
        if det.abs() < 1e-9 {
            return None;
        }
        Some((
            (d * width - b * height) / det,
            (a * height - c * width) / det,
        ))
    }

    /// 只沿坐标轴缩放（或者干脆不变）。
    fn is_axis_aligned(self) -> bool {
        self.m12.abs() < 1e-6 && self.m21.abs() < 1e-6
    }
}

/// 计算样式里的 `transform`：`none`、`matrix(a, b, c, d, e, f)` 或 `matrix3d(…)`，
/// 取作用在平面上的那一块。第 4 行不是 `0 0 0 1` 的 matrix3d 带透视，不是线性
/// 变换：`None`。阈值卡得很紧——动画收尾时透视项一路趋近 0，放宽了会把还没停下
/// 的变换当成线性的，拿着差零点几像素的结果提前撒手。
fn matrix_transform(value: &str) -> Option<Linear> {
    let value = value.trim();
    if is_initial(value, "none") {
        return Some(Linear::IDENTITY);
    }
    let (kind, args) = value.split_once('(')?;
    let args: Vec<f64> = args
        .trim_end_matches(')')
        .split(',')
        .map(|arg| arg.trim().parse().ok())
        .collect::<Option<_>>()?;
    match (kind.trim(), args.as_slice()) {
        ("matrix", [a, b, c, d, _, _]) => Some(Linear {
            m11: *a,
            m12: *c,
            m21: *b,
            m22: *d,
        }),
        ("matrix3d", n) if n.len() == 16 => {
            let linear =
                [3, 7, 11].into_iter().all(|i| n[i].abs() < 1e-9) && (n[15] - 1.0).abs() < 1e-9;
            linear.then(|| Linear {
                m11: n[0],
                m12: n[4],
                m21: n[1],
                m22: n[5],
            })
        }
        _ => None,
    }
}

/// 计算样式里的 `rotate`：`none`、`45deg`（即绕 z 轴；Chrome 把 `z 45deg` 也归一
/// 成这样）、`x 45deg` / `y 45deg`，或 `<x> <y> <z> <角度>` 的斜轴。
fn rotation(value: &str) -> Option<Linear> {
    let tokens: Vec<&str> = value.split_whitespace().collect();
    let degrees = |token: &str| -> Option<f64> { token.strip_suffix("deg")?.trim().parse().ok() };
    let named = |axis: &str| match axis {
        "x" => Some((1.0, 0.0, 0.0)),
        "y" => Some((0.0, 1.0, 0.0)),
        "z" => Some((0.0, 0.0, 1.0)),
        _ => None,
    };
    match tokens.as_slice() {
        [] | ["none"] => Some(Linear::IDENTITY),
        [angle] => turn((0.0, 0.0, 1.0), degrees(angle)?),
        [axis, angle] => turn(named(axis)?, degrees(angle)?),
        [x, y, z, angle] => turn(
            (x.parse().ok()?, y.parse().ok()?, z.parse().ok()?),
            degrees(angle)?,
        ),
        _ => None,
    }
}

/// 绕方向 `(x, y, z)` 转 `degrees` 度，取作用在平面上的那一块（Rodrigues 公式的
/// 前两行两列）。零向量不转。
fn turn((x, y, z): (f64, f64, f64), degrees: f64) -> Option<Linear> {
    let norm = (x * x + y * y + z * z).sqrt();
    if norm < 1e-9 {
        return Some(Linear::IDENTITY);
    }
    let (x, y, z) = (x / norm, y / norm, z / norm);
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (c, s, t) = (cos, sin, 1.0 - cos);
    Some(Linear {
        m11: t * x * x + c,
        m12: t * x * y - s * z,
        m21: t * x * y + s * z,
        m22: t * y * y + c,
    })
}

/// 计算样式里的 `scale`：`none`、`1.5`、`1.5 2` 或 `1.5 2 3`。
fn stretch(value: &str) -> Option<Linear> {
    let value = value.trim();
    if is_initial(value, "none") {
        return Some(Linear::IDENTITY);
    }
    let numbers: Vec<f64> = value
        .split_whitespace()
        .map(|number| number.trim().parse().ok())
        .collect::<Option<_>>()?;
    if numbers.len() > 3 {
        return None;
    }
    let (x, rest) = numbers.split_first()?;
    let y = rest.first().copied().unwrap_or(*x);
    Some(Linear {
        m11: *x,
        m12: 0.0,
        m21: 0.0,
        m22: y,
    })
}

/// 量一次 `selector`，把锚点交给 `on_anchor` 并请求重渲染；量不准（见
/// [`measure_fixed`]）而元素还在被变换时，就逐帧重量直到变换停下。
///
/// `on_anchor` 回报还要不要接着追（比如下拉还开着）。同一时刻只有最近一次
/// [`track_fixed`] 的那条链在追：连着几次事件各起一条链，旧的就此作废。
pub fn track_fixed(selector: String, on_anchor: Rc<dyn Fn(MenuAnchor) -> bool>) {
    let chain = TRACKING.with(|latest| {
        latest.set(latest.get().wrapping_add(1));
        latest.get()
    });
    track_frame(selector, on_anchor, None, 0, chain);
}

thread_local! {
    /// 最近一次 `track_fixed` 的编号；在追的链编号不等于它就作废。
    static TRACKING: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// 一条链最多追这么久，时间和帧数双限——时间戳的单位由宿主定，帧数不会。追到
/// 头还没停，那就是祖先带着常驻的非仿射变换，再追也对不上。不按「位置多久没
/// 变」收尾：延迟开始的动画、暂停中的动画都会先停一阵。
const MAX_FOLLOW_MS: f64 = 4000.0;
const MAX_FOLLOW_FRAMES: u32 = 600;

/// `started` 是这条链开始追的时刻，`frames` 是它已经追了几帧。
fn track_frame(
    selector: String,
    on_anchor: Rc<dyn Fn(MenuAnchor) -> bool>,
    started: Option<f64>,
    frames: u32,
    chain: u64,
) {
    let Some((anchor, follow)) = measure_fixed(&selector) else {
        return;
    };
    let keep_going = on_anchor(anchor);
    crate::request_remount();
    if !follow || !keep_going {
        return;
    }
    next_frame(move |now| {
        // 期间又有新一轮测量开始：这条链作废。
        if TRACKING.with(|latest| latest.get()) != chain {
            return;
        }
        let started = started.unwrap_or(now);
        if now - started >= MAX_FOLLOW_MS || frames >= MAX_FOLLOW_FRAMES {
            return;
        }
        track_frame(selector, on_anchor, Some(started), frames + 1, chain);
    });
}

/// 元素或它的哪个祖先此刻带着会改变几何的变换（transform / rotate / scale）。
///
/// 计算样式在过渡 / 动画期间给的是当前这一帧的值，动画一停回到 `none`，所以
/// 「变换停了」能判断得很准。单独的 translate 属性不在此列：它是纯平移，差值
/// 里已经抵消。
fn being_transformed(platform: &tairitsu_web::WitPlatform, start: u64) -> bool {
    use tairitsu_web::wit_platform::wasm_impl::bindings::tairitsu_browser::full::node;
    let mut current = Some(start);
    while let Some(raw) = current {
        if ["transform", "rotate", "scale"]
            .iter()
            .any(|property| !is_initial(&computed_style(platform, raw, property), "none"))
        {
            return true;
        }
        current = node::get_parent_element(raw);
    }
    false
}

/// 下一动画帧再跑 `run`，给它这一帧的时间戳（毫秒）。
fn next_frame(run: impl FnOnce(f64) + 'static) {
    use tairitsu_vdom::platform::TimerOps;
    if let Ok(platform) = tairitsu_web::WitPlatform::new() {
        platform.request_animation_frame(Box::new(run));
    }
}

/// 离 `start` 最近的 fixed 包含块祖先；`None` 表示一路到根都没有，包含块是视口。
fn fixed_containing_block(platform: &tairitsu_web::WitPlatform, start: u64) -> Option<u64> {
    use tairitsu_web::wit_platform::wasm_impl::bindings::tairitsu_browser::full::node;
    let mut current = node::get_parent_element(start);
    while let Some(raw) = current {
        if establishes_fixed_containing_block(platform, raw) {
            return Some(raw);
        }
        current = node::get_parent_element(raw);
    }
    None
}

/// 非 `none` 就让元素成为 fixed 后代包含块的属性（will-change 点名它们也算）。
const FIXED_CONTAINING_PROPERTIES: [&str; 8] = [
    "transform",
    "translate",
    "rotate",
    "scale",
    "perspective",
    "offset-path",
    "filter",
    "backdrop-filter",
];

/// 元素的计算样式是否让它成为 fixed 后代的包含块：[`FIXED_CONTAINING_PROPERTIES`]
/// 里的属性非 `none`（或 will-change 预告了它们）、带 layout / paint 的 contain、
/// 以及 container-type / content-visibility。
fn establishes_fixed_containing_block(platform: &tairitsu_web::WitPlatform, raw: u64) -> bool {
    // 宿主不认识的属性读作空串，一律按初始值对待。
    let differs = |property: &str, initial: &str| {
        let value = computed_style(platform, raw, property);
        !value.is_empty() && value != initial
    };
    let lists = |property: &str, keywords: &[&str]| {
        computed_style(platform, raw, property)
            // will-change 是逗号列表（"transform, opacity"），contain 是空格列表。
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|token| !token.is_empty())
            .any(|token| keywords.contains(&token))
    };
    FIXED_CONTAINING_PROPERTIES
        .iter()
        .any(|property| differs(property, "none"))
        || lists("will-change", &FIXED_CONTAINING_PROPERTIES)
        || lists("contain", &["layout", "paint", "strict", "content"])
        || differs("container-type", "normal")
        || differs("content-visibility", "visible")
}

/// 元素的计算样式（`getComputedStyle(el).getPropertyValue(name)`）。
fn computed_style(platform: &tairitsu_web::WitPlatform, raw: u64, property: &str) -> String {
    platform
        .get_computed_style_value(&tairitsu_web::WitElement::from_raw(raw), property)
        .unwrap_or_default()
}

/// 计算样式里的长度（`"1px"`）→ 数值；读不出来按 0 算。
fn css_px(value: &str) -> f64 {
    value
        .trim()
        .strip_suffix("px")
        .and_then(|number| number.trim().parse().ok())
        .unwrap_or(0.0)
}

/// 贴着锚点展开的动作菜单（右缘对齐锚点右缘，向下）。
///
/// 行语法沿用 hikari `HkMenu`（`button.hk-menu-row > 图标 + 标签`），面板是
/// `HkSelect` 的浮层外观（`.hk-select-popout*`），位置由 hikari 的
/// `popover_position_style` 算。
pub fn anchored_menu(anchor: MenuAnchor, actions: Vec<HkAction>, class: &str) -> VNode {
    let style = popover_position_style(
        PopoverPlacement::BottomEnd,
        PopoverAnchorRect {
            x: anchor.x,
            y: anchor.y,
            width: anchor.width,
            height: anchor.height,
        },
        4.0,
    );
    let rows: Vec<VNode> = actions
        .into_iter()
        .map(|action| {
            let HkAction {
                label,
                variant,
                disabled,
                icon,
                testid: _,
                run,
            } = action;
            let danger = variant == ButtonVariant::Danger;
            let glyph = icon.map(|icon| {
                rsx! {
                    span {
                        class: "hk-menu-item-icon",
                        {crate::lucide::lucide(icon, 16, "")}
                    }
                }
            });
            rsx! {
                // 同上：hikari Menu 的行节点。
                button {
                    "type": "button",
                    class: "hk-menu-row",
                    "data-danger": if danger { Some("true") } else { None },
                    disabled: disabled,
                    onclick: move |event: tairitsu_vdom::MouseEvent| {
                        event.stop_propagation();
                        run();
                    },
                    ..vec![glyph.unwrap_or_else(VNode::empty)]
                    span { class: "hk-menu-label", "{label}" }
                }
            }
        })
        .collect();
    let class = format!("hk-select-popout-host {class}");
    rsx! {
        div {
            class: class,
            "data-side": "bottom",
            "data-align": "end",
            style: style,
            "data-test-adm-row-menu": "1",
            div {
                class: "hk-select-popout",
                "role": "menu",
                div { class: "hk-menu-level", ..rows }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 版面
// ---------------------------------------------------------------------------

/// hikari `PageHeader`：页头——标题、副标题、右侧动作。列表页由
/// `AdminTablePage` 自带页头，这一给没有表格的页面用。
pub fn page_header(title: &str, subtitle: Option<String>, actions: Vec<VNode>) -> VNode {
    let action_slot = if actions.is_empty() {
        None
    } else {
        Some(rsx! {
            div { class: "hk-button-row", ..actions }
        })
    };
    PageHeader(PageHeaderProps {
        title: title.to_string(),
        subtitle,
        actions: action_slot,
        ..Default::default()
    })
}

/// hikari `Alert`：一条横幅（错误 / 提醒 / 信息 / 成功）。
pub fn alert(variant: AlertVariant, message: &str) -> VNode {
    Alert(AlertProps {
        variant,
        message: message.to_string(),
        ..Default::default()
    })
}

/// hikari `Spinner`：居中的加载指示。
pub fn spinner() -> VNode {
    Spinner(SpinnerProps {
        center: true,
        ..Default::default()
    })
}

/// hikari `FormField`：标签 + 控件 + 说明。标签留空则只渲染控件与说明。
///
/// 这个组件的样式来自 Rust 镜像自己的 `StyledComponent`，Vue 侧没有对应表，
/// 所以由 `scripts/publish/dump_hikari_mirror_css.py` 单独补一份
/// `admin-mirror.css`（见该脚本头注）。
pub fn form_field(label: &str, help: Option<String>, control: VNode) -> VNode {
    FormField(FormFieldProps {
        label: label.to_string(),
        help_text: help,
        children: control,
        ..Default::default()
    })
}

/// hikari `SectionCard`：一张带标题的分区卡片。`actions` 放在标题右侧，
/// `body` 是卡片正文（按 `adm-cfg-grid` 这类宿主网格自行排布）。
pub fn section_card(title: &str, actions: Vec<VNode>, body: Vec<VNode>) -> VNode {
    let action_slot = if actions.is_empty() {
        None
    } else {
        Some(rsx! {
            div { class: "hk-button-row", ..actions }
        })
    };
    SectionCard(SectionCardProps {
        title: title.to_string(),
        actions: action_slot,
        children: rsx! {
            div { class: "adm-section-body", ..body }
        },
        ..Default::default()
    })
}

// ---------------------------------------------------------------------------
// 表单字段
// ---------------------------------------------------------------------------

/// 一个字段怎么写回状态：`(页面状态, 字段键, 新值)`。各编辑器的
/// `set_*_field` 都是这个形状，写完会自己请求重挂。
pub type Setter = fn(&AppState, &str, &str);

/// 文本字段在 DOM 里的 id 前缀：`{前缀}{key}`，整页唯一。
const INPUT_ID_PREFIX: &str = "hkf-";

/// 按选择器读一个输入框此刻的值（从 `#app` 起找第一个命中）。
///
/// hikari 的 `Input` / `Textarea` 镜像在 `oninput` 里回传的是 `event.data`
/// ——本次输入插入的那几个字符，不是整个字段的新值（删除、粘贴、输入法
/// 组合时它更对不上）。宿主于是不收它给的值，事件一到就按选择器找到
/// 输入框直接读 DOM。tairitsu-web 给 `ChangeEvent.value` / `InputEvent.value`
/// 取值用的是同一个读法（`html-input-element` 的 getter 对 textarea 同样
/// 有效）。上游改传 `event.value`、且带它的 tairitsu 版本进了 hikari 的
/// 依赖下限之后，这里连同各 `oninput` 里的读值一起删掉。
pub fn dom_value(selector: &str) -> Option<String> {
    use tairitsu_vdom::platform::DomOps;
    use tairitsu_web::wit_platform::wasm_impl::bindings::tairitsu_browser::full::html_input_element;
    let platform = tairitsu_web::WitPlatform::new().ok()?;
    let app = crate::element_handle("app")?;
    let app = tairitsu_web::WitElement::from_raw(app);
    let element = platform.query_selector_on(&app, &live(selector))?;
    Some(html_input_element::get_value(element.as_raw()))
}

/// 文本 / 数字字段：hikari Input。输入即写状态；重挂时输入框的值与 DOM
/// 一致，diff 不出补丁，光标不动。
///
/// `key` 是这个输入框在页面里的 DOM 键（整页唯一，落在 id 上），`field`
/// 才是写回状态的字段名。
pub fn text_field(
    st: &AppState,
    set: Setter,
    key: &str,
    field: &str,
    label: &str,
    value: String,
    input_type: &'static str,
) -> VNode {
    text_field_opts(
        st,
        set,
        key,
        field,
        label,
        value,
        input_type,
        FieldOpts::default(),
    )
}

/// 带占位文字的 `text_field`（对齐 Dioxus 编辑器的 placeholder，浏览器回归
/// 按 `getByPlaceholder('道具名称')` 找输入框）。
// 参数与 Dioxus 组件的 props 逐项对应，不合并。
#[allow(clippy::too_many_arguments)]
pub fn text_field_ph(
    st: &AppState,
    set: Setter,
    key: &str,
    field: &str,
    label: &str,
    value: String,
    input_type: &'static str,
    placeholder: Option<&str>,
) -> VNode {
    text_field_opts(
        st,
        set,
        key,
        field,
        label,
        value,
        input_type,
        FieldOpts {
            placeholder: placeholder.map(str::to_string),
            ..Default::default()
        },
    )
}

/// [`text_field`] / [`textarea_field`] 的可选项。简写只管「标签 + 值 + 写回」；
/// 编辑器里少数字段还要多带三样东西，收在这里而不是再叠参数：
/// - 占位文字（浏览器回归按 `getByPlaceholder` 找输入框）；
/// - 直接落在输入框元素上的属性——`data-testid`、`min` 这类。hikari 镜像的
///   `attrs` 透传会把它写在控件自己的元素上，所以 testid 不必另包一层 div；
/// - 禁用态（只读的 ID 框、保存中）。
#[derive(Default)]
pub struct FieldOpts {
    pub placeholder: Option<String>,
    pub attrs: Vec<(String, String)>,
    pub disabled: bool,
}

impl FieldOpts {
    /// 只带 `data-testid` 的字段。
    pub fn testid(testid: &str) -> Self {
        Self {
            attrs: vec![("data-testid".to_string(), testid.to_string())],
            ..Default::default()
        }
    }
}

/// 不写回任何状态的 [`Setter`]：只读字段（禁用的 ID 框）用它。
pub fn noop_setter(_: &AppState, _: &str, _: &str) {}

/// 弹窗壳：hikari `Modal`，签名对齐旧的 `dx::action_modal`。内置 ✕ 关掉
/// （`closable` 开着让遮罩可关，但内置 ✕ 的无障碍名是英文 "Close"——i18n 键在
/// tairitsu 下查不到——后台是中文界面，所以 ✕ 放进 `header_actions` 自己画，
/// 内置那个由 admin.css 藏掉）。
pub fn action_modal(title: &str, wide: bool, on_close: Rc<dyn Fn()>, body: VNode) -> VNode {
    let close_x = on_close.clone();
    let title = title.to_string();
    Modal(ModalProps {
        open: true,
        title: Some(title),
        closable: true,
        on_close: Some(EventHandler::new(move |_: tairitsu_vdom::MouseEvent| {
            on_close()
        })),
        width: if wide {
            "48rem".to_string()
        } else {
            "36rem".to_string()
        },
        // 中文「关闭」是 hikari IconButton + lucide 字形（IconButton 的 icon 属性
        // 只收 MDI，后台图标统一走 lucide，所以字形走 children 默认槽）。
        header_actions: Some(rsx! {
            {icon_button_lucide(
                LucideIcon::X,
                "关闭",
                IconButtonVariant::Ghost,
                IconButtonSize::S24,
                "",
                None,
                Rc::new(move || close_x()),
            )}
        }),
        children: body,
        ..Default::default()
    })
}

// ---------------------------------------------------------------------------
// 从 dx.rs 搬来的最后一批（dx.rs 已删除）：向导 / 步骤条 / 吐司 / 全屏遮罩 / 开关 /
// 小数字框 / 页签 / 确认警示 / 搜索框。它们是后台自己的片段，不是 hikari 组件的
// 对应物；内部全部走 hikari（action_modal / btn / FormField）。
// ---------------------------------------------------------------------------

/// 向导的步骤条：hikari `Stepper`（数字 + 连接线）画条，步骤标题紧随其下一行
/// ——hikari 的 `Steps` 已并入 `Stepper`，标题 / 描述按上游自述不再表达。
pub fn step_indicator(steps: &[&str], current: usize) -> VNode {
    let labels: Vec<VNode> = steps
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let class = if index == current {
                "adm-step-label adm-step-label--active"
            } else if index < current {
                "adm-step-label adm-step-label--done"
            } else {
                "adm-step-label"
            };
            let text = format!("{}. {label}", index + 1);
            rsx! {
                span { class: class, "{text}" }
            }
        })
        .collect();
    rsx! {
        div { class: "adm-step-strip",
            {Stepper(StepperProps {
                current,
                total: steps.len(),
                direction: StepperDirection::Horizontal,
                class: "adm-step-strip__bar".to_string(),
            })}
            div { class: "adm-step-strip__labels", ..labels }
        }
    }
}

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
    // 步骤导航按传入的 `step` 与 `steps` 长度算：首步给「取消」，中间步给
    // 「← 返回」；末步给「确认」，非末步给「下一步」。两步是当前唯一的用法，
    // 但多步接入时不会再静默跳到写死的 0 / 1。
    let is_first = step == 0;
    let is_last = step >= steps.len().saturating_sub(1);
    let change = Rc::new(on_step_change);
    let mut actions_right: Vec<VNode> = Vec::new();
    if is_first {
        actions_right.push(btn("取消", "", disabled, None, move || cancel_close()));
    } else {
        let change = change.clone();
        let prev = step.saturating_sub(1);
        actions_right.push(btn("← 返回", "", disabled, None, move || change(prev)));
    }
    if is_last {
        actions_right.push(btn(
            "确认",
            "admin-btn--primary",
            disabled,
            None,
            on_confirm,
        ));
    } else {
        let next = step + 1;
        actions_right.push(btn(
            "下一步",
            "admin-btn--primary",
            disabled || !can_proceed,
            None,
            move || change(next),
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
                {icon_button_lucide(
                    LucideIcon::Copy,
                    "复制错误信息",
                    IconButtonVariant::Ghost,
                    IconButtonSize::S24,
                    "",
                    Some("复制错误信息".to_string()),
                    Rc::new(move || copy_to_clipboard(&message_for_copy)),
                )}
            }
            {icon_button_lucide(
                LucideIcon::X,
                "关闭提示",
                IconButtonVariant::Ghost,
                IconButtonSize::S24,
                "",
                None,
                Rc::new(move || crate::state::hide_toast(id)),
            )}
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

/// 全屏加载遮罩（`AdminLayout` 的 `busy` 分支）：hikari `LoadingVeil`。
/// 根是 `.hk-loading-veil[role=status]`——浏览器套件按它断言「保存完成后
/// 遮罩已撤」。
pub fn fullscreen_overlay() -> VNode {
    LoadingVeil(LoadingVeilProps {
        active: true,
        label: "处理中…".to_string(),
    })
}

/// `BoolField`：标签 + hikari `Switch`（滑块开关，不是配置页的双按钮
/// `toggle-group`）。
pub fn switch_input(
    label: &str,
    value: bool,
    help: Option<&str>,
    disabled: bool,
    on_change: impl Fn(bool) + 'static,
) -> VNode {
    form_field(
        label,
        help.map(str::to_string),
        Switch(SwitchProps {
            checked: value,
            disabled,
            aria_label: Some(label.to_string()),
            on_change: Some(EventHandler::new(move |next: bool| on_change(next))),
            ..Default::default()
        }),
    )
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
    form_field(
        label,
        None,
        Input(InputProps {
            bare: true,
            input_type: Some("number".to_string()),
            model_value: value.to_string(),
            disabled,
            class: "admin-input admin-input--small".to_string(),
            attrs: vec![
                ("min".to_string(), "0".to_string()),
                ("max".to_string(), max.to_string()),
            ],
            oninput: Some(EventHandler::new(move |text: String| {
                if let Ok(num) = text.trim().parse::<u64>() {
                    on_change(num.min(max));
                }
            })),
            ..Default::default()
        }),
    )
}

/// 下钻弹窗的页签：hikari `Tabs` 的 DOM（`.hk-tabs-header > .hk-tabs-nav` 里一排
/// `button.hk-tab[.hk-tab-active]`），样式走 hikari 的 tabs 表。
///
/// 不直接用 `Tabs` 组件：它在内部 signal 里自持 `default_active`，而后台的页签是
/// 受控的（点击写 AppState、重挂载），两份状态会分叉。这里只借它的外观。
pub fn tabs(
    options: &[(&str, &str)],
    active: &str,
    disabled: bool,
    on_change: Rc<dyn Fn(&str)>,
) -> VNode {
    let mut nodes: Vec<VNode> = Vec::new();
    for (value, label) in options {
        let is_active = *value == active;
        let class = if is_active {
            "hk-tab hk-tab-active"
        } else {
            "hk-tab"
        };
        let value = (*value).to_string();
        let label = (*label).to_string();
        let change = on_change.clone();
        nodes.push(rsx! {
            button {
                class: class,
                "type": "button",
                "role": "tab",
                "aria-selected": if is_active { "true" } else { "false" },
                disabled: disabled,
                onclick: move |_: tairitsu_vdom::MouseEvent| change(&value),
                span { class: "hk-tabs-tab-label", "{label}" }
            }
        });
    }
    // 页签条是一个横向滚动区：hikari 的页签头自己滚（原生条已藏），外面包一
    // 层定位宿主给轨道。
    rsx! {
        div { class: "adm-tabs-host", "data-hk-scroll": "true", "data-hk-scroll-axis": "horizontal",
            div { class: "hk-tabs-header adm-tabs", "data-hk-scroll-viewport": "true",
                div { class: "hk-tabs-nav", "role": "tablist", ..nodes }
            }
        }
    }
}

/// 确认对话框的警示块：hikari `Alert`（error，带标题），正文是说明 + 提示
/// 两行。
pub fn confirm_warning(title: &str, info: String, hint: &str) -> VNode {
    Alert(AlertProps {
        variant: AlertVariant::Error,
        title: Some(title.to_string()),
        message: String::new(),
        body: Some(rsx! {
            p { class: "adm-confirm-info", "{info}" }
            p { class: "adm-confirm-hint", "{hint}" }
        }),
        ..Default::default()
    })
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
    // 输入框是 hikari Input 的 bare 分支：class 落在元素本身，搜索框自己的
    // 外观（.admin-search-box__input[--active]）与焦点/失焦接线都保留——
    // 下拉定位按 .admin-search-box__input:focus 量元素。
    let input_node = Input(InputProps {
        bare: true,
        model_value: value,
        input_type: Some("text".to_string()),
        placeholder: Some(placeholder),
        disabled: props.disabled,
        class: input_class.to_string(),
        onfocus: Some(EventHandler::new(move |_: tairitsu_vdom::FocusEvent| {
            focus()
        })),
        onblur: Some(EventHandler::new(move |_: tairitsu_vdom::FocusEvent| {
            blur()
        })),
        oninput: Some(EventHandler::new(move |v: String| input(v))),
        ..Default::default()
    });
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
                Some(clear) => icon_button_lucide(
                    LucideIcon::X,
                    "清除已选项",
                    IconButtonVariant::Ghost,
                    IconButtonSize::S24,
                    "",
                    None,
                    Rc::new(move || clear()),
                ),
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
                    // 异步搜索下拉的选项行：hikari 的 Select 选项是它内部渲染的，
                    // 不接外部数据源，所以这一层是后台自己的片段（class 来自
                    // .admin-search-dropdown-portal，随搜索框一起）。
                    button {
                        class: "admin-search-dropdown-portal__item",
                        "type": "button",
                        onclick: move |_: tairitsu_vdom::MouseEvent| select(id, name.clone()),
                        span { class: "admin-search-dropdown-portal__id", "{id_text}" }
                        span { class: "admin-search-dropdown-portal__name", "{name_text}" }
                    }
                });
            }
            // 下拉是一个滚动区（结果多过 8 条才会滚）：定位和边框在外层，滚动
            // 在里面——测试量的是外层的矩形，它与输入框对齐。
            rsx! {
                div { class: "admin-search-dropdown-portal", style: style.as_str(), "data-hk-scroll": "true",
                    div { class: "admin-search-dropdown-portal__scroll", "data-hk-scroll-viewport": "true", ..items }
                }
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

// ---------------------------------------------------------------------------
// 回调模型的表单件：签名与旧 dx 件逐一相同（标签 / 值 / 提示 / 禁用 / on_change），
// 内部是 hikari Input / Select / Switch + FormField。user_data.rs 的下钻弹窗用
// 这一套（每字段直接回调写草稿），调用点只换前缀。
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 表单排版（旧 dx::form_section / row / col / row2 / form_actions 的家）：这些是
// 带类的 div，不是组件——hikari 没有 12 栅格，shittim-chest 直接写 Tailwind 类。
// 下钻弹窗的表单靠它们排布，类名沿用（样式在 admin.css / admin-dx.css 里）。
// ---------------------------------------------------------------------------

/// 表单小节：标题 + 内容（旧 `dx::form_section`）。
pub fn section(title: &str, children: Vec<VNode>) -> VNode {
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

/// 12 列网格的一行（旧 `dx::row`）。
pub fn row(children: Vec<VNode>, gap: &str) -> VNode {
    let style = format!("gap: {gap};");
    rsx! {
        div { class: "admin-row", style: style.as_str(), ..children }
    }
}

/// 一列（旧 `dx::col`）。
pub fn col(span: u32, children: Vec<VNode>) -> VNode {
    let class = format!("admin-col admin-col--{span}");
    rsx! {
        div { class: class.as_str(), ..children }
    }
}

/// 两列各占一半的一行（旧 `dx::row2`）。
pub fn row2(left: VNode, right: VNode) -> VNode {
    row(vec![col(6, vec![left]), col(6, vec![right])], "12px")
}

/// 动作条（旧 `dx::form_actions`）：左（危险动作）/ 右（取消 + 主操作）。
pub fn form_actions(left: Vec<VNode>, right: Vec<VNode>) -> VNode {
    rsx! {
        div { class: "admin-form-actions",
            div { class: "admin-form-actions__left", ..left }
            div { class: "admin-form-actions__right", ..right }
        }
    }
}

/// 带 id / testid 的下拉（旧 `dx::select_with_id`）：效果绑定用，值不在选项里
/// 时补一项「{值}（已有配置）」。hikari `Select` 原生分支 + attrs 透传。
#[allow(clippy::too_many_arguments)]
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
    let mut opts: Vec<SelectOption> = Vec::new();
    if missing && missing_hint {
        opts.push(SelectOption {
            value: value.clone(),
            label: format!("{value}（已有配置）"),
            disabled: false,
        });
    }
    for (v, l) in options {
        opts.push(SelectOption {
            value: (*v).to_string(),
            label: (*l).to_string(),
            disabled: false,
        });
    }
    let field_label = label.to_string();
    form_field(
        &field_label,
        None,
        Select(SelectProps {
            model_value: value,
            options: opts,
            disabled,
            native: true,
            attrs: vec![
                ("id".to_string(), id.to_string()),
                ("data-testid".to_string(), id.to_string()),
            ],
            on_value_change: Some(EventHandler::new(move |v: String| on_change(v))),
            ..Default::default()
        }),
    )
}

/// 二选一切换（旧 `dx::bool_input`）：两个 hikari `Button`，选中的是 Primary、
/// 另一个 Ghost；标签与提示在上方。
#[allow(clippy::too_many_arguments)]
pub fn bool_input(
    label: &str,
    value: bool,
    true_label: &str,
    false_label: &str,
    hint: &str,
    disabled: bool,
    on_change: impl Fn(bool) + 'static,
) -> VNode {
    let on_change = Rc::new(on_change);
    let pick_true = on_change.clone();
    let pick_false = on_change.clone();
    let hint = hint.to_string();
    rsx! {
        div { class: "config-field",
            span { class: "field-label", "{label}" }
            if !hint.is_empty() {
                span { class: "field-hint", "{hint}" }
            }
            div { class: "toggle-group",
                {btn(true_label, if value { "admin-btn--primary" } else { "admin-btn--ghost" }, disabled, None, move || pick_true(true))}
                {btn(false_label, if value { "admin-btn--ghost" } else { "admin-btn--primary" }, disabled, None, move || pick_false(false))}
            }
        }
    }
}

/// 回调模型的输入框：标签 + hikari `Input`。`opts.attrs` 透传 testid / id /
/// min / max / step / maxlength；解析失败怎么处理由调用方在 `on_change` 里定
/// （数字字段解析不了就不写回，与旧行为一致）。
pub fn input_cb(
    label: &str,
    value: &str,
    input_type: &'static str,
    opts: FieldOpts,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    form_field(
        label,
        None,
        Input(InputProps {
            model_value: value.to_string(),
            input_type: Some(input_type.to_string()),
            placeholder: opts.placeholder,
            disabled: opts.disabled,
            attrs: opts.attrs,
            oninput: Some(EventHandler::new(move |v: String| on_change(v))),
            ..Default::default()
        }),
    )
}

/// 不带标签的 hikari `Input`（外壳由调用方画）：`bare` 让 `class` 落在元素
/// 本身、不带 hikari 的盒子，`attrs` 照常透传。筛选值与搜索框用。
pub fn bare_input(
    value: &str,
    input_type: &'static str,
    class: &str,
    opts: FieldOpts,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    Input(InputProps {
        bare: true,
        model_value: value.to_string(),
        input_type: Some(input_type.to_string()),
        placeholder: opts.placeholder,
        disabled: opts.disabled,
        attrs: opts.attrs,
        class: class.to_string(),
        oninput: Some(EventHandler::new(move |v: String| on_change(v))),
        ..Default::default()
    })
}

/// 回调模型的下拉框：标签 + hikari `Select`（native 分支：真 `<select>`）。
/// 选项是 (值, 文案, 禁用)；`attrs` 透传 id / testid。
pub fn select_cb(
    label: &str,
    value: &str,
    options: &[(String, String, bool)],
    attrs: Vec<(String, String)>,
    disabled: bool,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    form_field(
        label,
        None,
        Select(SelectProps {
            native: true,
            model_value: value.to_string(),
            options: options
                .iter()
                .map(|(v, l, d)| SelectOption {
                    value: v.clone(),
                    label: l.clone(),
                    disabled: *d,
                })
                .collect(),
            disabled,
            attrs,
            on_value_change: Some(EventHandler::new(move |v: String| on_change(v))),
            ..Default::default()
        }),
    )
}

/// hikari `RadioGroup`：一组单选项（值 / 文案），纵向排布。
///
/// hikari 的 `RadioOption` 没有 per-option 属性槽，所以整组只能带一个标记；
/// 定位单选项按无障碍名（`getByRole('radio', { name })`）。
pub fn radio_group(
    value: &str,
    options: &[(&str, &str)],
    disabled: bool,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    RadioGroup(RadioGroupProps {
        value: Some(value.to_string()),
        options: options
            .iter()
            .map(|(v, l)| RadioOption::new(*v, *l))
            .collect(),
        disabled,
        direction: RadioDirection::Vertical,
        on_change: Some(EventHandler::new(move |v: String| on_change(v))),
        ..Default::default()
    })
}

/// 不带标签的 hikari `Select`（native 分支：真 `<select>`，`class` 与 attrs 落在
/// 元素上）。筛选行的 operator 下拉用。
pub fn bare_select(
    value: &str,
    options: &[(String, String)],
    class: &str,
    attrs: Vec<(String, String)>,
    disabled: bool,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    Select(SelectProps {
        native: true,
        model_value: value.to_string(),
        options: options
            .iter()
            .map(|(v, l)| SelectOption {
                value: v.clone(),
                label: l.clone(),
                disabled: false,
            })
            .collect(),
        disabled,
        class: class.to_string(),
        attrs,
        on_value_change: Some(EventHandler::new(move |v: String| on_change(v))),
        ..Default::default()
    })
}

/// 回调模型的多行框：标签 + hikari `Textarea`。
pub fn textarea_input_cb(
    label: &str,
    value: &str,
    rows: u32,
    opts: FieldOpts,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    form_field(
        label,
        None,
        Textarea(TextareaProps {
            model_value: value.to_string(),
            rows,
            placeholder: opts.placeholder,
            disabled: opts.disabled,
            attrs: opts.attrs,
            oninput: Some(EventHandler::new(move |v: String| on_change(v))),
            ..Default::default()
        }),
    )
}

/// 回调模型的文本字段（旧 `dx::text_input`）。
pub fn text_input_cb(
    label: &str,
    value: &str,
    placeholder: &str,
    disabled: bool,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    form_field(
        label,
        None,
        Input(InputProps {
            model_value: value.to_string(),
            placeholder: (!placeholder.is_empty()).then(|| placeholder.to_string()),
            disabled,
            oninput: Some(EventHandler::new(move |v: String| on_change(v))),
            ..Default::default()
        }),
    )
}

/// 回调模型的无符号数字字段（旧 `dx::number_input`）：解析失败（清空、输入中）
/// 不写回，与 Dioxus 一致。min / max / step 经 hikari 的 attrs 透传落到元素上。
#[allow(clippy::too_many_arguments)]
pub fn number_input_cb(
    label: &str,
    value: u64,
    min: Option<u64>,
    max: Option<u64>,
    step: Option<u64>,
    help: Option<&str>,
    disabled: bool,
    on_change: impl Fn(u64) + 'static,
) -> VNode {
    let mut attrs = vec![(
        "step".to_string(),
        step.map(|v| v.to_string())
            .unwrap_or_else(|| "1".to_string()),
    )];
    if let Some(v) = min {
        attrs.push(("min".to_string(), v.to_string()));
    }
    if let Some(v) = max {
        attrs.push(("max".to_string(), v.to_string()));
    }
    form_field(
        label,
        help.map(str::to_string),
        Input(InputProps {
            input_type: Some("number".to_string()),
            model_value: value.to_string(),
            attrs,
            disabled,
            oninput: Some(EventHandler::new(move |v: String| {
                if let Ok(num) = v.trim().parse::<u64>() {
                    on_change(num);
                }
            })),
            ..Default::default()
        }),
    )
}

/// 回调模型的下拉（旧 `dx::select_input`）：hikari `Select` 的原生分支
/// （`native: true`——一个真正的 `<select>`，浏览器套件的 selectOption 认它；
/// 自定义面板要管开合锚点，回调模型的调用方没有那份状态）。选项是 (值, 文案)。
pub fn select_input_cb(
    label: &str,
    value: &str,
    options: &[(&str, &str)],
    help: Option<&str>,
    disabled: bool,
    on_change: impl Fn(String) + 'static,
) -> VNode {
    let opts: Vec<SelectOption> = options
        .iter()
        .map(|(v, l)| SelectOption {
            value: (*v).to_string(),
            label: (*l).to_string(),
            disabled: false,
        })
        .collect();
    form_field(
        label,
        help.map(str::to_string),
        Select(SelectProps {
            model_value: value.to_string(),
            options: opts,
            disabled,
            native: true,
            on_value_change: Some(EventHandler::new(move |v: String| on_change(v))),
            ..Default::default()
        }),
    )
}

/// 带可选项的 `text_field`（见 [`FieldOpts`]）。
// 参数与 Dioxus 组件的 props 逐项对应，不合并。
#[allow(clippy::too_many_arguments)]
pub fn text_field_opts(
    st: &AppState,
    set: Setter,
    key: &str,
    field: &str,
    label: &str,
    value: String,
    input_type: &'static str,
    opts: FieldOpts,
) -> VNode {
    let field_state = st.clone();
    let field_name = field.to_string();
    let selector = format!("#{INPUT_ID_PREFIX}{key}");
    Input(InputProps {
        id: Some(format!("{INPUT_ID_PREFIX}{key}")),
        // 标签留空 = 不渲染标签行（搜索框这类自带占位文字的格子）。
        label: (!label.is_empty()).then(|| label.to_string()),
        placeholder: opts.placeholder,
        disabled: opts.disabled,
        attrs: opts.attrs,
        model_value: value,
        input_type: Some(input_type.to_string()),
        oninput: Some(EventHandler::new(move |_inserted: String| {
            // 找不到输入框时保持原状态，别把空值写回去冲掉用户敲的字。
            if let Some(text) = dom_value(&selector) {
                set(&field_state, &field_name, &text);
            }
        })),
        ..Default::default()
    })
}

/// 多行字段：标签 + hikari Textarea（它自己不带标签）。标签留空则不渲染
/// 标签行。hikari 的 Textarea 不收 id，`key` 落在包着它的 label 的
/// `data-hk-field` 上。
pub fn textarea_field(
    st: &AppState,
    set: Setter,
    key: &str,
    field: &str,
    label: &str,
    value: String,
    rows: u32,
) -> VNode {
    textarea_field_opts(
        st,
        set,
        key,
        field,
        label,
        value,
        rows,
        FieldOpts::default(),
    )
}

/// 带可选项的 `textarea_field`（占位文字 / 透传属性 / 禁用态，见 [`FieldOpts`]）。
// 参数与 Dioxus 组件的 props 逐项对应，不合并。
#[allow(clippy::too_many_arguments)]
pub fn textarea_field_opts(
    st: &AppState,
    set: Setter,
    key: &str,
    field: &str,
    label: &str,
    value: String,
    rows: u32,
    opts: FieldOpts,
) -> VNode {
    let field_state = st.clone();
    let field_name = field.to_string();
    let selector = format!("[data-hk-field=\"{key}\"] textarea");
    let area = Textarea(TextareaProps {
        placeholder: opts.placeholder,
        disabled: opts.disabled,
        attrs: opts.attrs,
        model_value: value,
        rows,
        oninput: Some(EventHandler::new(move |_inserted: String| {
            if let Some(text) = dom_value(&selector) {
                set(&field_state, &field_name, &text);
            }
        })),
        ..Default::default()
    });
    let label_node = if label.is_empty() {
        VNode::empty()
    } else {
        rsx! {
            span { "{label}" }
        }
    };
    let kids: Vec<VNode> = vec![label_node, area];
    rsx! {
        label {
            class: "adm-editor-field adm-editor-wide",
            "data-hk-field": key,
            ..kids
        }
    }
}

/// 开关：hikari Switch。镜像不存状态，翻转后的动作由宿主给。
pub fn switch(checked: bool, label: &str, toggle: impl Fn() + 'static) -> VNode {
    Switch(SwitchProps {
        checked,
        label: Some(label.to_string()),
        on_change: Some(EventHandler::new(move |_next: bool| toggle())),
        children: VNode::empty(),
        ..Default::default()
    })
}

/// 下拉：hikari Select。
///
/// 镜像不存状态：开合与锚点由宿主记在 `select_ui` 上（一次只开一个），
/// 桌面上的「点外部关闭」也归宿主——打开时铺一层透明遮罩，层级压在
/// 弹出面板之下、同一层叠上下文的其余内容之上。
pub fn select_field(
    st: &AppState,
    set: Setter,
    key: &'static str,
    field: &'static str,
    label: &str,
    options: Vec<(String, String)>,
    value: String,
) -> VNode {
    let open = st.select_ui.get().filter(|ui| ui.key == key);
    let is_open = open.is_some();
    let toggle_state = st.clone();
    let pick_state = st.clone();
    let close_state = st.clone();
    let key_for_toggle = key.to_string();
    let select = Select(SelectProps {
        label: Some(label.to_string()),
        options: options
            .into_iter()
            .map(|(value, label)| SelectOption {
                value,
                label,
                disabled: false,
            })
            .collect(),
        model_value: value,
        open: is_open,
        anchor: open.map(|ui| PopoverAnchorRect {
            x: ui.anchor.x,
            y: ui.anchor.y,
            width: ui.anchor.width,
            height: ui.anchor.height,
        }),
        on_open_change: Some(EventHandler::new(move |open: bool| {
            if !open {
                toggle_state.select_ui.inner().set(None);
                crate::request_remount();
                return;
            }
            // 打开这一刻量一次；弹窗还在入场动画里就接着逐帧重量（见 track_fixed）。
            let follow_state = toggle_state.clone();
            let key = key_for_toggle.clone();
            let first = Rc::new(std::cell::Cell::new(true));
            track_fixed(
                format!("[data-hk-select=\"{key}\"] .hk-select-trigger"),
                Rc::new(move |anchor| {
                    // 逐帧追的过程中下拉已经关掉（或换成了别的）：别再把它打开，
                    // 也不用再追。
                    let open = first.replace(false)
                        || follow_state.select_ui.get().is_some_and(|ui| ui.key == key);
                    if open {
                        follow_state.select_ui.inner().set(Some(RowMenu {
                            key: key.clone(),
                            anchor,
                        }));
                    }
                    open
                }),
            );
        })),
        on_value_change: Some(EventHandler::new(move |value: String| {
            set(&pick_state, field, &value);
            pick_state.select_ui.inner().set(None);
            crate::request_remount();
        })),
        ..Default::default()
    });
    let backdrop = if is_open {
        rsx! {
            div {
                class: "admin-select-backdrop",
                onclick: move |_| {
                    close_state.select_ui.inner().set(None);
                    crate::request_remount();
                },
            }
        }
    } else {
        VNode::empty()
    };
    let parts: Vec<VNode> = vec![select, backdrop];
    rsx! {
        div {
            class: "admin-select",
            "data-hk-select": key,
            ..parts
        }
    }
}
