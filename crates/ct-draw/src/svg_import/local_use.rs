//! Same-document references only. The renderer never receives a resource link.
use super::{MAX_DEPTH, Node, Result, clip_rects, gradients};
use roxmltree::{Attribute, NodeId};
use std::collections::{HashMap, HashSet};

const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
const MAX_VISITS: usize = 16_384;
const MAX_ATTRIBUTE_WORK: usize = 16 * 1024 * 1024;

pub(super) fn is_href(attribute: Attribute<'_, '_>) -> bool {
    attribute.name() == "href" && matches!(attribute.namespace(), None | Some(XLINK_NS))
}

pub(super) struct References<'a, 'input> {
    targets: HashMap<NodeId, Node<'a, 'input>>,
    pub(super) gradients: gradients::Definitions<'a>,
    pub(super) clip_rects: clip_rects::Definitions<'a>,
}

impl<'a, 'input> References<'a, 'input> {
    pub(super) fn new(root: Node<'a, 'input>) -> Result<Self> {
        let mut ids = HashMap::new();
        for node in root.descendants().filter(Node::is_element) {
            if let Some(id) = node.attribute("id") {
                if id.is_empty() || id.chars().any(char::is_whitespace) {
                    return Err("SVG IDs must be nonempty and contain no whitespace".into());
                }
                if ids.insert(id, node).is_some() {
                    return Err(format!("Duplicate SVG ID: {id}"));
                }
            }
        }
        let mut targets = HashMap::new();
        for node in root.descendants().filter(|n| n.has_tag_name("use")) {
            let mut reference = None;
            for attribute in node.attributes().filter(|a| is_href(*a)) {
                let href = attribute.value();
                let id = href
                    .strip_prefix('#')
                    .ok_or("SVG use requires a local #id")?;
                if id.is_empty()
                    || id.chars().any(|c| c.is_whitespace() || c.is_control())
                    || id.contains(['#', '%'])
                {
                    return Err("SVG use requires a literal #id without URI escapes".into());
                }
                if reference.is_some_and(|previous| previous != id) {
                    return Err("SVG href and XLink href must identify the same element".into());
                }
                reference = Some(id);
            }
            let id = reference.ok_or("SVG use requires a local #id")?;
            let target = *ids
                .get(id)
                .ok_or_else(|| format!("Missing SVG use target: {id}"))?;
            targets.insert(node.id(), target);
        }
        let references = Self {
            targets,
            gradients: gradients::Definitions::new(root)?,
            clip_rects: clip_rects::Definitions::new(root)?,
        };
        // Check even unused definitions, without recursively expanding a DAG.
        let mut marks = HashMap::new();
        for node in root.descendants().filter(Node::is_element) {
            references.height(node, 0, &mut marks)?;
        }
        for target in references.targets.values() {
            if !matches!(
                target.tag_name().name(),
                "g" | "path"
                    | "rect"
                    | "circle"
                    | "ellipse"
                    | "line"
                    | "polyline"
                    | "polygon"
                    | "symbol"
            ) {
                return Err("SVG use targets must be basic geometry, groups or symbols".into());
            }
        }
        Ok(references)
    }

    pub(super) fn target(&self, node: Node<'a, 'input>) -> Option<Node<'a, 'input>> {
        self.targets.get(&node.id()).copied()
    }

    fn height(
        &self,
        node: Node<'a, 'input>,
        depth: usize,
        marks: &mut HashMap<NodeId, Mark>,
    ) -> Result<usize> {
        if depth > MAX_DEPTH {
            return Err("SVG expanded nesting exceeds 32 levels".into());
        }
        match marks.get(&node.id()) {
            Some(Mark::Visiting) => return Err("Cyclic SVG use reference".into()),
            Some(Mark::Complete(height)) => {
                if depth + height > MAX_DEPTH {
                    return Err("SVG expanded nesting exceeds 32 levels".into());
                }
                return Ok(*height);
            }
            None => {}
        }
        marks.insert(node.id(), Mark::Visiting);
        let mut height = 0;
        // A defs subtree does not become visible when its containing group is
        // instanced. Its own targets are checked separately by the outer loop.
        if !node.has_tag_name("defs") {
            for child in node
                .children()
                .filter(Node::is_element)
                .chain(self.target(node))
            {
                height = height.max(1 + self.height(child, depth + 1, marks)?);
            }
        }
        marks.insert(node.id(), Mark::Complete(height));
        Ok(height)
    }
}

enum Mark {
    Visiting,
    Complete(usize),
}

/// Bounds both emitted data and work on empty or unpainted reference trees.
pub(super) struct Work<'r, 'a, 'input> {
    pub(super) references: &'r References<'a, 'input>,
    pub(super) expand: bool,
    pub(super) commands: usize,
    visits: usize,
    attribute_work: usize,
    pub(super) opacity_states: HashSet<(NodeId, u64, bool, bool, usize)>,
}

impl<'r, 'a, 'input> Work<'r, 'a, 'input> {
    pub(super) fn new(references: &'r References<'a, 'input>, expand: bool) -> Self {
        Self {
            references,
            expand,
            commands: 0,
            visits: 0,
            attribute_work: 0,
            opacity_states: HashSet::new(),
        }
    }

    pub(super) fn enter(&mut self, node: Node<'a, 'input>) -> Result<()> {
        self.visits += 1;
        if self.visits > MAX_VISITS {
            return Err("SVG reference expansion exceeds 16384 element visits".into());
        }
        // Inline styles and path data can be large even on one repeatedly used
        // empty/unpainted element. Charge their bytes before parsing them again.
        self.attribute_work += node.attributes().map(|a| a.value().len()).sum::<usize>();
        if self.attribute_work > MAX_ATTRIBUTE_WORK {
            return Err("SVG reference expansion exceeds the attribute work limit".into());
        }
        Ok(())
    }
}
