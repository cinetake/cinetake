//! Device frames: generic laptop, monitor, phone, tablet and browser window designs
//! drawn around a screen.
//!
//! The designs are plain shapes in a dark or light finish, without logos or brand
//! details. Every measure follows the screen's shorter side, so a frame looks the same
//! at any size and in portrait or landscape. The screen is left transparent: the clip
//! under the frame shows through it.

use ct_model::effects::DeviceKind;
use tiny_skia::{
    BlendMode, Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path,
    PathBuilder, Pixmap, Point, Rect, SpreadMode, Stroke, Transform,
};

use crate::{MAX_EDGE, MAX_PIXELS};

/// A drawn device frame.
#[derive(Clone)]
pub struct DeviceRaster {
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA, tightly packed; the screen area is transparent.
    pub rgba: Vec<u8>,
    /// The screen inside the image in raster pixels: left, top, width, height.
    pub screen: [f32; 4],
}

impl std::fmt::Debug for DeviceRaster {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceRaster")
            .field("size", &(self.width, self.height))
            .field("screen", &self.screen)
            .finish()
    }
}

impl DeviceRaster {
    /// Premultiplied pixel at `(x, y)`.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }
}

/// Colors of a finish (straight RGB, opaque).
struct Finish {
    /// Outer shell: lid, phone body, monitor housing.
    shell: [u8; 3],
    /// Around the screen.
    bezel: [u8; 3],
    /// Thin outline that separates the device from similar backgrounds.
    edge: [u8; 3],
    /// Laptop deck and monitor stand, lit from above.
    base_top: [u8; 3],
    base_bottom: [u8; 3],
    camera: [u8; 3],
    /// Browser title bar, address field and icons.
    bar: [u8; 3],
    field: [u8; 3],
    icon: [u8; 3],
}

const DARK: Finish = Finish {
    shell: [52, 54, 60],
    bezel: [10, 10, 12],
    edge: [88, 90, 98],
    base_top: [84, 86, 94],
    base_bottom: [44, 45, 50],
    camera: [34, 36, 42],
    bar: [40, 41, 46],
    field: [24, 25, 29],
    icon: [170, 172, 180],
};

const LIGHT: Finish = Finish {
    shell: [206, 208, 213],
    bezel: [244, 244, 246],
    edge: [160, 162, 168],
    base_top: [228, 229, 233],
    base_bottom: [180, 182, 188],
    camera: [196, 198, 204],
    bar: [224, 226, 230],
    field: [255, 255, 255],
    icon: [92, 94, 102],
};

// Proportions as fractions of the screen's shorter side.
const LAPTOP_SIDE: f32 = 0.035;
const LAPTOP_TOP: f32 = 0.055;
const LAPTOP_BOTTOM: f32 = 0.05;
const LAPTOP_BASE_HEIGHT: f32 = 0.045;
/// Width of the deck relative to the lid.
const LAPTOP_BASE_WIDTH: f32 = 1.14;
const MONITOR_BEZEL: f32 = 0.03;
const MONITOR_CHIN: f32 = 0.065;
const MONITOR_NECK: [f32; 2] = [0.16, 0.13];
const MONITOR_FOOT: [f32; 2] = [0.46, 0.03];
const PHONE_BEZEL: f32 = 0.045;
const PHONE_SCREEN_RADIUS: f32 = 0.07;
const TABLET_BEZEL: f32 = 0.06;
const TABLET_SCREEN_RADIUS: f32 = 0.022;
const BROWSER_BAR: f32 = 0.065;
const BROWSER_BORDER: f32 = 0.004;

/// Space the design takes around the screen (left, top, right, bottom), in the
/// screen's units.
fn margins(kind: DeviceKind, [w, h]: [f32; 2]) -> [f32; 4] {
    let s = w.min(h);
    match kind {
        DeviceKind::Laptop => {
            let lid = w + 2.0 * LAPTOP_SIDE * s;
            let side = LAPTOP_SIDE * s + lid * (LAPTOP_BASE_WIDTH - 1.0) / 2.0;
            let bottom = (LAPTOP_BOTTOM + LAPTOP_BASE_HEIGHT) * s;
            [side, LAPTOP_TOP * s, side, bottom]
        }
        DeviceKind::Monitor => {
            let body = w + 2.0 * MONITOR_BEZEL * s;
            let side = (body.max(MONITOR_FOOT[0] * s) - w) / 2.0;
            let bottom = (MONITOR_CHIN + MONITOR_NECK[1] + MONITOR_FOOT[1]) * s;
            [side, MONITOR_BEZEL * s, side, bottom]
        }
        DeviceKind::Phone => [PHONE_BEZEL * s; 4],
        DeviceKind::Tablet => [TABLET_BEZEL * s; 4],
        DeviceKind::Browser => {
            let border = (BROWSER_BORDER * s).max(1.0);
            [border, BROWSER_BAR * s, border, border]
        }
    }
}

/// Raster margins: rounded up, plus a pixel for the outline's outer half.
fn raster_margins(kind: DeviceKind, screen: [f32; 2]) -> [f32; 4] {
    margins(kind, screen).map(|m| (m + 1.0).ceil())
}

/// Screen size [`draw_device`] draws for a requested screen of `screen` pixels: the
/// request rounded, and lowered where needed so the whole image stays within
/// `MAX_EDGE` per side and `MAX_PIXELS` in total. Requests that map to the same size
/// give the same image, so caches can key on this.
pub fn device_screen_size(kind: DeviceKind, screen: [f32; 2]) -> [u32; 2] {
    let [w, h] = screen.map(|v| if v.is_finite() { v.max(1.0) } else { 1.0 });
    let [l, t, r, b] = margins(kind, [w, h]);
    let (outer_w, outer_h) = (w + l + r, h + t + b);
    let mut scale = (MAX_EDGE / outer_w.max(outer_h))
        .min((MAX_PIXELS / (outer_w * outer_h)).sqrt())
        .min(1.0);
    // The margins are rounded up per side, so the estimate can be a few pixels short.
    loop {
        let size = [w, h].map(|v| (v * scale).round().max(1.0));
        let [l, t, r, b] = raster_margins(kind, size);
        let (outer_w, outer_h) = (l + size[0] + r, t + size[1] + b);
        let fits = outer_w <= MAX_EDGE && outer_h <= MAX_EDGE && outer_w * outer_h <= MAX_PIXELS;
        if fits || size == [1.0, 1.0] {
            return size.map(|v| v as u32);
        }
        scale *= 0.99;
    }
}

/// Space the design takes around a screen of `screen` pixels: left, top, right and
/// bottom, in the screen's units (the drawn image adds about a pixel for its outline).
pub fn device_margins(kind: DeviceKind, screen: [f32; 2]) -> [f32; 4] {
    margins(kind, screen)
}

/// Corner radius of the screen opening around a screen of `screen` pixels, in its
/// units: the design's own rounding (phones and tablets), or `corner` where that is
/// larger, at most half the shorter side.
pub fn device_screen_radius(kind: DeviceKind, screen: [f32; 2], corner: f32) -> f32 {
    let s = screen[0].min(screen[1]);
    if s.is_nan() || s <= 0.0 {
        return 0.0;
    }
    let design = match kind {
        DeviceKind::Phone => PHONE_SCREEN_RADIUS * s,
        DeviceKind::Tablet => TABLET_SCREEN_RADIUS * s,
        DeviceKind::Laptop | DeviceKind::Monitor | DeviceKind::Browser => 0.0,
    };
    let corner = if corner.is_finite() { corner } else { 0.0 };
    design.max(corner).clamp(0.0, s / 2.0)
}

/// Draws a `kind` frame around a screen of `screen` pixels (limited, see
/// [`device_screen_size`]); `light` selects the light finish. The screen's corners
/// are rounded by `corner` pixels where that is more than the design's own (see
/// [`device_screen_radius`]); a limited screen scales it along.
pub fn draw_device(
    kind: DeviceKind,
    light: bool,
    screen: [f32; 2],
    corner: f32,
) -> Option<DeviceRaster> {
    let requested = screen.map(|v| if v.is_finite() { v.max(1.0) } else { 1.0 });
    let [w, h] = device_screen_size(kind, screen).map(|v| v as f32);
    let corner = corner * w.min(h) / requested[0].min(requested[1]);
    let [l, t, r, b] = raster_margins(kind, [w, h]);
    let (width, height) = ((l + w + r) as u32, (t + h + b) as u32);
    let mut pixmap = Pixmap::new(width, height)?;
    let finish = if light { &LIGHT } else { &DARK };
    let screen = [l, t, w, h];
    let mut canvas = Canvas {
        pixmap: &mut pixmap,
        finish,
        s: w.min(h),
    };
    match kind {
        DeviceKind::Laptop => canvas.laptop(screen),
        DeviceKind::Monitor => canvas.monitor(screen),
        DeviceKind::Phone => canvas.handheld(screen, PHONE_BEZEL, 0.115, true),
        DeviceKind::Tablet => canvas.handheld(screen, TABLET_BEZEL, 0.075, false),
        DeviceKind::Browser => canvas.browser(screen),
    }
    canvas.cut_screen(screen, device_screen_radius(kind, [w, h], corner));
    Some(DeviceRaster {
        width,
        height,
        rgba: pixmap.take(),
        screen,
    })
}

/// Rectangle with per-corner radii (top left, top right, bottom right, bottom left),
/// each clamped to half the shorter side.
fn rounded(x: f32, y: f32, w: f32, h: f32, radii: [f32; 4]) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let [tl, tr, br, bl] = radii.map(|r| r.clamp(0.0, w.min(h) / 2.0));
    // Cubic approximation of a quarter circle.
    const K: f32 = 0.552_284_8;
    let (x1, y1) = (x + w, y + h);
    let mut path = PathBuilder::new();
    path.move_to(x + tl, y);
    path.line_to(x1 - tr, y);
    path.cubic_to(x1 - tr + tr * K, y, x1, y + tr - tr * K, x1, y + tr);
    path.line_to(x1, y1 - br);
    path.cubic_to(x1, y1 - br + br * K, x1 - br + br * K, y1, x1 - br, y1);
    path.line_to(x + bl, y1);
    path.cubic_to(x + bl - bl * K, y1, x, y1 - bl + bl * K, x, y1 - bl);
    path.line_to(x, y + tl);
    path.cubic_to(x, y + tl - tl * K, x + tl - tl * K, y, x + tl, y);
    path.close();
    path.finish()
}

fn circle(x: f32, y: f32, r: f32) -> Option<Path> {
    PathBuilder::from_circle(x, y, r.max(0.5))
}

fn solid(color: [u8; 3], alpha: u8) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], alpha);
    paint.anti_alias = true;
    paint
}

struct Canvas<'a> {
    pixmap: &'a mut Pixmap,
    finish: &'a Finish,
    /// The screen's shorter side: the unit of all proportions.
    s: f32,
}

impl Canvas<'_> {
    fn fill(&mut self, path: Option<Path>, color: [u8; 3], alpha: u8) {
        if let Some(path) = path {
            let paint = solid(color, alpha);
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    /// Fills with a vertical gradient from `top` (at `y0`) to `bottom` (at `y1`).
    fn fill_vertical(
        &mut self,
        path: Option<Path>,
        y0: f32,
        y1: f32,
        top: [u8; 3],
        bottom: [u8; 3],
    ) {
        let Some(path) = path else {
            return;
        };
        let color = |c: [u8; 3]| Color::from_rgba8(c[0], c[1], c[2], 255);
        let shader = LinearGradient::new(
            Point::from_xy(0.0, y0),
            Point::from_xy(0.0, y1.max(y0 + 1.0)),
            vec![
                GradientStop::new(0.0, color(top)),
                GradientStop::new(1.0, color(bottom)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        );
        let mut paint = solid(top, 255);
        if let Some(shader) = shader {
            paint.shader = shader;
        }
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    fn stroke(&mut self, path: Option<Path>, color: [u8; 3], alpha: u8, width: f32) {
        if let Some(path) = path {
            let stroke = Stroke {
                width: width.max(1.0),
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            self.pixmap.stroke_path(
                &path,
                &solid(color, alpha),
                &stroke,
                Transform::identity(),
                None,
            );
        }
    }

    /// The thin outline around a silhouette.
    fn outline(&mut self, path: Option<Path>) {
        let width = (0.0018 * self.s).max(1.0);
        self.stroke(path, self.finish.edge, 255, width);
    }

    /// Makes the screen (corners rounded by `radius`) transparent. The hole is the
    /// screen's shape a pixel smaller all around, so the frame overlaps the clip's edge
    /// (the clip takes the screen's shape) and no seam of the background shows between
    /// them.
    fn cut_screen(&mut self, [x, y, w, h]: [f32; 4], radius: f32) {
        let inner = (radius - 1.0).max(0.0);
        if let Some(path) = rounded(x + 1.0, y + 1.0, w - 2.0, h - 2.0, [inner; 4]) {
            let mut paint = solid([0, 0, 0], 255);
            paint.blend_mode = BlendMode::Clear;
            self.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    fn laptop(&mut self, screen: [f32; 4]) {
        let [x, y, w, h] = screen;
        let s = self.s;
        let f = self.finish;
        let side = LAPTOP_SIDE * s;
        let (lid_x, lid_y) = (x - side, y - LAPTOP_TOP * s);
        let (lid_w, lid_h) = (w + 2.0 * side, h + (LAPTOP_TOP + LAPTOP_BOTTOM) * s);
        let (r_top, r_bottom, rim) = (0.03 * s, 0.006 * s, 0.006 * s);

        // Deck under the lid, wider than it, with a shallow groove to open the lid.
        let base_w = lid_w * LAPTOP_BASE_WIDTH;
        let base_x = x + w / 2.0 - base_w / 2.0;
        let base_y = lid_y + lid_h;
        let base_h = LAPTOP_BASE_HEIGHT * s;
        let base = || {
            let round = base_h * 0.6;
            rounded(
                base_x,
                base_y,
                base_w,
                base_h,
                [0.004 * s, 0.004 * s, round, round],
            )
        };
        self.fill_vertical(base(), base_y, base_y + base_h, f.base_top, f.base_bottom);
        let groove_w = lid_w * 0.12;
        let groove_h = base_h * 0.3;
        self.fill(
            rounded(
                x + w / 2.0 - groove_w / 2.0,
                base_y,
                groove_w,
                groove_h,
                [0.0, 0.0, groove_h / 2.0, groove_h / 2.0],
            ),
            f.base_bottom,
            200,
        );
        self.outline(base());

        let lid = || {
            rounded(
                lid_x,
                lid_y,
                lid_w,
                lid_h,
                [r_top, r_top, r_bottom, r_bottom],
            )
        };
        self.fill(lid(), f.shell, 255);
        let inner_top = r_top - rim;
        let inner_bottom = (r_bottom - rim).max(0.0);
        self.fill(
            rounded(
                lid_x + rim,
                lid_y + rim,
                lid_w - 2.0 * rim,
                lid_h - 2.0 * rim,
                [inner_top, inner_top, inner_bottom, inner_bottom],
            ),
            f.bezel,
            255,
        );
        self.fill(
            circle(x + w / 2.0, (lid_y + rim + y) / 2.0, 0.008 * s),
            f.camera,
            255,
        );
        self.outline(lid());
    }

    fn monitor(&mut self, screen: [f32; 4]) {
        let [x, y, w, h] = screen;
        let s = self.s;
        let f = self.finish;
        let bezel = MONITOR_BEZEL * s;
        let (body_x, body_y) = (x - bezel, y - bezel);
        let (body_w, body_h) = (w + 2.0 * bezel, h + bezel + MONITOR_CHIN * s);
        let (radius, rim) = (0.014 * s, 0.005 * s);
        let center = x + w / 2.0;

        // Stand behind the housing: a neck and a flat foot.
        let [neck_w, neck_h] = MONITOR_NECK.map(|v| v * s);
        let [foot_w, foot_h] = MONITOR_FOOT.map(|v| v * s);
        let neck_y = body_y + body_h - 0.01 * s;
        let neck = || Rect::from_xywh(center - neck_w / 2.0, neck_y, neck_w, neck_h + 0.01 * s);
        self.fill_vertical(
            neck().map(PathBuilder::from_rect),
            neck_y,
            neck_y + neck_h,
            f.base_bottom,
            f.base_top,
        );
        self.outline(neck().map(PathBuilder::from_rect));
        let foot_y = body_y + body_h + neck_h;
        let foot = || {
            rounded(
                center - foot_w / 2.0,
                foot_y,
                foot_w,
                foot_h,
                [0.006 * s, 0.006 * s, foot_h / 2.0, foot_h / 2.0],
            )
        };
        self.fill_vertical(foot(), foot_y, foot_y + foot_h, f.base_top, f.base_bottom);
        self.outline(foot());

        // Housing with a dark panel around the screen and a plain chin below it.
        let body = || rounded(body_x, body_y, body_w, body_h, [radius; 4]);
        self.fill(body(), f.shell, 255);
        let panel_r = (radius - rim).max(0.0);
        self.fill(
            rounded(
                body_x + rim,
                body_y + rim,
                body_w - 2.0 * rim,
                h + 2.0 * (bezel - rim),
                [panel_r, panel_r, 0.002 * s, 0.002 * s],
            ),
            f.bezel,
            255,
        );
        self.outline(body());
    }

    /// Phone or tablet: a rounded body with an even bezel and a camera dot. Phones keep
    /// the camera on a short side, so it moves to the left in landscape. The body's
    /// corners stay round enough to look like a device but leave the screen's corners
    /// well inside it.
    fn handheld(&mut self, screen: [f32; 4], bezel: f32, body_r: f32, phone: bool) {
        let [x, y, w, h] = screen;
        let s = self.s;
        let f = self.finish;
        let bezel = bezel * s;
        let body_r = body_r * s;
        let rim = 0.012 * s;
        let body = || {
            rounded(
                x - bezel,
                y - bezel,
                w + 2.0 * bezel,
                h + 2.0 * bezel,
                [body_r; 4],
            )
        };
        self.fill(body(), f.shell, 255);
        let inner_r = (body_r - rim).max(0.0);
        self.fill(
            rounded(
                x - bezel + rim,
                y - bezel + rim,
                w + 2.0 * (bezel - rim),
                h + 2.0 * (bezel - rim),
                [inner_r; 4],
            ),
            f.bezel,
            255,
        );
        // Halfway between the rim and the screen.
        let camera_middle = (bezel - rim) / 2.0;
        let (cx, cy) = if phone && w > h {
            (x - camera_middle, y + h / 2.0)
        } else {
            (x + w / 2.0, y - camera_middle)
        };
        self.fill(circle(cx, cy, 0.011 * s), f.camera, 255);
        self.outline(body());
    }

    /// A window with a title bar: navigation arrows, an address field and window
    /// buttons.
    fn browser(&mut self, screen: [f32; 4]) {
        let [x, y, w, h] = screen;
        let s = self.s;
        let f = self.finish;
        let bar = BROWSER_BAR * s;
        let border = (BROWSER_BORDER * s).max(1.0);
        let radius = 0.012 * s;
        // Square bottom corners: the clip's corners would show past rounded ones.
        let window = || {
            rounded(
                x - border,
                y - bar,
                w + 2.0 * border,
                h + bar + border,
                [radius, radius, border, border],
            )
        };
        self.fill(window(), f.bar, 255);
        let line = (0.002 * s).max(1.0);
        self.fill(
            Rect::from_xywh(x, y - line, w, line).map(PathBuilder::from_rect),
            f.edge,
            255,
        );

        let cy = y - bar / 2.0;
        let icon_w = (0.05 * bar).max(1.0);
        let arm = 0.16 * bar;
        // Back and (dimmed) forward arrows.
        for (cx, dir, alpha) in [(x + 0.55 * bar, 1.0, 255), (x + 1.1 * bar, -1.0, 110)] {
            let mut path = PathBuilder::new();
            path.move_to(cx + dir * arm * 0.6, cy - arm);
            path.line_to(cx - dir * arm * 0.4, cy);
            path.line_to(cx + dir * arm * 0.6, cy + arm);
            self.stroke(path.finish(), f.icon, alpha, icon_w);
        }
        // Address field with a line of placeholder text.
        let field_x = x + 1.6 * bar;
        let field_w = w - 1.6 * bar - 2.8 * bar;
        let field_h = 0.56 * bar;
        if field_w > 2.0 * field_h {
            let field = || {
                rounded(
                    field_x,
                    cy - field_h / 2.0,
                    field_w,
                    field_h,
                    [field_h / 2.0; 4],
                )
            };
            self.fill(field(), f.field, 255);
            self.stroke(field(), f.edge, 160, line);
            let text_h = 0.14 * bar;
            self.fill(
                rounded(
                    field_x + 0.45 * field_h,
                    cy - text_h / 2.0,
                    (0.3 * field_w).min(4.0 * bar),
                    text_h,
                    [text_h / 2.0; 4],
                ),
                f.icon,
                90,
            );
        }
        // Window buttons: minimize, maximize, close.
        let k = 0.13 * bar;
        let close_x = x + w - 0.55 * bar;
        let max_x = close_x - 0.75 * bar;
        let min_x = max_x - 0.75 * bar;
        let mut minimize = PathBuilder::new();
        minimize.move_to(min_x - k, cy);
        minimize.line_to(min_x + k, cy);
        self.stroke(minimize.finish(), f.icon, 255, icon_w);
        let maximize =
            Rect::from_xywh(max_x - k, cy - k, 2.0 * k, 2.0 * k).map(PathBuilder::from_rect);
        self.stroke(maximize, f.icon, 255, icon_w);
        let mut close = PathBuilder::new();
        close.move_to(close_x - k, cy - k);
        close.line_to(close_x + k, cy + k);
        close.move_to(close_x + k, cy - k);
        close.line_to(close_x - k, cy + k);
        self.stroke(close.finish(), f.icon, 255, icon_w);

        self.outline(window());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [DeviceKind; 5] = DeviceKind::ALL;

    fn alpha(r: &DeviceRaster, x: f32, y: f32) -> u8 {
        r.pixel(x as u32, y as u32)[3]
    }

    fn luma(r: &DeviceRaster, x: f32, y: f32) -> u32 {
        let [red, g, b, _] = r.pixel(x as u32, y as u32);
        red as u32 + g as u32 + b as u32
    }

    #[test]
    fn the_screen_keeps_its_size_inside_the_frame() {
        for kind in KINDS {
            for screen in [[1920.0, 1080.0], [1080.0, 1920.0], [640.0, 640.0]] {
                let r = draw_device(kind, false, screen, 0.0).unwrap();
                let [x, y, w, h] = r.screen;
                assert_eq!([w, h], screen, "{kind:?}");
                assert!(x >= 1.0 && y >= 1.0, "{kind:?}: {:?}", r.screen);
                assert!(x + w < r.width as f32 && y + h < r.height as f32);
                assert_eq!(r.rgba.len(), (r.width * r.height * 4) as usize);
                assert_eq!([x.fract(), y.fract()], [0.0, 0.0], "pixel aligned");
            }
        }
    }

    #[test]
    fn the_screen_is_transparent_and_the_body_opaque() {
        for kind in KINDS {
            for light in [false, true] {
                let r = draw_device(kind, light, [800.0, 450.0], 0.0).unwrap();
                let [x, y, w, h] = r.screen;
                for (u, v) in [
                    (0.5, 0.5),
                    (0.02, 0.5),
                    (0.98, 0.5),
                    (0.5, 0.02),
                    (0.5, 0.98),
                ] {
                    assert_eq!(
                        alpha(&r, x + u * w, y + v * h),
                        0,
                        "{kind:?} screen at {u},{v}"
                    );
                }
                // Every design closes in on the screen from all sides.
                for (px, py) in [
                    (x - 1.0, y + h / 2.0),
                    (x + w, y + h / 2.0),
                    (x + w / 2.0, y + h),
                    (x + w / 4.0, y - 1.0),
                ] {
                    assert_eq!(alpha(&r, px, py), 255, "{kind:?} at {px},{py}");
                }
                // Bezels (the browser's title bar) are solid well beyond that.
                let d = 0.02 * h;
                let mut solid = vec![(x + w / 4.0, y - d)];
                if kind != DeviceKind::Browser {
                    solid.extend([(x - d, y + h / 2.0), (x + w + d, y + h / 2.0)]);
                }
                for (px, py) in solid {
                    assert_eq!(alpha(&r, px, py), 255, "{kind:?} at {px},{py}");
                }
            }
        }
    }

    #[test]
    fn the_hole_overlaps_the_screen_edge_by_a_pixel() {
        let r = draw_device(DeviceKind::Monitor, false, [400.0, 300.0], 0.0).unwrap();
        let [x, y, _, h] = r.screen;
        assert_eq!(alpha(&r, x, y + h / 2.0), 255, "edge column covered");
        assert_eq!(alpha(&r, x + 1.0, y + h / 2.0), 0);
    }

    #[test]
    fn rounded_screens_cover_the_clip_corners() {
        // The clip is a rectangle drawn under the frame: phones round it off.
        let r = draw_device(DeviceKind::Phone, false, [540.0, 1170.0], 0.0).unwrap();
        let [x, y, ..] = r.screen;
        assert_eq!(alpha(&r, x + 2.0, y + 2.0), 255);
        let r = draw_device(DeviceKind::Laptop, false, [800.0, 500.0], 0.0).unwrap();
        let [x, y, ..] = r.screen;
        assert_eq!(
            alpha(&r, x + 2.0, y + 2.0),
            0,
            "laptops have square screens"
        );
    }

    #[test]
    fn screens_take_the_larger_corner_radius() {
        // A clip with rounded corners rounds a square screen too, so its corners are
        // covered by the bezel instead of showing what is behind the device.
        let r = draw_device(DeviceKind::Laptop, false, [800.0, 500.0], 24.0).unwrap();
        let [x, y, w, h] = r.screen;
        for (cx, cy) in [(x + 3.0, y + 3.0), (x + w - 4.0, y + h - 4.0)] {
            assert_eq!(alpha(&r, cx, cy), 255, "corner at {cx},{cy}");
        }
        assert_eq!(alpha(&r, x + 24.0, y + 3.0), 0, "straight edge");
        // Phones keep their own rounding unless the clip's is larger.
        assert_eq!(
            device_screen_radius(DeviceKind::Phone, [540.0, 1170.0], 10.0),
            0.07 * 540.0
        );
        assert_eq!(
            device_screen_radius(DeviceKind::Phone, [540.0, 1170.0], 60.0),
            60.0
        );
        assert_eq!(
            device_screen_radius(DeviceKind::Monitor, [400.0, 300.0], 0.0),
            0.0
        );
        assert_eq!(
            device_screen_radius(DeviceKind::Browser, [400.0, 300.0], 1000.0),
            150.0,
            "at most half the shorter side"
        );
        assert_eq!(
            device_screen_radius(DeviceKind::Tablet, [f32::NAN; 2], 5.0),
            0.0
        );
        // Limited screens scale the radius along.
        let huge = draw_device(DeviceKind::Monitor, false, [16_000.0, 9000.0], 400.0).unwrap();
        let [x, y, w, _] = huge.screen;
        let k = w / 16_000.0;
        assert_eq!(alpha(&huge, x + 100.0 * k, y + 100.0 * k), 255);
        assert_eq!(alpha(&huge, x + w / 2.0, y + 3.0), 0);
    }

    #[test]
    fn devices_have_their_own_shapes() {
        // Laptop: the deck is wider than the lid, so the bottom corners are drawn but
        // the lid's outer columns above them are not.
        let r = draw_device(DeviceKind::Laptop, false, [1600.0, 1000.0], 0.0).unwrap();
        let [x, y, w, h] = r.screen;
        let bottom = r.height as f32 - 0.02 * 1000.0;
        assert_eq!(alpha(&r, 0.08 * r.width as f32, bottom), 255, "deck");
        assert_eq!(alpha(&r, 2.0, y + h / 2.0), 0, "beside the lid");
        // Monitor: a stand under the middle, nothing under the corners.
        let r = draw_device(DeviceKind::Monitor, false, [1600.0, 900.0], 0.0).unwrap();
        let [x2, y2, w2, h2] = r.screen;
        let below = y2 + h2 + 0.065 * 900.0 + 0.05 * 900.0;
        assert_eq!(alpha(&r, x2 + w2 / 2.0, below), 255, "neck");
        assert_eq!(alpha(&r, x2 + 4.0, below), 0, "open beside the neck");
        // Landscape and portrait phones are the same design turned.
        let portrait = draw_device(DeviceKind::Phone, false, [540.0, 1170.0], 0.0).unwrap();
        let landscape = draw_device(DeviceKind::Phone, false, [1170.0, 540.0], 0.0).unwrap();
        assert_eq!(
            (portrait.width, portrait.height),
            (landscape.height, landscape.width)
        );
        let _ = (x, w);
    }

    #[test]
    fn finishes_differ() {
        for kind in KINDS {
            let dark = draw_device(kind, false, [800.0, 450.0], 0.0).unwrap();
            let light = draw_device(kind, true, [800.0, 450.0], 0.0).unwrap();
            let [x, y, w, h] = dark.screen;
            // In the bezel, or the browser's address field.
            let d = 0.02 * h;
            let (px, py) = if kind == DeviceKind::Browser {
                (x + w / 2.0, y - d)
            } else {
                (x - d, y + h / 2.0)
            };
            assert!(
                luma(&light, px, py) > luma(&dark, px, py) + 150,
                "{kind:?}: light {} dark {}",
                luma(&light, px, py),
                luma(&dark, px, py)
            );
        }
    }

    #[test]
    fn huge_screens_stay_within_the_raster_limits() {
        for kind in KINDS {
            for screen in [[30_000.0, 20_000.0], [9000.0, 100.0], [5000.0, 5000.0]] {
                let size = device_screen_size(kind, screen);
                let r = draw_device(kind, true, screen, 0.0).unwrap();
                assert_eq!([r.screen[2], r.screen[3]], size.map(|v| v as f32));
                assert!(r.width as f32 <= MAX_EDGE && r.height as f32 <= MAX_EDGE);
                assert!(
                    (r.width * r.height) as f32 <= MAX_PIXELS,
                    "{kind:?} {screen:?}"
                );
                // The aspect ratio is kept.
                let ratio = screen[0] / screen[1];
                let got = size[0] as f32 / size[1] as f32;
                assert!(
                    (got / ratio - 1.0).abs() < 0.02,
                    "{kind:?}: {got} vs {ratio}"
                );
            }
            assert_eq!(device_screen_size(kind, [640.0, 360.0]), [640, 360]);
            assert_eq!(device_screen_size(kind, [0.0, f32::NAN]), [1, 1]);
            assert!(
                draw_device(kind, false, [0.0, 0.0], 0.0).is_some(),
                "tiny but valid"
            );
        }
    }
}
