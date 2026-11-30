mod input;

use gpui::{
    App, AssetSource, ClickEvent, ElementId, FontWeight, Hsla, IntoElement, RenderOnce,
    SharedString, Window, div, prelude::*, px, relative, svg, transparent_black,
};
use vityo_theme::{FONT_MONO, FONT_SANS, RADIUS_MD, RADIUS_SM, RADIUS_XS, VityoTheme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconName {
    Graph,
    Code,
    Folders,
    Sun,
    Moon,
    GearSix,
    MagnifyingGlass,
    Sparkle,
    X,
    Minus,
    Plus,
    CornersOut,
    Play,
    Pause,
    Stop,
    ArrowUp,
    Lightning,
    CaretRight,
    CaretDown,
    Folder,
    FileCode,
    Check,
}

impl IconName {
    pub fn path(self) -> &'static str {
        match self {
            Self::Graph => "icons/phosphor/graph.svg",
            Self::Code => "icons/phosphor/code.svg",
            Self::Folders => "icons/phosphor/folders.svg",
            Self::Sun => "icons/phosphor/sun.svg",
            Self::Moon => "icons/phosphor/moon.svg",
            Self::GearSix => "icons/phosphor/gear-six.svg",
            Self::MagnifyingGlass => "icons/phosphor/magnifying-glass.svg",
            Self::Sparkle => "icons/phosphor/sparkle.svg",
            Self::X => "icons/phosphor/x.svg",
            Self::Minus => "icons/phosphor/minus.svg",
            Self::Plus => "icons/phosphor/plus.svg",
            Self::CornersOut => "icons/phosphor/corners-out.svg",
            Self::Play => "icons/phosphor/play.svg",
            Self::Pause => "icons/phosphor/pause.svg",
            Self::Stop => "icons/phosphor/stop.svg",
            Self::ArrowUp => "icons/phosphor/arrow-up.svg",
            Self::Lightning => "icons/phosphor/lightning.svg",
            Self::CaretRight => "icons/phosphor/caret-right.svg",
            Self::CaretDown => "icons/phosphor/caret-down.svg",
            Self::Folder => "icons/phosphor/folder.svg",
            Self::FileCode => "icons/phosphor/file-code.svg",
            Self::Check => "icons/phosphor/check.svg",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Graph,
            Self::Code,
            Self::Folders,
            Self::Sun,
            Self::Moon,
            Self::GearSix,
            Self::MagnifyingGlass,
            Self::Sparkle,
            Self::X,
            Self::Minus,
            Self::Plus,
            Self::CornersOut,
            Self::Play,
            Self::Pause,
            Self::Stop,
            Self::ArrowUp,
            Self::Lightning,
            Self::CaretRight,
            Self::CaretDown,
            Self::Folder,
            Self::FileCode,
            Self::Check,
        ]
    }
}

#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    size: f32,
    color: Hsla,
}

impl Icon {
    pub fn new(name: IconName) -> Self {
        Self {
            name,
            size: 16.0,
            color: gpui::white(),
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: impl Into<Hsla>) -> Self {
        self.color = color.into();
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        svg()
            .path(self.name.path())
            .size(px(self.size))
            .text_color(self.color)
    }
}

pub struct VityoAssets;

impl AssetSource for VityoAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            "icons/phosphor/graph.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/graph.svg"))
            }
            "icons/phosphor/code.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/code.svg"))
            }
            "icons/phosphor/folders.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/folders.svg"))
            }
            "icons/phosphor/sun.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/sun.svg"))
            }
            "icons/phosphor/moon.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/moon.svg"))
            }
            "icons/phosphor/gear-six.svg" => Some(include_bytes!(
                "../../../assets/icons/phosphor/gear-six.svg"
            )),
            "icons/phosphor/magnifying-glass.svg" => Some(include_bytes!(
                "../../../assets/icons/phosphor/magnifying-glass.svg"
            )),
            "icons/phosphor/sparkle.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/sparkle.svg"))
            }
            "icons/phosphor/x.svg" => Some(include_bytes!("../../../assets/icons/phosphor/x.svg")),
            "icons/phosphor/minus.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/minus.svg"))
            }
            "icons/phosphor/plus.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/plus.svg"))
            }
            "icons/phosphor/corners-out.svg" => Some(include_bytes!(
                "../../../assets/icons/phosphor/corners-out.svg"
            )),
            "icons/phosphor/play.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/play.svg"))
            }
            "icons/phosphor/pause.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/pause.svg"))
            }
            "icons/phosphor/stop.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/stop.svg"))
            }
            "icons/phosphor/arrow-up.svg" => Some(include_bytes!(
                "../../../assets/icons/phosphor/arrow-up.svg"
            )),
            "icons/phosphor/lightning.svg" => Some(include_bytes!(
                "../../../assets/icons/phosphor/lightning.svg"
            )),
            "icons/phosphor/caret-right.svg" => Some(include_bytes!(
                "../../../assets/icons/phosphor/caret-right.svg"
            )),
            "icons/phosphor/caret-down.svg" => Some(include_bytes!(
                "../../../assets/icons/phosphor/caret-down.svg"
            )),
            "icons/phosphor/folder.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/folder.svg"))
            }
            "icons/phosphor/file-code.svg" => Some(include_bytes!(
                "../../../assets/icons/phosphor/file-code.svg"
            )),
            "icons/phosphor/check.svg" => {
                Some(include_bytes!("../../../assets/icons/phosphor/check.svg"))
            }
            _ => None,
        };
        Ok(bytes.map(std::borrow::Cow::Borrowed))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(IconName::all()
            .iter()
            .map(|icon| icon.path())
            .filter(|icon_path| icon_path.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    variant: ButtonVariant,
    icon: Option<IconName>,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            variant: ButtonVariant::Secondary,
            icon: None,
            disabled: false,
            on_click: None,
        }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(on_click));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette();
        let (background, foreground, border): (Hsla, Hsla, Hsla) = match self.variant {
            ButtonVariant::Primary => (
                palette.accent.into(),
                palette.accent_ink.into(),
                palette.accent_hi.into(),
            ),
            ButtonVariant::Secondary => (
                palette.panel_hi.into(),
                palette.bone.into(),
                palette.seam_hi.into(),
            ),
            ButtonVariant::Ghost => (
                transparent_black(),
                palette.silk_hi.into(),
                transparent_black(),
            ),
            ButtonVariant::Danger => (palette.red.into(), gpui::white(), palette.red_bright.into()),
        };

        let mut element = div()
            .id(self.id)
            .flex()
            .items_center()
            .justify_center()
            .h(px(30.0))
            .px(px(12.0))
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(border)
            .bg(background)
            .font_family(FONT_MONO)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(11.0))
            .text_color(foreground)
            .whitespace_nowrap();

        if let Some(icon) = self.icon {
            element = element
                .gap(px(6.0))
                .child(Icon::new(icon).size(12.0).color(foreground));
        }
        if !self.label.is_empty() {
            element = element.child(self.label);
        }

        if self.disabled {
            element = element.opacity(0.38);
        } else {
            element = element.cursor_pointer().hover(|style| style.opacity(0.86));
            if let Some(on_click) = self.on_click {
                element = element.on_click(move |event, window, cx| on_click(event, window, cx));
            }
        }
        element
    }
}

pub struct EffortClick {
    pub effort: String,
}

type EffortClickHandler = std::sync::Arc<dyn Fn(&EffortClick, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct EffortSlider {
    id: ElementId,
    efforts: Vec<SharedString>,
    selected: Option<SharedString>,
    fast_on: bool,
    fast_enabled: bool,
    on_effort: Option<EffortClickHandler>,
    on_fast: Option<ClickHandler>,
}

impl EffortSlider {
    pub fn new(
        id: impl Into<ElementId>,
        efforts: impl IntoIterator<Item = impl Into<SharedString>>,
        selected: Option<impl Into<SharedString>>,
    ) -> Self {
        Self {
            id: id.into(),
            efforts: efforts.into_iter().map(Into::into).collect(),
            selected: selected.map(Into::into),
            fast_on: false,
            fast_enabled: false,
            on_effort: None,
            on_fast: None,
        }
    }

    pub fn fast(mut self, enabled: bool, on: bool) -> Self {
        self.fast_enabled = enabled;
        self.fast_on = on;
        self
    }

    pub fn on_effort(
        mut self,
        on_effort: impl Fn(&EffortClick, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_effort = Some(std::sync::Arc::new(on_effort));
        self
    }

    pub fn on_fast(
        mut self,
        on_fast: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_fast = Some(Box::new(on_fast));
        self
    }
}

impl RenderOnce for EffortSlider {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette();
        let count = self.efforts.len();
        let selected_index = self
            .selected
            .as_ref()
            .and_then(|selected| self.efforts.iter().position(|effort| effort == selected));
        let active_label = self.selected.clone().unwrap_or_else(|| "默认".into());
        let fill_fraction = match (selected_index, count) {
            (Some(index), count) if count > 1 => index as f32 / (count - 1) as f32,
            (Some(_), 1) => 1.0,
            _ => 0.0,
        };
        let on_effort = self.on_effort;
        let stops: Vec<_> = self
            .efforts
            .into_iter()
            .enumerate()
            .map(|(index, effort)| {
                let active = selected_index == Some(index);
                let passed = selected_index.is_some_and(|selected| index <= selected);
                let effort_value = effort.to_string();
                let click_handler = on_effort.clone();
                let label: SharedString = match effort.as_ref() {
                    "Medium" => "Med".into(),
                    other => other.into(),
                };
                div()
                    .id(("effort-stop", index))
                    .w(px(42.0))
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .cursor_pointer()
                    .child(
                        div()
                            .h(px(14.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .w(px(if active { 12.0 } else { 9.0 }))
                                    .h(px(if active { 12.0 } else { 9.0 }))
                                    .rounded_full()
                                    .when(active, |el| el.border_2())
                                    .when(!active, |el| el.border_1())
                                    .border_color(if active || passed {
                                        palette.accent
                                    } else {
                                        palette.border_strong
                                    })
                                    .bg(if active {
                                        palette.accent_ink
                                    } else if passed {
                                        palette.accent
                                    } else {
                                        palette.surface_card
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .pt(px(3.0))
                            .font_family(FONT_MONO)
                            .text_size(px(7.0))
                            .text_color(if active {
                                palette.text_primary
                            } else {
                                palette.text_muted
                            })
                            .child(label),
                    )
                    .on_click(move |_, window, cx| {
                        if let Some(on_effort) = &click_handler {
                            on_effort(
                                &EffortClick {
                                    effort: effort_value.clone(),
                                },
                                window,
                                cx,
                            );
                        }
                    })
                    .into_any_element()
            })
            .collect();
        let fast_color = if self.fast_enabled {
            if self.fast_on {
                palette.accent
            } else {
                palette.text_secondary
            }
        } else {
            palette.text_muted
        };
        let mut fast_pill = div()
            .id("effort-fast-toggle")
            .h(px(22.0))
            .px(px(7.0))
            .rounded_full()
            .border_1()
            .border_color(if self.fast_on {
                palette.accent
            } else {
                palette.border
            })
            .bg(if self.fast_on {
                palette.accent_soft.opacity(0.18)
            } else {
                palette.surface_elevated
            })
            .flex()
            .items_center()
            .gap(px(3.0))
            .child(Icon::new(IconName::Lightning).size(11.0).color(fast_color))
            .child(
                div()
                    .font_family(FONT_SANS)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(9.0))
                    .text_color(fast_color)
                    .child("Fast"),
            );
        if !self.fast_enabled {
            fast_pill = fast_pill.opacity(0.48);
        } else {
            fast_pill = fast_pill.cursor_pointer().hover(|el| el.bg(palette.hover));
            if let Some(on_fast) = self.on_fast {
                fast_pill = fast_pill.on_click(move |event, window, cx| {
                    on_fast(event, window, cx);
                });
            }
        }

        div()
            .id(self.id)
            .flex()
            .flex_col()
            .gap(px(5.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .font_family(FONT_SANS)
                            .text_size(px(10.0))
                            .text_color(palette.text_secondary)
                            .child("思考强度"),
                    )
                    .child(
                        div()
                            .pl(px(7.0))
                            .font_family(FONT_SANS)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.0))
                            .text_color(palette.text_primary)
                            .child(active_label),
                    )
                    .child(div().flex_1())
                    .child(fast_pill),
            )
            .child(
                div()
                    .relative()
                    .h(px(30.0))
                    .child(
                        div()
                            .absolute()
                            .left(px(21.0))
                            .right(px(21.0))
                            .top(px(5.0))
                            .h(px(4.0))
                            .rounded_full()
                            .bg(palette.border_strong)
                            .overflow_hidden()
                            .child(div().h_full().w(relative(fill_fraction)).bg(palette.accent)),
                    )
                    .child(
                        div()
                            .w_full()
                            .h_full()
                            .flex()
                            .justify_between()
                            .children(stops),
                    ),
            )
    }
}

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    glyph: SharedString,
    active: bool,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, glyph: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            glyph: glyph.into(),
            active: false,
            disabled: false,
            on_click: None,
        }
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(on_click));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette();
        let glyph_color = if self.active {
            palette.bone
        } else {
            palette.silk
        };
        let indicator_color = if self.active {
            palette.accent
        } else {
            palette.led_off
        };

        let mut element = div()
            .id(self.id)
            .flex()
            .flex_col()
            .w(px(38.0))
            .h(px(42.0))
            .rounded(px(RADIUS_SM))
            .bg(if self.active {
                palette.panel_hi
            } else {
                palette.panel
            })
            .border_1()
            .border_color(palette.seam_hi)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(14.0))
                    .text_color(glyph_color)
                    .child(self.glyph),
            )
            .child(div().h(px(3.0)).w_full().bg(indicator_color));

        if self.disabled {
            element = element.opacity(0.38);
        } else {
            element = element
                .cursor_pointer()
                .hover(|style| style.bg(palette.panel_hi));
            if let Some(on_click) = self.on_click {
                element = element.on_click(move |event, window, cx| on_click(event, window, cx));
            }
        }
        element
    }
}

#[derive(IntoElement)]
pub struct StatusBadge {
    label: SharedString,
    color: gpui::Rgba,
}

impl StatusBadge {
    pub fn new(label: impl Into<SharedString>, color: gpui::Rgba) -> Self {
        Self {
            label: label.into(),
            color,
        }
    }

    pub fn live(cx: &App) -> Self {
        let palette = cx.global::<VityoTheme>().palette();
        Self::new("LIVE", palette.green)
    }

    pub fn demo(cx: &App) -> Self {
        let palette = cx.global::<VityoTheme>().palette();
        Self::new("DEMO", palette.led_off)
    }

    pub fn connecting(cx: &App) -> Self {
        let palette = cx.global::<VityoTheme>().palette();
        Self::new("CONNECTING", palette.warn)
    }

    pub fn failed(cx: &App) -> Self {
        let palette = cx.global::<VityoTheme>().palette();
        Self::new("FAILED", palette.red)
    }
}

impl RenderOnce for StatusBadge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette();
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(22.0))
            .px(px(8.0))
            .rounded_full()
            .border_1()
            .border_color(palette.seam_hi)
            .bg(palette.well)
            .child(div().size(px(6.0)).rounded_full().bg(self.color))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.0))
                    .text_color(palette.silk_hi)
                    .child(self.label),
            )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DividerOrientation {
    Horizontal,
    Vertical,
}

#[derive(IntoElement)]
pub struct Divider {
    orientation: DividerOrientation,
}

impl Divider {
    pub fn horizontal() -> Self {
        Self {
            orientation: DividerOrientation::Horizontal,
        }
    }

    pub fn vertical() -> Self {
        Self {
            orientation: DividerOrientation::Vertical,
        }
    }
}

impl RenderOnce for Divider {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette();
        let element = div().bg(palette.seam_hi).flex_none();
        match self.orientation {
            DividerOrientation::Horizontal => element.h(px(1.0)).w_full(),
            DividerOrientation::Vertical => element.w(px(1.0)).h_full(),
        }
    }
}

#[derive(IntoElement)]
pub struct SectionHeader {
    label: SharedString,
}

impl SectionHeader {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
        }
    }
}

impl RenderOnce for SectionHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette();
        div()
            .flex()
            .items_center()
            .h(px(24.0))
            .font_family(FONT_SANS)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(11.0))
            .text_color(palette.silk)
            .whitespace_nowrap()
            .child(self.label)
    }
}

type ToggleHandler = Box<dyn Fn(bool, &ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    on: bool,
    disabled: bool,
    on_toggle: Option<ToggleHandler>,
}

impl Toggle {
    pub fn new(id: impl Into<ElementId>, on: bool) -> Self {
        Self {
            id: id.into(),
            on,
            disabled: false,
            on_toggle: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_toggle(
        mut self,
        on_toggle: impl Fn(bool, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Box::new(on_toggle));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette();
        let on = self.on;
        let track = if on { palette.accent } else { palette.led_off };
        let knob = if on { palette.bone } else { palette.silk };
        let mut element = div()
            .id(self.id)
            .flex()
            .items_center()
            .w(px(34.0))
            .h(px(18.0))
            .px(px(2.0))
            .rounded_full()
            .bg(track)
            .border_1()
            .border_color(palette.seam_hi)
            .when(!on, |element| element.justify_start())
            .when(on, |element| element.justify_end())
            .child(div().size(px(12.0)).rounded_full().bg(knob));

        if self.disabled {
            element = element.opacity(0.38);
        } else {
            element = element.cursor_pointer();
            if let Some(on_toggle) = self.on_toggle {
                element = element.on_click(move |event, window, cx| {
                    on_toggle(!on, event, window, cx);
                });
            }
        }
        element
    }
}

pub use input::{
    Backspace as InputBackspace, Copy as InputCopy, Cut as InputCut, Delete as InputDelete,
    End as InputEnd, Enter as InputEnter, Home as InputHome, Left as InputLeft,
    Paste as InputPaste, Right as InputRight, SelectAll as InputSelectAll, SelectLeft, SelectRight,
};
pub use input::{TextInput, TextInputEvent};

type SelectCallback = Box<dyn Fn(&usize, &mut Window, &mut App) + 'static>;
type DragCallback = Box<dyn Fn(&f32, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct SegmentedControl {
    id: ElementId,
    options: Vec<SharedString>,
    selected: usize,
    on_select: Option<SelectCallback>,
}

impl SegmentedControl {
    pub fn new(
        id: impl Into<ElementId>,
        options: impl IntoIterator<Item = impl Into<SharedString>>,
        selected: usize,
    ) -> Self {
        Self {
            id: id.into(),
            options: options.into_iter().map(Into::into).collect(),
            selected,
            on_select: None,
        }
    }
    pub fn on_select(mut self, f: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Box::new(f));
        self
    }
}

impl RenderOnce for SegmentedControl {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette();
        let on_select = self.on_select.map(std::sync::Arc::new);
        div()
            .id(self.id)
            .flex()
            .h(px(28.0))
            .rounded(px(RADIUS_XS))
            .border_1()
            .border_color(palette.seam_hi)
            .bg(palette.recess)
            .overflow_hidden()
            .children(
                self.options
                    .into_iter()
                    .enumerate()
                    .map(move |(index, label)| {
                        let active = index == self.selected;
                        let on_select = on_select.clone();
                        div()
                            .id(("segment", index))
                            .flex()
                            .items_center()
                            .justify_center()
                            .px(px(10.0))
                            .h_full()
                            .bg(if active {
                                palette.panel_hi
                            } else {
                                palette.recess
                            })
                            .text_color(if active { palette.bone } else { palette.silk })
                            .font_family(FONT_MONO)
                            .text_size(px(10.0))
                            .cursor_pointer()
                            .child(label)
                            .on_click(move |_, window, cx| {
                                if let Some(on_select) = &on_select {
                                    on_select(&index, window, cx)
                                }
                            })
                    }),
            )
    }
}

#[derive(IntoElement)]
pub struct SplitHandle {
    id: ElementId,
    vertical: bool,
    on_drag: Option<DragCallback>,
}

impl SplitHandle {
    pub fn vertical(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            vertical: true,
            on_drag: None,
        }
    }
    pub fn horizontal(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            vertical: false,
            on_drag: None,
        }
    }
    pub fn on_drag(mut self, f: impl Fn(&f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_drag = Some(Box::new(f));
        self
    }
}

impl RenderOnce for SplitHandle {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.global::<VityoTheme>().palette();
        let on_drag = self.on_drag.map(std::sync::Arc::new);
        let last = std::rc::Rc::new(std::cell::Cell::new(None::<f32>));
        let base = div()
            .id(self.id)
            .flex_none()
            .bg(palette.seam_hi)
            .hover(|s| s.bg(palette.hot_wire))
            .cursor_grab();
        let base = if self.vertical {
            base.w(px(7.0)).h_full()
        } else {
            base.h(px(7.0)).w_full()
        };
        base.on_mouse_move(move |event, window, cx| {
            if event.dragging() {
                let pos = if self.vertical {
                    event.position.x
                } else {
                    event.position.y
                };
                let value: f32 = pos.into();
                if let Some(previous) = last.replace(Some(value))
                    && let Some(on_drag) = &on_drag
                {
                    on_drag(&(value - previous), window, cx)
                }
            } else {
                last.set(None);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_registered_phosphor_icons_load_as_valid_svg_bytes() {
        let assets = VityoAssets;
        for icon in IconName::all() {
            let bytes = assets
                .load(icon.path())
                .unwrap()
                .unwrap_or_else(|| panic!("missing embedded asset {}", icon.path()));
            assert!(!bytes.is_empty(), "{} is empty", icon.path());
            let text = std::str::from_utf8(&bytes)
                .unwrap_or_else(|error| panic!("{} is not UTF-8: {error}", icon.path()));
            assert!(text.starts_with("<svg"), "{} is not an SVG", icon.path());
            assert!(text.contains("viewBox=\"0 0 256 256\""));
            assert!(text.contains("fill=\"currentColor\""));
        }
    }
}
