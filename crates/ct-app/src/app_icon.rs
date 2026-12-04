//! The application icon for the window and the About dialog.

use egui::{ColorImage, Context, IconData, TextureHandle, TextureOptions};

/// Decodes the embedded icon image closest to `size` pixels.
pub fn rgba(size: u32) -> Option<(u32, u32, Vec<u8>)> {
    let png = ct_brand::app_icon_png(size);
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|error| log::warn!("application icon could not be decoded: {error}"))
        .ok()?
        .into_rgba8();
    Some((image.width(), image.height(), image.into_raw()))
}

/// The window and taskbar icon.
pub fn window_icon() -> Option<IconData> {
    let (width, height, rgba) = rgba(256)?;
    Some(IconData {
        rgba,
        width,
        height,
    })
}

/// The icon as a texture for in-app display, loaded once per context.
pub fn texture(ctx: &Context) -> Option<TextureHandle> {
    let id = egui::Id::new("app-icon-texture");
    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return Some(texture);
    }
    let (width, height, rgba) = rgba(128)?;
    let image = ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba);
    let texture = ctx.load_texture("app-icon", image, TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

#[cfg(test)]
mod tests {
    #[test]
    fn window_icon_decodes_to_a_square_rgba_image() {
        let icon = super::window_icon().unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        // Rounded corners stay transparent; the centre is opaque.
        assert_eq!(icon.rgba[3], 0);
        let centre = (128 * 256 + 128) * 4;
        assert_eq!(icon.rgba[centre + 3], 255);
    }

    #[test]
    fn about_texture_is_cached_per_context() {
        let ctx = egui::Context::default();
        let first = super::texture(&ctx).unwrap();
        let second = super::texture(&ctx).unwrap();
        assert_eq!(first.id(), second.id());
        assert_eq!(first.size(), [128, 128]);
    }
}
