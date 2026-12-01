use super::*;

fn parse(body: &str) -> Result<SvgArtwork> {
    parse_svg(
        "Local references",
        format!(r#"<svg width="100" height="100">{body}</svg>"#).as_bytes(),
    )
}

#[test]
fn instances_inherit_use_paints_and_apply_position_after_use_transform() {
    let source = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 50 50">
      <use href="#tile" x="3" y="4" transform="scale(2)" fill="blue" stroke="red" stroke-opacity="0.25"/>
      <g fill="red" transform="translate(80 90)"><defs fill="yellow" transform="translate(60 70)">
        <g id="tile" transform="translate(1 2)">
          <rect width="2" height="4"/>
          <path d="M0 0 L2 0 L2 2z" fill="green" stroke="none"/>
        </g>
      </defs></g>
      <use href="#tile" x="-1" y="5" color="#123456" style="fill:currentColor;fill-opacity:0.5"/>
    </svg>"##;
    let bytes = source.to_vec();
    let artwork = parse_svg("Local references", &bytes).unwrap();
    assert_eq!(
        bytes.as_slice(),
        source.as_slice(),
        "import never rewrites source bytes"
    );
    assert_eq!(artwork.shapes.len(), 4, "defs are not directly painted");
    let first = &artwork.shapes[0];
    assert_eq!(first.transform, [4.0, 0.0, 0.0, 4.0, 16.0, 24.0]);
    assert_eq!(first.fill.unwrap().paint.original, [0, 0, 255, 255]);
    assert_eq!(first.stroke.unwrap().paint.original, [255, 0, 0, 255]);
    assert_eq!(first.stroke.unwrap().paint.opacity, 0.25);
    assert_eq!(
        artwork.shapes[1].fill.unwrap().paint.original,
        [0, 128, 0, 255]
    );
    assert!(artwork.shapes[1].stroke.is_none());
    assert_eq!(artwork.shapes[2].transform, [2.0, 0.0, 0.0, 2.0, 0.0, 14.0]);
    assert_eq!(
        artwork.shapes[2].fill.unwrap().paint.original,
        [0x12, 0x34, 0x56, 255]
    );
    assert_eq!(artwork.shapes[2].fill.unwrap().paint.opacity, 0.5);
    assert_eq!(
        artwork.shapes[3].fill.unwrap().paint.original,
        [0, 128, 0, 255]
    );
    let mut edited = artwork.clone();
    edited.shapes[0].fill.as_mut().unwrap().paint.override_color = Some([1, 2, 3, 255]);
    assert_eq!(
        edited.shapes[2], artwork.shapes[2],
        "each instance has independent editable paints"
    );
}

#[test]
fn nested_group_instances_and_namespace_qualified_xlink_keep_paint_order() {
    let artwork = parse_svg("Local references", br##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:link="http://www.w3.org/1999/xlink" width="100" height="100">
      <defs><g id="pair"><use link:href="#dot" x="4"/><use href="#dot" x="8" fill="blue"/></g></defs>
      <use href="#pair" link:href="#pair" fill="red" y="2"/>
      <circle id="dot" cx="1" cy="1" r="1"/>
    </svg>"##).unwrap();
    assert_eq!(
        artwork.shapes.len(),
        3,
        "the referenced ordinary circle also paints in document order"
    );
    for (shape, offset, color) in [
        (&artwork.shapes[0], [4.0, 2.0], [255, 0, 0, 255]),
        (&artwork.shapes[1], [8.0, 2.0], [0, 0, 255, 255]),
        (&artwork.shapes[2], [0.0, 0.0], [0, 0, 0, 255]),
    ] {
        assert_eq!(shape.transform, [1.0, 0.0, 0.0, 1.0, offset[0], offset[1]]);
        assert_eq!(shape.fill.unwrap().paint.original, color);
    }
    assert_eq!(artwork.shapes[0].path, artwork.shapes[2].path);
}

#[test]
fn duplicate_missing_and_cyclic_references_refuse_even_when_unused() {
    for (body, expected) in [
        (
            r#"<defs><g id="a"/><rect id="a"/></defs>"#,
            "Duplicate SVG ID",
        ),
        (
            r##"<defs><g><use href="#absent"/></g></defs>"##,
            "Missing SVG use target",
        ),
        (
            r##"<defs><g id="a"><use href="#a"/></g></defs>"##,
            "Cyclic SVG use reference",
        ),
        (
            r##"<defs><g id="a"><use href="#b"/></g><g id="b"><use href="#a"/></g></defs>"##,
            "Cyclic SVG use reference",
        ),
        (
            r##"<use id="self" href="#self"/>"##,
            "Cyclic SVG use reference",
        ),
    ] {
        let error = parse(&format!(r#"{body}<rect width="1" height="1"/>"#)).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn local_reuse_does_not_admit_resources_or_unsupported_definition_semantics() {
    for body in [
        r#"<use href="other.svg#tile"/>"#,
        r#"<use href="file:///tile.svg#tile"/>"#,
        r#"<use href="https://example.invalid/tile.svg#tile"/>"#,
        r##"<g id="tile"/><use href="#%74ile"/>"##,
        r##"<g id="tile"/><use href=" #tile"/>"##,
        r##"<g id="tile"/><use xmlns:xlink="urn:wrong" xlink:href="#tile"/>"##,
        r##"<g id="tile"/><use xlink:href="#tile"/>"##,
        r##"<g id="a"/><g id="b"/><use xmlns:x="http://www.w3.org/1999/xlink" href="#a" x:href="#b"/>"##,
        r##"<g id="tile"/><use href="#tile" width="10"/>"##,
        r##"<g id="tile"/><use href="#tile" x="10%"/>"##,
        r##"<g id="tile"/><use href="#tile"><rect width="1" height="1"/></use>"##,
        r##"<defs><symbol id="tile" viewBox="0 0 10 10"/></defs><use href="#tile"/>"##,
        r##"<defs id="tile"/><use href="#tile"/>"##,
        r##"<use id="a" href="#tile"/><g id="tile"/><use href="#a"/>"##,
        r#"<defs><image href="file:///secret.png"/></defs>"#,
        r#"<defs><script>code</script></defs>"#,
        r#"<defs><g opacity="0.5"><g opacity="0.5"/></g></defs>"#,
        r#"<defs><rect width="1" height="1" fill="url(#paint)"/></defs>"#,
    ] {
        assert!(
            parse(&format!(r#"{body}<rect width="1" height="1"/>"#)).is_err(),
            "{body}"
        );
    }
}

#[test]
fn expanded_shapes_and_commands_share_the_existing_global_limits() {
    let uses = |count| r##"<use href="#tile"/>"##.repeat(count);
    let rectangle = r#"<defs><rect id="tile" width="1" height="1"/></defs>"#;
    assert_eq!(
        parse(&format!("{rectangle}{}", uses(512)))
            .unwrap()
            .shapes
            .len(),
        512
    );
    assert!(
        parse(&format!("{rectangle}{}", uses(513)))
            .unwrap_err()
            .contains("512 painted shapes")
    );
    let path = format!(
        r#"<defs><path id="tile" d="M0 0 {}"/></defs>"#,
        "L1 1 ".repeat(20)
    );
    assert_eq!(
        parse(&format!("{path}{}", uses(476))).unwrap().shapes.len(),
        476
    );
    assert!(
        parse(&format!("{path}{}", uses(477)))
            .unwrap_err()
            .contains("10000 path commands")
    );
}

#[test]
fn empty_expansions_cannot_bypass_reference_depth_visit_or_work_bounds() {
    let tree = |levels: usize, fanout: usize| {
        let mut definitions = String::from(r#"<defs><g id="n0"/>"#);
        for level in 1..=levels {
            definitions.push_str(&format!(r#"<g id="n{level}">"#));
            definitions.push_str(&format!(r##"<use href="#n{}"/>"##, level - 1).repeat(fanout));
            definitions.push_str("</g>");
        }
        format!(r##"{definitions}</defs><use href="#n{levels}"/><rect width="1" height="1"/>"##)
    };
    assert_eq!(parse(&tree(4, 2)).unwrap().shapes.len(), 1);
    assert!(
        parse(&tree(17, 1))
            .unwrap_err()
            .contains("expanded nesting")
    );
    assert!(parse(&tree(14, 2)).unwrap_err().contains("element visits"));
    let heavy = format!(
        r#"<defs><g id="tile" style="{}"/></defs>"#,
        ";".repeat(256 * 1024)
    );
    let artwork = format!(
        r##"{heavy}{}<rect width="1" height="1"/>"##,
        r##"<use href="#tile"/>"##.repeat(65)
    );
    assert!(
        parse(&artwork)
            .unwrap_err()
            .contains("attribute work limit")
    );
}
