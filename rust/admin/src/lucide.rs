//! Lucide icons as inline SVG, byte-faithful to the lucide bundle the plugin
//! ships (plugin/wasm/lucide.min.js): the same data createIcons injects for the
//! Dioxus build's <i data-lucide=...>, so the two backends draw the same stroke.
//!
//! The tairitsu backend has no JS runtime to run createIcons, so the glyphs are
//! inlined here instead. Every admin icon goes through this module; the filled
//! MDI glyphs are not used anywhere in admin.

use tairitsu_macros::rsx;
use tairitsu_vdom::VNode;

/// The icons admin draws. The first thirteen are Dioxus's IconName verbatim
/// (rust/admin/src/dioxus/components/icon.rs); the rest serve the account menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LucideIcon {
    Plus,
    SquarePen,
    Search,
    RotateCcw,
    Check,
    ChevronsDown,
    LoaderCircle,
    Save,
    Copy,
    X,
    CircleCheckBig,
    CircleX,
    Trash2,
    House,
    BookOpen,
    ArrowRight,
    LogOut,
    ExternalLink,
    RefreshCw,
    Pencil,
    /// 筛选的开关（页头 chrome）：hikari 的 `HkFilterTrigger` 画的同一枚漏斗。
    Filter,
}

impl LucideIcon {
    /// The inner SVG markup, exactly as lucide would inject it.
    fn inner(self) -> &'static str {
        match self {
            LucideIcon::Plus => r##"<path d="M5 12h14"/><path d="M12 5v14"/>"##,
            LucideIcon::SquarePen => {
                r##"<path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.375 2.625a1 1 0 0 1 3 3l-9.013 9.014a2 2 0 0 1-.853.505l-2.873.84a.5.5 0 0 1-.62-.62l.84-2.873a2 2 0 0 1 .506-.852z"/>"##
            }
            LucideIcon::Search => {
                r##"<path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/>"##
            }
            LucideIcon::RotateCcw => {
                r##"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/>"##
            }
            LucideIcon::Check => r##"<path d="M20 6 9 17l-5-5"/>"##,
            LucideIcon::ChevronsDown => r##"<path d="m7 6 5 5 5-5"/><path d="m7 13 5 5 5-5"/>"##,
            LucideIcon::LoaderCircle => r##"<path d="M21 12a9 9 0 1 1-6.219-8.56"/>"##,
            LucideIcon::Save => {
                r##"<path d="M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7"/><path d="M7 3v4a1 1 0 0 0 1 1h7"/>"##
            }
            LucideIcon::Copy => {
                r##"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"##
            }
            LucideIcon::X => r##"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"##,
            LucideIcon::CircleCheckBig => {
                r##"<path d="M21.801 10A10 10 0 1 1 17 3.335"/><path d="m9 11 3 3L22 4"/>"##
            }
            LucideIcon::CircleX => {
                r##"<circle cx="12" cy="12" r="10"/><path d="m15 9-6 6"/><path d="m9 9 6 6"/>"##
            }
            LucideIcon::Trash2 => {
                r##"<path d="M10 11v6"/><path d="M14 11v6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"##
            }
            LucideIcon::House => {
                r##"<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"##
            }
            LucideIcon::BookOpen => {
                r##"<path d="M12 7v14"/><path d="M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z"/>"##
            }
            LucideIcon::ArrowRight => r##"<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>"##,
            LucideIcon::LogOut => {
                r##"<path d="m16 17 5-5-5-5"/><path d="M21 12H9"/><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/>"##
            }
            LucideIcon::ExternalLink => {
                r##"<path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>"##
            }
            LucideIcon::RefreshCw => {
                r##"<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>"##
            }
            LucideIcon::Pencil => {
                r##"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>"##
            }
            LucideIcon::Filter => {
                r##"<path d="M3 4h18l-7 8.462V19a2 2 0 0 1-1.015 1.747l-2 1.2A2 2 0 0 1 8 19.2v-6.738Z"/>"##
            }
        }
    }

    /// The lucide kebab name, for a data-lucide attribute or a test selector.
    pub fn lucide_name(self) -> &'static str {
        match self {
            LucideIcon::Plus => "plus",
            LucideIcon::SquarePen => "square-pen",
            LucideIcon::Search => "search",
            LucideIcon::RotateCcw => "rotate-ccw",
            LucideIcon::Check => "check",
            LucideIcon::ChevronsDown => "chevrons-down",
            LucideIcon::LoaderCircle => "loader-circle",
            LucideIcon::Save => "save",
            LucideIcon::Copy => "copy",
            LucideIcon::X => "x",
            LucideIcon::CircleCheckBig => "circle-check-big",
            LucideIcon::CircleX => "circle-x",
            LucideIcon::Trash2 => "trash2",
            LucideIcon::House => "house",
            LucideIcon::BookOpen => "book-open",
            LucideIcon::ArrowRight => "arrow-right",
            LucideIcon::LogOut => "log-out",
            LucideIcon::ExternalLink => "external-link",
            LucideIcon::RefreshCw => "refresh-cw",
            LucideIcon::Pencil => "pencil",
            LucideIcon::Filter => "filter",
        }
    }
}

/// An inline lucide glyph: svg.lucide with the Dioxus Icon's stroke attributes
/// (stroke-width 2, round caps and joins) and the given size in px.
pub fn lucide(icon: LucideIcon, size: u32, class: &str) -> VNode {
    let class = if class.is_empty() {
        "lucide lucide-inline".to_string()
    } else {
        format!("lucide {class}")
    };
    let size = size.to_string();
    let name = icon.lucide_name();
    let inner = icon.inner();
    rsx! {
        svg {
            class: class,
            "data-lucide": name,
            xmlns: "http://www.w3.org/2000/svg",
            width: size.as_str(),
            height: size.as_str(),
            viewBox: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            "stroke-width": "2",
            "stroke-linecap": "round",
            "stroke-linejoin": "round",
            dangerous_inner_html: inner,
        }
    }
}
