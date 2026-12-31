use std::borrow::Cow;

use gpui::{
    App, AppContext, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions, actions,
    point, px, size,
};
#[cfg(target_os = "macos")]
use gpui::{Menu, MenuItem};
use vityo_editor::{
    EditorBackspace, EditorCopy, EditorCut, EditorDelete, EditorDown, EditorEnd, EditorEnter,
    EditorHome, EditorLeft, EditorPaste, EditorRedo, EditorRight, EditorSave, EditorSelectAll,
    EditorTabKey, EditorUndo, EditorUp,
};
use vityo_theme::VityoTheme;
use vityo_ui::{
    InputBackspace, InputCopy, InputCut, InputDelete, InputEnd, InputEnter, InputHome, InputLeft,
    InputPaste, InputRight, InputSelectAll, SelectLeft, SelectRight, VityoAssets,
};
#[cfg(target_os = "macos")]
use vityo_workbench::OpenWorkspace;
use vityo_workbench::{
    CloseOverlay, QuickOpen, ShowCode, ShowFlow, ToggleExplorer, ToggleSettings, ToggleTheme,
    Workbench,
};

static PLEX_MONO_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/plex/IBMPlexMono-Regular.ttf");
static PLEX_MONO_MEDIUM: &[u8] =
    include_bytes!("../../../assets/fonts/plex/IBMPlexMono-Medium.ttf");
static PLEX_MONO_SEMIBOLD: &[u8] =
    include_bytes!("../../../assets/fonts/plex/IBMPlexMono-SemiBold.ttf");
static PLEX_SANS_SEMIBOLD: &[u8] =
    include_bytes!("../../../assets/fonts/plex/IBMPlexSansCondensed-SemiBold.ttf");
static PLEX_SANS_BOLD: &[u8] =
    include_bytes!("../../../assets/fonts/plex/IBMPlexSansCondensed-Bold.ttf");

actions!(vityo, [Quit]);

struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!(
                "[{}] {}: {}",
                record.level(),
                record.target(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

static STDERR_LOGGER: StderrLogger = StderrLogger;

fn main() {
    if log::set_logger(&STDERR_LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }

    gpui_platform::application()
        .with_assets(VityoAssets)
        .run(|cx: &mut App| {
            cx.text_system()
                .add_fonts(vec![
                    Cow::Borrowed(PLEX_MONO_REGULAR),
                    Cow::Borrowed(PLEX_MONO_MEDIUM),
                    Cow::Borrowed(PLEX_MONO_SEMIBOLD),
                    Cow::Borrowed(PLEX_SANS_SEMIBOLD),
                    Cow::Borrowed(PLEX_SANS_BOLD),
                ])
                .expect("embedded IBM Plex fonts must register");

            cx.set_global(VityoTheme::dark());
            cx.on_action(|_: &Quit, cx| cx.quit());

            macro_rules! bind_keys {
                ($modifier:literal) => {
                    cx.bind_keys([
                        KeyBinding::new(concat!($modifier, "-q"), Quit, None),
                        KeyBinding::new(concat!($modifier, "-k"), QuickOpen, None),
                        KeyBinding::new(concat!($modifier, "-s"), EditorSave, None),
                        KeyBinding::new(concat!($modifier, "-b"), ToggleExplorer, None),
                        KeyBinding::new(concat!($modifier, "-,"), ToggleSettings, None),
                        KeyBinding::new(concat!($modifier, "-1"), ShowFlow, None),
                        KeyBinding::new(concat!($modifier, "-3"), ShowCode, None),
                        KeyBinding::new(concat!($modifier, "-shift-t"), ToggleTheme, None),
                        KeyBinding::new("escape", CloseOverlay, None),
                        KeyBinding::new("backspace", EditorBackspace, None),
                        KeyBinding::new("delete", EditorDelete, None),
                        KeyBinding::new("left", EditorLeft, None),
                        KeyBinding::new("right", EditorRight, None),
                        KeyBinding::new("up", EditorUp, None),
                        KeyBinding::new("down", EditorDown, None),
                        KeyBinding::new("home", EditorHome, None),
                        KeyBinding::new("end", EditorEnd, None),
                        KeyBinding::new("enter", EditorEnter, None),
                        KeyBinding::new("tab", EditorTabKey, None),
                        KeyBinding::new(concat!($modifier, "-a"), EditorSelectAll, None),
                        KeyBinding::new(concat!($modifier, "-c"), EditorCopy, None),
                        KeyBinding::new(concat!($modifier, "-x"), EditorCut, None),
                        KeyBinding::new(concat!($modifier, "-v"), EditorPaste, None),
                        KeyBinding::new(concat!($modifier, "-z"), EditorUndo, None),
                        KeyBinding::new(concat!($modifier, "-shift-z"), EditorRedo, None),
                        KeyBinding::new("shift-left", SelectLeft, None),
                        KeyBinding::new("shift-right", SelectRight, None),
                        KeyBinding::new("backspace", InputBackspace, Some("TextInput")),
                        KeyBinding::new("delete", InputDelete, Some("TextInput")),
                        KeyBinding::new("left", InputLeft, Some("TextInput")),
                        KeyBinding::new("right", InputRight, Some("TextInput")),
                        KeyBinding::new("home", InputHome, Some("TextInput")),
                        KeyBinding::new("end", InputEnd, Some("TextInput")),
                        KeyBinding::new("enter", InputEnter, Some("TextInput")),
                        KeyBinding::new(
                            concat!($modifier, "-a"),
                            InputSelectAll,
                            Some("TextInput"),
                        ),
                        KeyBinding::new(concat!($modifier, "-c"), InputCopy, Some("TextInput")),
                        KeyBinding::new(concat!($modifier, "-x"), InputCut, Some("TextInput")),
                        KeyBinding::new(concat!($modifier, "-v"), InputPaste, Some("TextInput")),
                    ]);
                };
            }
            #[cfg(target_os = "macos")]
            bind_keys!("cmd");
            #[cfg(not(target_os = "macos"))]
            bind_keys!("ctrl");

            #[cfg(target_os = "macos")]
            cx.set_menus([
                Menu::new("Vityo").items([MenuItem::action("Quit Vityo", Quit)]),
                Menu::new("File").items([
                    MenuItem::action("Open Workspace…", OpenWorkspace),
                    MenuItem::action("Save", EditorSave),
                ]),
                Menu::new("Edit").items([
                    MenuItem::action("Undo", EditorUndo),
                    MenuItem::action("Redo", EditorRedo),
                    MenuItem::separator(),
                    MenuItem::action("Cut", EditorCut),
                    MenuItem::action("Copy", EditorCopy),
                    MenuItem::action("Paste", EditorPaste),
                    MenuItem::action("Select All", EditorSelectAll),
                ]),
                Menu::new("View").items([
                    MenuItem::action("Flow", ShowFlow),
                    MenuItem::action("Code", ShowCode),
                    MenuItem::separator(),
                    MenuItem::action("Toggle Explorer", ToggleExplorer),
                    MenuItem::action("Toggle Settings", ToggleSettings),
                    MenuItem::action("Toggle Theme", ToggleTheme),
                ]),
            ]);

            cx.open_window(
                WindowOptions {
                    titlebar: Some(TitlebarOptions {
                        title: Some("Vityo".into()),
                        appears_transparent: true,
                        traffic_light_position: Some(point(px(12.0), px(12.0))),
                    }),
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(1360.0), px(860.0)),
                        cx,
                    ))),
                    window_min_size: Some(size(px(900.0), px(600.0))),
                    ..Default::default()
                },
                |_, cx| cx.new(Workbench::new),
            )
            .expect("main window must open");
            cx.activate(true);
        });
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use gpui::{PlatformTextSystem as _, RenderGlyphParams, font, px};

    fn assert_visible_glyph(text_system: &dyn gpui::PlatformTextSystem, family: &str, ch: char) {
        let font_id = text_system
            .font_id(&font(family))
            .unwrap_or_else(|error| panic!("font_id {family}: {error}"));
        let glyph_id = text_system
            .glyph_for_char(font_id, ch)
            .unwrap_or_else(|| panic!("glyph {ch:?} missing in {family}"));
        let params = RenderGlyphParams {
            font_id,
            glyph_id,
            font_size: px(24.0),
            subpixel_variant: gpui::Point { x: 0, y: 0 },
            scale_factor: 2.0,
            is_emoji: false,
            subpixel_rendering: false,
            dilation: 0,
        };
        let bounds = text_system
            .glyph_raster_bounds(&params)
            .unwrap_or_else(|error| panic!("bounds {family}: {error}"));
        let (size, bytes) = text_system
            .rasterize_glyph(&params, bounds)
            .unwrap_or_else(|error| panic!("rasterize {family}: {error}"));
        let ink = bytes.iter().filter(|byte| **byte != 0).count();
        assert!(
            ink > 0,
            "{family} glyph {ch:?} rasterized to zero ink: size={size:?} len={}",
            bytes.len()
        );
    }

    #[test]
    fn metal_monochrome_glyph_pipeline_renders_visible_pixels() {
        use gpui::{
            AtlasKey, ContentMask, DevicePixels, FontRun, IsZero, MonochromeSprite,
            PlatformHeadlessRenderer as _, ScaledPixels, Scene, SpriteAnimationId,
            TransformationMatrix, bounds, point, rgb, size,
        };

        let text_system = std::sync::Arc::new(gpui_apple::AppleTextSystem::new());
        text_system
            .add_fonts(vec![Cow::Borrowed(PLEX_MONO_REGULAR)])
            .expect("embedded IBM Plex Mono must register");
        let mono_font = text_system.font_id(&font("IBM Plex Mono")).unwrap();
        let cjk_font = text_system.font_id(&font(".AppleSystemUIFont")).unwrap();
        assert_ne!(mono_font, cjk_font);

        let mut renderer = gpui_apple::metal_renderer::MetalHeadlessRenderer::new().unwrap();
        let mut scene = Scene::default();
        let content_mask = ContentMask {
            bounds: bounds(
                point(ScaledPixels(0.0), ScaledPixels(0.0)),
                size(ScaledPixels(560.0), ScaledPixels(100.0)),
            ),
        };
        let text: Vec<(char, gpui::FontId)> = "VITYO FLOW "
            .chars()
            .map(|ch| (ch, mono_font))
            .chain("工作区 发送".chars().map(|ch| (ch, cjk_font)))
            .collect();
        for (index, (ch, font_id)) in text.into_iter().enumerate() {
            let source = ch.to_string();
            let layout = text_system.layout_line(
                &source,
                px(32.0),
                &[FontRun {
                    len: source.len(),
                    font_id,
                }],
            );
            let shaped_run = &layout.runs[0];
            let glyph = &shaped_run.glyphs[0];
            let params = RenderGlyphParams {
                font_id: shaped_run.font_id,
                glyph_id: glyph.id,
                font_size: px(32.0),
                subpixel_variant: gpui::Point { x: 0, y: 0 },
                scale_factor: 1.0,
                is_emoji: false,
                subpixel_rendering: false,
                dilation: 0,
            };
            let raster_bounds = text_system.glyph_raster_bounds(&params).unwrap();
            let (raster_size, bytes) = text_system.rasterize_glyph(&params, raster_bounds).unwrap();
            assert!(
                ch == ' ' || bytes.iter().any(|byte| *byte != 0),
                "glyph {ch:?} rasterized to zero ink"
            );
            if ch == ' ' || raster_bounds.is_zero() {
                continue;
            }
            let tile = renderer
                .sprite_atlas()
                .get_or_insert_with(AtlasKey::Glyph(params.clone()), &mut || {
                    Ok(Some((raster_size, Cow::Owned(bytes.clone()))))
                })
                .unwrap()
                .unwrap();
            let x = 12.0 + index as f32 * 30.0;
            let y = 52.0;
            let origin = point(
                ScaledPixels(x + raster_bounds.origin.x.0 as f32),
                ScaledPixels(y + raster_bounds.origin.y.0 as f32),
            );
            scene.insert_primitive(MonochromeSprite {
                order: 0,
                animation: SpriteAnimationId::NONE,
                tile,
                bounds: bounds(
                    origin,
                    tile.bounds.size.map(|device| ScaledPixels(device.0 as f32)),
                ),
                content_mask,
                color: rgb(0xffffff).into(),
                transformation: TransformationMatrix::unit(),
            });
        }
        let image = renderer
            .render_scene_to_image(&scene, size(DevicePixels(560), DevicePixels(100)))
            .unwrap();
        image.save("/tmp/vityo-metal-text-proof.png").unwrap();
        let bright = image
            .pixels()
            .filter(|pixel| pixel.0[0] > 16 || pixel.0[1] > 16 || pixel.0[2] > 16)
            .count();
        assert!(
            bright > 200,
            "Latin+CJK Metal monochrome sprites produced too few bright pixels ({bright}); proof=/tmp/vityo-metal-text-proof.png"
        );
    }

    #[test]
    fn embedded_fonts_rasterize_nonzero_alpha() {
        let text_system = std::sync::Arc::new(gpui_apple::AppleTextSystem::new());
        text_system
            .add_fonts(vec![
                Cow::Borrowed(PLEX_MONO_REGULAR),
                Cow::Borrowed(PLEX_MONO_MEDIUM),
                Cow::Borrowed(PLEX_MONO_SEMIBOLD),
                Cow::Borrowed(PLEX_SANS_SEMIBOLD),
                Cow::Borrowed(PLEX_SANS_BOLD),
            ])
            .expect("embedded IBM Plex fonts must register");
        assert_visible_glyph(text_system.as_ref(), "IBM Plex Mono", 'V');
        assert_visible_glyph(text_system.as_ref(), "IBM Plex Sans Condensed", 'V');
        assert_visible_glyph(text_system.as_ref(), ".AppleSystemUIFont", 'V');
    }
}
