use super::{MAX_DEPTH, Node, Result, local_use, number};

pub(super) fn value(text: &str) -> Result<f64> {
    let value = if let Some(percent) = text.trim().strip_suffix('%') {
        // CSS Color4 maps literal percentages to numbers; CSS Syntax3 makes
        // the percent sign part of the adjacent numeric token, not a unit after
        // whitespace. Keep the original bounded numeric path for all other input.
        if !percentage_number(percent) {
            return Err("Invalid SVG object opacity percentage".into());
        }
        number(percent)? / 100.0
    } else {
        number(text)?
    };
    let value = value.clamp(0.0, 1.0);
    Ok(if value == 0.0 { 0.0 } else { value })
}

pub(super) fn percentage_number(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    if bytes
        .get(at)
        .is_some_and(|byte| matches!(*byte, b'+' | b'-'))
    {
        at += 1;
    }
    let start = at;
    while bytes.get(at).is_some_and(u8::is_ascii_digit) {
        at += 1;
    }
    let integer_digits = at - start;
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        let start = at;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        if at == start {
            return false;
        }
    } else if integer_digits == 0 {
        return false;
    }
    if bytes
        .get(at)
        .is_some_and(|byte| matches!(*byte, b'e' | b'E'))
    {
        at += 1;
        if bytes
            .get(at)
            .is_some_and(|byte| matches!(*byte, b'+' | b'-'))
        {
            at += 1;
        }
        let start = at;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        if at == start {
            return false;
        }
    }
    at == bytes.len()
}

fn own(node: Node<'_, '_>, parent: f64) -> Result<f64> {
    let parse = |text: &str| {
        if text.trim() == "inherit" {
            Ok(parent)
        } else {
            value(text.trim())
        }
    };
    let mut opacity = node.attribute("opacity").map_or(Ok(1.0), parse)?;
    if let Some(style) = node.attribute("style") {
        for declaration in style.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let (key, text) = declaration
                .split_once(':')
                .ok_or("Invalid SVG inline style")?;
            if key.trim() == "opacity" {
                opacity = parse(text)?;
            }
        }
    }
    Ok(opacity)
}

pub(super) fn reference<'a, 'input>(
    node: Node<'a, 'input>,
    parent: f64,
    active: bool,
    instance: bool,
    depth: usize,
    work: &mut local_use::Work<'_, 'a, 'input>,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err("SVG nesting exceeds 32 levels".into());
    }
    let tag = node.tag_name().name();
    // These children do not paint inside this instance. The ordinary first
    // source pass validates every such definition in its own structural scope.
    if tag == "defs" || (tag == "symbol" && !instance) {
        return Ok(());
    }
    let key = (node.id(), parent.to_bits(), active, instance, depth);
    if work.opacity_states.contains(&key) {
        return Ok(());
    }
    // Every unique node/state/depth charges the existing 16384 visit and 16MiB
    // attribute-work budgets. Completed states are reused in convergent DAGs.
    work.enter(node)?;
    let opacity = own(node, parent)?;
    let nonopaque = !matches!(tag, "defs" | "title" | "desc") && opacity < 1.0;
    if active && nonopaque {
        return Err("Nested nonopaque SVG opacity is unsupported".into());
    }
    let active = active || nonopaque;
    if let Some(target) = work.references.target(node) {
        reference(target, opacity, active, true, depth + 1, work)?;
    }
    for child in node.children().filter(Node::is_element) {
        reference(child, opacity, active, false, depth + 1, work)?;
    }
    work.opacity_states.insert(key);
    Ok(())
}
