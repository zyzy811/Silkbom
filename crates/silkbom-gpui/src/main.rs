mod app;
mod theme;

use app::SilkbomApp;
use ely_gpui_component::Assets;
use gpui_kit::{App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};

fn main() {
    gpui_kit::application()
        .with_assets(Assets::before(gpui_kit::assets::Assets))
        .run(|cx: &mut App| {
            gpui_kit::init(cx);
            ely_gpui_component::init(cx).expect("Ely failed to start");

            let restore = Bounds::centered(None, size(px(1180.0), px(760.0)), cx);
            let bounds = WindowBounds::Maximized(restore);
            let options = WindowOptions {
                window_bounds: Some(bounds),
                titlebar: Some(TitlebarOptions {
                    title: Some("Silkbom".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| SilkbomApp::new(window, cx))
            })
            .expect("window failed to open");
        });
}
