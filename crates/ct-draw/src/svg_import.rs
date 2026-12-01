//! Strict, self-contained static SVG admission. No resource resolver is installed.
use ct_model::svg::{
    MAX_SVG_BYTES, MAX_SVG_COMMANDS, MAX_SVG_SHAPES, MAX_SVG_VIEWPORT, SvgArtwork, SvgCap,
    SvgClipRect, SvgCommand, SvgDash, SvgFill, SvgJoin, SvgOpacityGroup, SvgPaint, SvgShape,
    SvgStroke,
};
use roxmltree::{Document, Node, ParsingOptions};
use svgtypes::{PathParser, PathSegment, SimplePathSegment, SimplifyingPathParser};

type Result<T> = std::result::Result<T, String>;
type Matrix = [f64; 6];
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
const SVG_NS: &str = "http://www.w3.org/2000/svg";
const MAX_COMPONENT: f64 = 1_000_000.0;
const MAX_DEPTH: usize = 32;
const MAX_NODES: u32 = 4096;

mod arcs;
mod aspect;
mod clip_rects;
mod dashes;
mod gradients;
mod local_use;
mod nested_viewports;
mod object_opacity;
mod root_dimensions;
mod symbols;

#[cfg(test)]
mod arc_tests;
#[cfg(test)]
mod dash_tests;
#[cfg(test)]
mod local_use_tests;
#[cfg(test)]
mod nested_viewport_tests;
#[cfg(test)]
mod opacity_tests;
#[cfg(test)]
mod symbol_tests;
#[cfg(test)]
mod viewport_tests;

/// Parses the documented static subset, refusing unsupported visible semantics.
pub fn parse_svg(name: &str, bytes: &[u8]) -> Result<SvgArtwork> {
    if bytes.len() > MAX_SVG_BYTES {
        return Err("SVG exceeds the 2 MiB input limit".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "SVG must be UTF-8")?;
    crate::svg_xml_guard::check(text)?;
    let document = Document::parse_with_options(
        text,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_NODES,
            entity_resolver: None,
        },
    )
    .map_err(|e| format!("Invalid SVG XML: {e}"))?;
    if document.descendants().any(|n| n.is_pi()) {
        return Err("SVG processing instructions are unsupported".into());
    }
    let root = document.root_element();
    if root.tag_name().name() != "svg"
        || !matches!(root.tag_name().namespace(), None | Some(SVG_NS))
    {
        return Err("Expected an SVG root element".into());
    }
    let (viewport, view_transform) = viewport(root)?;
    let references = local_use::References::new(root)?;
    let mut artwork = SvgArtwork {
        name: name.to_owned(),
        viewport,
        shapes: Vec::new(),
        opacity_groups: Vec::new(),
        gradients: Vec::new(),
        clip_rects: Vec::new(),
    };
    // Validate every source element first, including unused definitions. Then
    // expand instances with their own ancestry, not the definition's ancestry.
    visit(
        root,
        &Style::default(),
        IDENTITY,
        Some(view_transform),
        false,
        0,
        &mut local_use::Work::new(&references, false),
        &mut artwork,
    )?;
    visit(
        root,
        &Style::default(),
        IDENTITY,
        Some(view_transform),
        false,
        0,
        &mut local_use::Work::new(&references, true),
        &mut artwork,
    )?;
    artwork.validate().map_err(|e| e.to_string())?;
    Ok(artwork)
}

#[derive(Clone, Copy)]
enum Paint {
    None,
    Color([u8; 4]),
    Current,
    Gradient(usize),
}

#[derive(Clone)]
struct Style {
    color: [u8; 4],
    fill: Paint,
    stroke: Paint,
    fill_opacity: f32,
    stroke_opacity: f32,
    even_odd: bool,
    width: f64,
    cap: SvgCap,
    join: SvgJoin,
    miter: f64,
    dash_array: Option<Vec<f64>>,
    dash_offset: f64,
    object_opacity: f64,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            color: [0, 0, 0, 255],
            fill: Paint::Color([0, 0, 0, 255]),
            stroke: Paint::None,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            even_odd: false,
            width: 1.0,
            cap: SvgCap::Butt,
            join: SvgJoin::Miter,
            miter: 4.0,
            dash_array: None,
            dash_offset: 0.0,
            object_opacity: 1.0,
        }
    }
}

fn presentation(key: &str) -> bool {
    matches!(
        key,
        "color"
            | "fill"
            | "stroke"
            | "fill-opacity"
            | "stroke-opacity"
            | "fill-rule"
            | "stroke-width"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "stroke-miterlimit"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "opacity"
    )
}

impl Style {
    fn set(
        &mut self,
        parent: &Self,
        key: &str,
        value: &str,
        references: &local_use::References<'_, '_>,
    ) -> Result<()> {
        let value = value.trim();
        if value == "inherit" {
            match key {
                "color" => self.color = parent.color,
                "fill" => self.fill = parent.fill,
                "stroke" => self.stroke = parent.stroke,
                "fill-opacity" => self.fill_opacity = parent.fill_opacity,
                "stroke-opacity" => self.stroke_opacity = parent.stroke_opacity,
                "fill-rule" => self.even_odd = parent.even_odd,
                "stroke-width" => self.width = parent.width,
                "stroke-linecap" => self.cap = parent.cap,
                "stroke-linejoin" => self.join = parent.join,
                "stroke-miterlimit" => self.miter = parent.miter,
                "stroke-dasharray" => self.dash_array = parent.dash_array.clone(),
                "stroke-dashoffset" => self.dash_offset = parent.dash_offset,
                "opacity" => self.object_opacity = parent.object_opacity,
                _ => return Err(format!("Unsupported SVG style: {key}")),
            }
            return Ok(());
        }
        match key {
            "color" => {
                self.color = if value == "currentColor" {
                    parent.color
                } else {
                    color(value)?
                }
            }
            "fill" => self.fill = paint(value, references)?,
            "stroke" => self.stroke = paint(value, references)?,
            "fill-opacity" => self.fill_opacity = opacity(value)?,
            "stroke-opacity" => self.stroke_opacity = opacity(value)?,
            "stroke-dasharray" => self.dash_array = dashes::array(value)?,
            "stroke-dashoffset" => self.dash_offset = length(value)?,
            "opacity" => self.object_opacity = object_opacity::value(value)?,
            "fill-rule" => {
                self.even_odd = match value {
                    "nonzero" => false,
                    "evenodd" => true,
                    _ => return Err("Unsupported SVG fill rule".into()),
                }
            }
            "stroke-width" => {
                self.width = length(value)?;
                nonnegative(self.width)?;
            }
            "stroke-linecap" => {
                self.cap = match value {
                    "butt" => SvgCap::Butt,
                    "round" => SvgCap::Round,
                    "square" => SvgCap::Square,
                    _ => return Err("Unsupported SVG stroke cap".into()),
                }
            }
            "stroke-linejoin" => {
                self.join = match value {
                    "miter" => SvgJoin::Miter,
                    "round" => SvgJoin::Round,
                    "bevel" => SvgJoin::Bevel,
                    _ => return Err("Unsupported SVG stroke join".into()),
                }
            }
            "stroke-miterlimit" => {
                self.miter = number(value)?;
                if !(1.0..=1000.0).contains(&self.miter) {
                    return Err("SVG miter limit is outside 1..1000".into());
                }
            }
            _ => return Err(format!("Unsupported SVG style: {key}")),
        }
        Ok(())
    }

    fn paint(&self, paint: Paint, opacity: f32) -> Option<SvgPaint> {
        let (original, gradient) = match paint {
            Paint::None => return None,
            Paint::Color(c) => (c, None),
            Paint::Current => (self.color, None),
            Paint::Gradient(index) => ([255; 4], Some(index)),
        };
        Some(SvgPaint {
            original,
            override_color: None,
            opacity,
            gradient,
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn visit<'a, 'input>(
    node: Node<'a, 'input>,
    parent: &Style,
    parent_transform: Matrix,
    view_transform: Option<Matrix>,
    active_opacity: bool,
    depth: usize,
    work: &mut local_use::Work<'_, 'a, 'input>,
    artwork: &mut SvgArtwork,
) -> Result<()> {
    work.enter(node)?;
    if depth > MAX_DEPTH {
        return Err("SVG nesting exceeds 32 levels".into());
    }
    if node.tag_name().namespace() != node.document().root_element().tag_name().namespace() {
        return Err("Foreign SVG element namespaces are unsupported".into());
    }
    let tag = node.tag_name().name();
    if matches!(tag, "linearGradient" | "radialGradient" | "clipPath") {
        // Definitions were strictly parsed by the shared reference inventory.
        // Charge direct definition children against the ordinary source work budget.
        gradients::visit(node, depth, work)?;
        return Ok(());
    }
    if !matches!(
        tag,
        "svg"
            | "g"
            | "defs"
            | "use"
            | "symbol"
            | "path"
            | "rect"
            | "circle"
            | "ellipse"
            | "line"
            | "polyline"
            | "polygon"
            | "title"
            | "desc"
    ) {
        return Err(format!("Unsupported SVG element: {tag}"));
    }
    if tag == "defs" && work.expand {
        return Ok(());
    }
    // A symbol is visible only as the direct target of a use instance. A
    // symbol cloned inside another instance remains a definition (SVG 2 5.4.2).
    if tag == "symbol" && work.expand && view_transform.is_none() {
        return Ok(());
    }
    if tag == "symbol" {
        symbols::validate(node)?;
    }
    let nested_viewport = if tag == "svg" && node != node.document().root_element() {
        Some(nested_viewports::transform(node)?)
    } else {
        None
    };
    let mut style = parent.clone();
    // Object opacity is not inherited. Explicit inherit still uses the parent's
    // own value, while ordinary fill/stroke properties retain their old rules.
    style.object_opacity = 1.0;
    let mut local = IDENTITY;
    let mut clip_rect = None;
    for attr in node.attributes() {
        let key = attr.name();
        if tag == "use" && local_use::is_href(attr) {
            // The reference index already validated both possible spellings.
            continue;
        }
        if attr.namespace().is_some() {
            return Err(format!("Unsupported namespaced SVG attribute: {key}"));
        }
        if key == "clip-path" {
            if !clip_rects::is_basic(tag) {
                return Err("SVG clip-path is supported only on basic leaf geometry".into());
            }
            clip_rect = work.references.clip_rects.resolve(attr.value())?;
        } else if presentation(key) {
            style.set(parent, key, attr.value(), work.references)?;
        } else if key == "transform" {
            local = transform(attr.value())?;
        } else if key != "id"
            && key != "style"
            && !geometry_attribute(tag, key)
            && !(nested_viewport.is_some() && matches!(key, "x" | "y" | "overflow"))
        {
            return Err(format!("Unsupported SVG attribute on {tag}: {key}"));
        }
    }
    if let Some(inline) = node.attribute("style") {
        for declaration in inline.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let (key, value) = declaration
                .split_once(':')
                .ok_or("Invalid SVG inline style")?;
            let key = key.trim();
            if !presentation(key) {
                return Err(format!("Unsupported SVG inline style: {key}"));
            }
            style.set(parent, key, value, work.references)?;
        }
    }
    let active_opacity = if !work.expand && matches!(tag, "defs" | "symbol") {
        false // Unused definitions are checked in their own structural scope.
    } else {
        active_opacity
    };
    let scopes_opacity = !matches!(tag, "defs" | "title" | "desc");
    let nonopaque = scopes_opacity && style.object_opacity < 1.0;
    if active_opacity && nonopaque {
        return Err("Nested nonopaque SVG opacity is unsupported".into());
    }
    let child_opacity = active_opacity || nonopaque;
    let first_shape = artwork.shapes.len();
    if tag == "use" {
        // SVG 2 section 5.5.2 appends x/y translation to the right of the
        // authored transform list. The target's own transform follows it.
        local = multiply(
            local,
            [
                1.0,
                0.0,
                0.0,
                1.0,
                attr(node, "x", 0.0)?,
                attr(node, "y", 0.0)?,
            ],
        )?;
    }
    let mut combined = multiply(parent_transform, local)?;
    if let Some(view_transform) = view_transform {
        combined = multiply(combined, view_transform)?;
    }
    if let Some(nested_viewport) = nested_viewport {
        // SVG2 applies the element transform outside its viewport. Its x/y
        // translation is outside the viewBox mapping, so viewBox does not scale it.
        combined = multiply(combined, nested_viewport)?;
    }
    if matches!(tag, "title" | "desc") {
        if node.children().any(|n| n.is_element()) {
            return Err("SVG title/description markup is unsupported".into());
        }
        return Ok(());
    }
    if !matches!(tag, "svg" | "g" | "defs" | "use" | "symbol") {
        let path = geometry(node)?;
        work.commands = work
            .commands
            .checked_add(path.len())
            .ok_or("SVG path limit")?;
        if work.commands > MAX_SVG_COMMANDS {
            return Err("SVG exceeds 10000 path commands".into());
        }
        let mut fill = style
            .paint(style.fill, style.fill_opacity)
            .map(|paint| SvgFill {
                paint,
                even_odd: style.even_odd,
            });
        let dash = style
            .dash_array
            .as_ref()
            .map(|values| SvgDash::new(values, style.dash_offset))
            .transpose()
            .map_err(|error| error.to_string())?;
        let mut stroke = style
            .paint(style.stroke, style.stroke_opacity)
            .map(|paint| SvgStroke {
                paint,
                width: style.width,
                cap: style.cap,
                join: style.join,
                miter_limit: style.miter,
                dash,
            });
        if stroke.is_some_and(|stroke| {
            stroke.width > 0.0
                && stroke.cap == SvgCap::Square
                && stroke.dash.is_some_and(|dash| dash.has_zero_on_interval())
        }) {
            return Err("Zero-length square SVG dash caps are unsupported".into());
        }
        if work.expand && !path.is_empty() && (fill.is_some() || stroke.is_some()) {
            if artwork.shapes.len() >= MAX_SVG_SHAPES {
                return Err("SVG exceeds 512 painted shapes".into());
            }
            for paint in [
                fill.as_mut().map(|fill| &mut fill.paint),
                stroke.as_mut().map(|stroke| &mut stroke.paint),
            ]
            .into_iter()
            .flatten()
            {
                // The style's index names a validated source definition. Only
                // emitted paints get their own independently editable table row.
                work.references.gradients.materialize(paint, artwork)?;
            }
            if let Some(rect) = clip_rect {
                artwork.clip_rects.push(SvgClipRect {
                    shape: artwork.shapes.len(),
                    rect,
                });
            }
            artwork.shapes.push(SvgShape {
                path,
                transform: combined,
                fill,
                stroke,
            });
        }
    }
    if let Some(target) = work.references.target(node) {
        // Validate dimensions even for a use in an unused definition. Width
        // and height remain refused for existing non-viewport use targets.
        let instance_view = symbols::instance_transform(node, target)?;
        if work.expand {
            visit(
                target,
                &style,
                combined,
                instance_view,
                child_opacity,
                depth + 1,
                work,
                artwork,
            )?;
        } else if child_opacity {
            // Strict unused-definition validation must also catch a second
            // opacity scope reached through a local reference, without parsing
            // reference geometry twice or changing solid path-command budgets.
            object_opacity::reference(
                target,
                style.object_opacity,
                child_opacity,
                true,
                depth + 1,
                work,
            )?;
        }
    }
    for child in node.children() {
        if child.is_element() {
            if !matches!(tag, "svg" | "g" | "defs" | "symbol")
                && !matches!(child.tag_name().name(), "title" | "desc")
            {
                return Err(format!("Unsupported child of SVG {tag}"));
            }
            visit(
                child,
                &style,
                combined,
                None,
                child_opacity,
                depth + 1,
                work,
                artwork,
            )?;
        } else if child.is_text() && !child.text().unwrap_or("").trim().is_empty() {
            return Err("SVG text is unsupported; convert text to paths".into());
        }
    }
    if work.expand && nonopaque && first_shape < artwork.shapes.len() {
        artwork.opacity_groups.push(SvgOpacityGroup {
            first_shape,
            end_shape: artwork.shapes.len(),
            opacity: style.object_opacity,
        });
    }
    Ok(())
}

fn geometry_attribute(tag: &str, key: &str) -> bool {
    match tag {
        "svg" => matches!(
            key,
            "width" | "height" | "viewBox" | "preserveAspectRatio" | "version"
        ),
        "path" => key == "d",
        "use" => matches!(key, "x" | "y" | "width" | "height"),
        "symbol" => matches!(
            key,
            "width" | "height" | "viewBox" | "preserveAspectRatio" | "overflow"
        ),
        "rect" => matches!(key, "x" | "y" | "width" | "height" | "rx" | "ry"),
        "circle" => matches!(key, "cx" | "cy" | "r"),
        "ellipse" => matches!(key, "cx" | "cy" | "rx" | "ry"),
        "line" => matches!(key, "x1" | "y1" | "x2" | "y2"),
        "polygon" | "polyline" => key == "points",
        _ => false,
    }
}

fn bounded(value: f64) -> Result<f64> {
    if value.is_finite() && value.abs() <= MAX_COMPONENT {
        Ok(value)
    } else {
        Err("SVG numeric value exceeds supported bounds".into())
    }
}
fn nonnegative(value: f64) -> Result<()> {
    if value >= 0.0 {
        Ok(())
    } else {
        Err("SVG size must be nonnegative".into())
    }
}
fn number(value: &str) -> Result<f64> {
    let value = value
        .trim()
        .parse::<svgtypes::Number>()
        .map_err(|_| "Invalid SVG number")?
        .0;
    bounded(value)
}
fn length(value: &str) -> Result<f64> {
    let parsed = value
        .trim()
        .parse::<svgtypes::Length>()
        .map_err(|_| "Invalid SVG length")?;
    if !matches!(
        parsed.unit,
        svgtypes::LengthUnit::None | svgtypes::LengthUnit::Px
    ) {
        return Err("Only unitless or px SVG lengths are supported".into());
    }
    bounded(parsed.number)
}
fn opacity(value: &str) -> Result<f32> {
    let value = number(value)?;
    if (0.0..=1.0).contains(&value) {
        Ok(value as f32)
    } else {
        Err("SVG paint opacity must be in 0..1".into())
    }
}
fn color(value: &str) -> Result<[u8; 4]> {
    let c = value
        .parse::<svgtypes::Color>()
        .map_err(|_| "Unsupported SVG color or resource paint")?;
    Ok([c.red, c.green, c.blue, c.alpha])
}
fn paint(value: &str, references: &local_use::References<'_, '_>) -> Result<Paint> {
    match value {
        "none" => Ok(Paint::None),
        "currentColor" => Ok(Paint::Current),
        _ if value.starts_with("url(") => {
            let id = value
                .strip_prefix("url(#")
                .and_then(|value| value.strip_suffix(')'))
                .ok_or("SVG gradient paint requires literal url(#id)")?;
            if id.is_empty()
                || id.chars().any(|c| c.is_whitespace() || c.is_control())
                || id.contains(['#', '%', '(', ')', '\'', '"', '\\'])
            {
                return Err(
                    "SVG gradient paint requires literal url(#id) without URI escapes".into(),
                );
            }
            references.gradients.index(id).map(Paint::Gradient)
        }
        _ => color(value).map(Paint::Color),
    }
}
fn attr(node: Node<'_, '_>, key: &str, default: f64) -> Result<f64> {
    node.attribute(key).map_or(Ok(default), length)
}
fn numbers(text: &str, max: usize) -> Result<Vec<f64>> {
    let mut values = Vec::new();
    for value in svgtypes::NumberListParser::from(text.trim()) {
        if values.len() == max {
            return Err("SVG number list is too long".into());
        }
        values.push(bounded(value.map_err(|_| "Invalid SVG number list")?)?);
    }
    Ok(values)
}

fn viewport(root: Node<'_, '_>) -> Result<([u32; 2], Matrix)> {
    let view = root
        .attribute("viewBox")
        .map(|v| numbers(v, 4))
        .transpose()?;
    if let Some(v) = &view
        && (v.len() != 4 || v[2] <= 0.0 || v[3] <= 0.0)
    {
        return Err("SVG viewBox needs four values and positive size".into());
    }
    let dimension = |key: &str, index: usize| -> Result<u32> {
        let value = root
            .attribute(key)
            .map(root_dimensions::length)
            .transpose()?
            .or_else(|| view.as_ref().map(|v| v[index].ceil()))
            .ok_or("SVG needs width/height or viewBox")?;
        if value.fract() != 0.0 || value < 1.0 || value > f64::from(MAX_SVG_VIEWPORT) {
            return Err("SVG viewport must have whole-pixel dimensions in 1..8192".into());
        }
        Ok(value as u32)
    };
    let viewport = [dimension("width", 2)?, dimension("height", 3)?];
    let aspect = aspect::Aspect::parse(
        root.attribute("preserveAspectRatio")
            .unwrap_or("xMidYMid meet"),
    )?;
    let Some(v) = view else {
        return Ok((viewport, IDENTITY));
    };
    let matrix = aspect.transform(viewport, [v[0], v[1], v[2], v[3]])?;
    Ok((viewport, matrix))
}

fn multiply(l: Matrix, r: Matrix) -> Result<Matrix> {
    let result = [
        l[0] * r[0] + l[2] * r[1],
        l[1] * r[0] + l[3] * r[1],
        l[0] * r[2] + l[2] * r[3],
        l[1] * r[2] + l[3] * r[3],
        l[0] * r[4] + l[2] * r[5] + l[4],
        l[1] * r[4] + l[3] * r[5] + l[5],
    ];
    for v in result {
        bounded(v)?;
    }
    Ok(result)
}
fn transform(text: &str) -> Result<Matrix> {
    use svgtypes::TransformListToken as T;
    let mut matrix = IDENTITY;
    for (i, token) in svgtypes::TransformListParser::from(text.trim()).enumerate() {
        if i >= 128 {
            return Err("SVG transform list is too long".into());
        }
        let next = match token.map_err(|_| "Invalid SVG transform")? {
            T::Matrix { a, b, c, d, e, f } => [a, b, c, d, e, f],
            T::Translate { tx, ty } => [1.0, 0.0, 0.0, 1.0, tx, ty],
            T::Scale { sx, sy } => [sx, 0.0, 0.0, sy, 0.0, 0.0],
            T::Rotate { angle } => {
                let (s, c) = bounded(angle)?.to_radians().sin_cos();
                [c, s, -s, c, 0.0, 0.0]
            }
            T::SkewX { angle } => [1.0, 0.0, bounded(angle)?.to_radians().tan(), 1.0, 0.0, 0.0],
            T::SkewY { angle } => [1.0, bounded(angle)?.to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
        };
        for v in next {
            bounded(v)?;
        }
        matrix = multiply(matrix, next)?;
    }
    Ok(matrix)
}

fn parsed_path(data: &str) -> Result<Vec<SvgCommand>> {
    // Validate raw input before any curve expansion. Arcs are converted through
    // our bounded adapter, including SVG's omitted coincident-endpoint case.
    let mut has_arcs = false;
    for (i, segment) in PathParser::from(data).enumerate() {
        if i >= MAX_SVG_COMMANDS {
            return Err("SVG path has too many commands".into());
        }
        use PathSegment as P;
        let segment = segment.map_err(|_| "Invalid SVG path")?;
        let values: &[f64] = match &segment {
            P::MoveTo { x, y, .. } | P::LineTo { x, y, .. } | P::SmoothQuadratic { x, y, .. } => {
                &[*x, *y]
            }
            P::HorizontalLineTo { x, .. } => &[*x],
            P::VerticalLineTo { y, .. } => &[*y],
            P::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
                ..
            } => &[*x1, *y1, *x2, *y2, *x, *y],
            P::SmoothCurveTo { x2, y2, x, y, .. } => &[*x2, *y2, *x, *y],
            P::Quadratic { x1, y1, x, y, .. } => &[*x1, *y1, *x, *y],
            P::EllipticalArc {
                rx,
                ry,
                x_axis_rotation,
                x,
                y,
                ..
            } => {
                has_arcs = true;
                &[*rx, *ry, *x_axis_rotation, *x, *y]
            }
            P::ClosePath { .. } => &[],
        };
        for &v in values {
            bounded(v)?;
        }
    }
    let normalized = has_arcs.then(|| arcs::normalize(data)).transpose()?;
    let data = normalized.as_deref().unwrap_or(data);
    let mut path = Vec::new();
    for command in SimplifyingPathParser::from(data) {
        if path.len() >= MAX_SVG_COMMANDS {
            return Err("SVG path has too many commands".into());
        }
        let point = |x, y| -> Result<[f64; 2]> { Ok([bounded(x)?, bounded(y)?]) };
        path.push(match command.map_err(|_| "Invalid SVG path")? {
            SimplePathSegment::MoveTo { x, y } => SvgCommand::Move(point(x, y)?),
            SimplePathSegment::LineTo { x, y } => SvgCommand::Line(point(x, y)?),
            SimplePathSegment::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => SvgCommand::Cubic(point(x1, y1)?, point(x2, y2)?, point(x, y)?),
            SimplePathSegment::Quadratic { x1, y1, x, y } => {
                SvgCommand::Quad(point(x1, y1)?, point(x, y)?)
            }
            SimplePathSegment::ClosePath => SvgCommand::Close,
        });
    }
    Ok(path)
}

fn geometry(node: Node<'_, '_>) -> Result<Vec<SvgCommand>> {
    use SvgCommand::{Close, Cubic, Line, Move};
    let tag = node.tag_name().name();
    match tag {
        "path" => parsed_path(node.attribute("d").unwrap_or("")),
        "line" => Ok(vec![
            Move([attr(node, "x1", 0.0)?, attr(node, "y1", 0.0)?]),
            Line([attr(node, "x2", 0.0)?, attr(node, "y2", 0.0)?]),
        ]),
        "polyline" | "polygon" => {
            let text = node.attribute("points").unwrap_or("").trim();
            // PointsParser stops silently at invalid tails and ignores an odd coordinate.
            // Validate the entire syntax and pairing separately first.
            let values = numbers(text, MAX_SVG_COMMANDS * 2)?;
            if !values.len().is_multiple_of(2) {
                return Err("SVG points require coordinate pairs".into());
            }
            let mut path = Vec::new();
            for (i, (x, y)) in svgtypes::PointsParser::from(text).enumerate() {
                path.push(if i == 0 { Move([x, y]) } else { Line([x, y]) });
            }
            if path.len() * 2 != values.len() {
                return Err("Invalid SVG points".into());
            }
            if tag == "polygon" && !path.is_empty() {
                path.push(Close);
            }
            Ok(path)
        }
        "rect" => {
            let (x, y, w, h) = (
                attr(node, "x", 0.0)?,
                attr(node, "y", 0.0)?,
                attr(node, "width", 0.0)?,
                attr(node, "height", 0.0)?,
            );
            nonnegative(w)?;
            nonnegative(h)?;
            let mut rx = node.attribute("rx").map(length).transpose()?;
            let mut ry = node.attribute("ry").map(length).transpose()?;
            if rx.is_none() {
                rx = ry;
            }
            if ry.is_none() {
                ry = rx;
            }
            let (rx, ry) = (rx.unwrap_or(0.0), ry.unwrap_or(0.0));
            nonnegative(rx)?;
            nonnegative(ry)?;
            if w == 0.0 || h == 0.0 {
                return Ok(Vec::new());
            }
            let (rx, ry) = (rx.min(w / 2.0), ry.min(h / 2.0));
            if rx == 0.0 || ry == 0.0 {
                return Ok(vec![
                    Move([x, y]),
                    Line([x + w, y]),
                    Line([x + w, y + h]),
                    Line([x, y + h]),
                    Close,
                ]);
            }
            let (kx, ky) = (rx * KAPPA, ry * KAPPA);
            Ok(vec![
                Move([x + rx, y]),
                Line([x + w - rx, y]),
                Cubic([x + w - rx + kx, y], [x + w, y + ry - ky], [x + w, y + ry]),
                Line([x + w, y + h - ry]),
                Cubic(
                    [x + w, y + h - ry + ky],
                    [x + w - rx + kx, y + h],
                    [x + w - rx, y + h],
                ),
                Line([x + rx, y + h]),
                Cubic([x + rx - kx, y + h], [x, y + h - ry + ky], [x, y + h - ry]),
                Line([x, y + ry]),
                Cubic([x, y + ry - ky], [x + rx - kx, y], [x + rx, y]),
                Close,
            ])
        }
        "circle" | "ellipse" => {
            let (cx, cy) = (attr(node, "cx", 0.0)?, attr(node, "cy", 0.0)?);
            let rx = attr(node, if tag == "circle" { "r" } else { "rx" }, 0.0)?;
            let ry = if tag == "circle" {
                rx
            } else {
                attr(node, "ry", 0.0)?
            };
            nonnegative(rx)?;
            nonnegative(ry)?;
            if rx == 0.0 || ry == 0.0 {
                return Ok(Vec::new());
            }
            let (kx, ky) = (rx * KAPPA, ry * KAPPA);
            Ok(vec![
                Move([cx + rx, cy]),
                Cubic([cx + rx, cy + ky], [cx + kx, cy + ry], [cx, cy + ry]),
                Cubic([cx - kx, cy + ry], [cx - rx, cy + ky], [cx - rx, cy]),
                Cubic([cx - rx, cy - ky], [cx - kx, cy - ry], [cx, cy - ry]),
                Cubic([cx + kx, cy - ry], [cx + rx, cy - ky], [cx + rx, cy]),
                Close,
            ])
        }
        _ => Err("Unsupported SVG geometry".into()),
    }
}
// Standard four-cubic ellipse approximation; retained as vectors at every raster scale.
const KAPPA: f64 = 0.552_284_749_830_793_6;

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(s: &str) -> Result<SvgArtwork> {
        parse_svg("fixture", s.as_bytes())
    }

    #[test]
    fn inherited_paints_inline_precedence_and_viewbox_transform() {
        let a = parse(r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="10 20 100 100"><g fill="red" color="blue" transform="translate(10 0)"><path d="M10 20 l20 0 q10 10 0 20z" fill="green" style="fill:currentColor;fill-opacity:0.5;stroke:#123456;stroke-width:2"/></g></svg>"##).unwrap();
        assert_eq!(a.viewport, [200, 100]);
        assert_eq!(a.shapes[0].transform, [1.0, 0.0, 0.0, 1.0, 50.0, -20.0]);
        let fill = a.shapes[0].fill.unwrap();
        assert_eq!(fill.paint.original, [0, 0, 255, 255]);
        assert_eq!(fill.paint.opacity, 0.5);
        assert_eq!(a.shapes[0].path[1], SvgCommand::Line([30.0, 20.0]));
        assert_eq!(
            a.shapes[0].stroke.unwrap().paint.original,
            [0x12, 0x34, 0x56, 255]
        );
        let none = parse(r#"<svg width="200" height="100" viewBox="10 20 100 100" preserveAspectRatio="none"><rect width="10" height="10"/></svg>"#).unwrap();
        assert_eq!(none.shapes[0].transform, [2.0, 0.0, 0.0, 1.0, -20.0, -20.0]);
    }

    #[test]
    fn primitives_and_full_points_validation() {
        let a = parse(r#"<svg viewBox="0 0 100 100"><rect x="1" y="2" width="30" height="20" rx="5"/><circle cx="40" cy="40" r="10"/><ellipse rx="10" ry="20"/><line x2="20" y2="30" stroke="black"/><polyline points="1,2 3,4"/><polygon points="1 2 3 4 5 6"/></svg>"#).unwrap();
        assert_eq!(a.shapes.len(), 6);
        assert!(matches!(a.shapes[0].path[2], SvgCommand::Cubic(..)));
        for points in ["1 2 3", "1 2 garbage", "1 2 3 4x"] {
            assert!(
                parse(&format!(
                    r#"<svg width="10" height="10"><polygon points="{points}"/></svg>"#
                ))
                .is_err()
            );
        }
    }

    #[test]
    fn resources_unsupported_semantics_and_extreme_paths_refuse() {
        for body in [
            r#"<image href="file:///secret.png"/>"#,
            r##"<use href="#x"/>"##,
            r#"<text>text</text>"#,
            r#"<rect width="2" height="2" fill="url(http://example/a)"/>"#,
            r#"<g opacity="0.5"><g opacity="0.5"><rect width="2" height="2"/></g></g>"#,
            r#"<rect width="2" height="2" style="filter:blur(2px)"/>"#,
            r#"<path d="M0 0 l1e300 0"/>"#,
            r#"<path d="M1000000 0 l1000000 0"/>"#,
            r#"<path d="M0 0 L2 2 junk"/>"#,
        ] {
            assert!(
                parse(&format!(r#"<svg width="10" height="10">{body}</svg>"#)).is_err(),
                "{body}"
            );
        }
        assert!(parse(r#"<!DOCTYPE svg [<!ENTITY x SYSTEM "file:///secret">]><svg width="10" height="10">&x;</svg>"#).is_err());
        assert!(parse_svg("fixture", &[0xff]).is_err());
        assert!(parse_svg("fixture", &vec![b' '; MAX_SVG_BYTES + 1]).is_err());
        let nested = format!(
            r#"<svg width="10" height="10">{}<rect width="1" height="1"/>{}</svg>"#,
            "<g>".repeat(34),
            "</g>".repeat(34)
        );
        assert!(parse(&nested).is_err());
    }
}
