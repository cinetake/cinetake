//! Cap XML complexity before tree construction, including namespace declarations.
//! roxmltree checks duplicate attributes quadratically (CVE-2026-92987).
use quick_xml::{Reader, events::Event};

const MAX_ATTRIBUTES: usize = 48;
const MAX_DEPTH: usize = 32;
const MAX_ELEMENTS: usize = 4096;

pub(crate) fn check(text: &str) -> Result<(), String> {
    let mut reader = Reader::from_str(text);
    let mut depth = 0usize;
    let mut elements = 0usize;
    loop {
        let event = reader
            .read_event()
            .map_err(|e| format!("Invalid SVG XML: {e}"))?;
        let opens = matches!(event, Event::Start(_));
        match event {
            Event::Start(tag) | Event::Empty(tag) => {
                elements += 1;
                if depth >= MAX_DEPTH || elements > MAX_ELEMENTS {
                    return Err("SVG exceeds the XML complexity limit".into());
                }
                // Count all raw attributes once. The tree parser checks duplicates
                // and namespaces after this per-element bound has been established.
                for (i, attribute) in tag.attributes().with_checks(false).enumerate() {
                    if i >= MAX_ATTRIBUTES {
                        return Err("SVG has too many attributes on one element".into());
                    }
                    attribute.map_err(|e| format!("Invalid SVG attribute: {e}"))?;
                }
                depth += usize::from(opens);
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            Event::DocType(_) => {
                return Err("SVG document types and entities are unsupported".into());
            }
            Event::PI(_) => return Err("SVG processing instructions are unsupported".into()),
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::svg_import::parse_svg;

    #[test]
    fn attribute_and_namespace_flood_is_refused_before_tree_parsing() {
        let declarations: String = (0..1000)
            .map(|i| format!(" xmlns:p{i}=\"urn:namespace:{i}\""))
            .collect();
        let svg = format!(
            "<svg width=\"16\" height=\"16\"{declarations}><rect width=\"12\" height=\"12\"/></svg>"
        );
        assert!(
            parse_svg("Artwork", svg.as_bytes())
                .unwrap_err()
                .contains("too many attributes")
        );
    }
}
