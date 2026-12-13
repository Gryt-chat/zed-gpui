// Added by Gryt-chat. Run on the process main thread so Windows performs the final
// thread-local cleanup during process shutdown, after the last assertion.
#[cfg(target_os = "windows")]
fn main() -> anyhow::Result<()> {
    use anyhow::{Context as _, ensure};
    use gpui::{Platform, RenderGlyphParams, WindowingRequest, font, point, px};
    use gpui_windows::WindowsPlatform;
    use std::rc::Rc;

    let platform = Rc::new(WindowsPlatform::new(false)?);
    platform.set_initial_windowing(WindowingRequest::Headless);
    let ui = platform.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    platform.run(Box::new(move || {
        let render = || -> anyhow::Result<()> {
            let text = ui.text_system();
            let font_id = text.font_id(&font("Segoe UI Emoji"))?;
            let glyph_id = text
                .glyph_for_char(font_id, '\u{1f60a}')
                .context("missing smiley glyph")?;
            let params = RenderGlyphParams {
                font_id,
                glyph_id,
                font_size: px(32.0),
                subpixel_variant: point(0, 0),
                scale_factor: 1.0,
                is_emoji: true,
                subpixel_rendering: false,
                dilation: 0,
            };
            let bounds = text.glyph_raster_bounds(&params)?;
            let (_, pixels) = text.rasterize_glyph(&params, bounds)?;
            ensure!(
                pixels.chunks_exact(4).any(|pixel| matches!(
                    pixel,
                    [blue, green, red, alpha] if *alpha != 0 && (blue != red || green != red)
                )),
                "expected a color emoji"
            );
            Ok(())
        };
        sender.send(render()).expect("receiver lives through run");
        ui.quit();
    }));
    receiver.recv()?
}

#[cfg(not(target_os = "windows"))]
fn main() {}
