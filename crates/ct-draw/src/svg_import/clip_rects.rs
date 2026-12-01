//! One local user-space rectangle per referencing basic leaf; no resource runtime.
use super::{Node, Result, SvgClipRect, length};
use std::collections::HashMap;

mod axis_transform;

pub(super) struct Definitions<'a> {
    rectangles: HashMap<&'a str, [f64; 4]>,
}

impl<'a> Definitions<'a> {
    pub(super) fn new(root: Node<'a, '_>) -> Result<Self> {
        let mut rectangles = HashMap::new();
        for node in root
            .descendants()
            .filter(|node| node.has_tag_name("clipPath"))
        {
            let parent = node.parent().ok_or("Missing SVG clipPath parent")?;
            if !parent.has_tag_name("defs") || parent.parent() != Some(root) {
                return Err("SVG clipPath must be directly inside root-level defs".into());
            }
            if node.tag_name().namespace() != root.tag_name().namespace() {
                return Err("Foreign SVG element namespaces are unsupported".into());
            }
            attributes(node, &["id", "clipPathUnits", "transform"])?;
            if node
                .attribute("clipPathUnits")
                .is_some_and(|units| units.trim() != "userSpaceOnUse")
            {
                return Err("SVG clipPath supports only userSpaceOnUse units".into());
            }
            let id = node
                .attribute("id")
                .ok_or("SVG clipPath needs an explicit ID")?;
            // The shared inventory already checks IDs across every source kind.
            let mut children = node.children().filter(Node::is_element);
            let rectangle = children
                .next()
                .ok_or("SVG clipPath needs exactly one rect")?;
            if children.next().is_some() || !rectangle.has_tag_name("rect") {
                return Err("SVG clipPath needs exactly one direct rect".into());
            }
            if node.children().any(nonempty_text) {
                return Err("SVG clipPath text is unsupported".into());
            }
            if rectangle.tag_name().namespace() != root.tag_name().namespace() {
                return Err("Foreign SVG element namespaces are unsupported".into());
            }
            attributes(rectangle, &["x", "y", "width", "height", "transform"])?;
            if rectangle
                .children()
                .any(|child| child.is_element() || nonempty_text(child))
            {
                return Err("SVG clipPath rect content is unsupported".into());
            }
            let position = |key| rectangle.attribute(key).map_or(Ok(0.0), length);
            let dimension = |key| {
                length(
                    rectangle
                        .attribute(key)
                        .ok_or("SVG clipPath rect needs width and height")?,
                )
            };
            let rect = [
                position("x")?,
                position("y")?,
                dimension("width")?,
                dimension("height")?,
            ];
            // No intermediate clipping occurs: the child rectangle maps through
            // clipPath * rect into the referencing leaf's local coordinates.
            let rect = axis_transform::bake(
                rect,
                node.attribute("transform"),
                rectangle.attribute("transform"),
            )?;
            rectangles.insert(id, rect);
        }
        // Definition storage is bounded by the unchanged XML/source limits.
        Ok(Self { rectangles })
    }

    pub(super) fn resolve(&self, value: &str) -> Result<Option<[f64; 4]>> {
        let value = value.trim();
        if value == "none" {
            return Ok(None);
        }
        let id = value
            .strip_prefix("url(#")
            .and_then(|value| value.strip_suffix(')'))
            .ok_or("SVG clip-path requires literal url(#id) or none")?;
        if id.is_empty()
            || id.chars().any(|c| c.is_whitespace() || c.is_control())
            || id.contains(['#', '%', '(', ')', '\'', '"', '\\'])
        {
            return Err("SVG clip-path requires literal url(#id) without URI escapes".into());
        }
        self.rectangles
            .get(id)
            .copied()
            .map(Some)
            .ok_or_else(|| format!("Missing or unsupported SVG clipPath target: {id}"))
    }
}

pub(super) fn is_basic(tag: &str) -> bool {
    matches!(
        tag,
        "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon"
    )
}

fn attributes(node: Node<'_, '_>, allowed: &[&str]) -> Result<()> {
    if node
        .attributes()
        .any(|attribute| attribute.namespace().is_some() || !allowed.contains(&attribute.name()))
    {
        return Err("Unsupported SVG clipPath or clip rectangle attribute".into());
    }
    Ok(())
}

fn nonempty_text(node: Node<'_, '_>) -> bool {
    node.is_text() && !node.text().unwrap_or("").trim().is_empty()
}

#[cfg(test)]
#[path = "clip_rects/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "clip_rects/axis_transform_tests.rs"]
mod axis_transform_tests;

#[cfg(test)]
#[path = "clip_rects/child_transform_tests.rs"]
mod child_transform_tests;
