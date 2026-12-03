//! Pure-Rust XML (`roxmltree`) and HTML5 (`html5ever`) DOM parser (`C12`).

#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::cell::RefCell;

use html5ever::interface::tree_builder::{ElemName, ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::{parse_document, Attribute, ParseOpts, QualName};
use markup5ever::{LocalName, Namespace};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomNodeKind {
    Element {
        name: String,
        attrs: Vec<(String, String)>,
    },
    Text(String),
    Comment(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomNode {
    pub kind: DomNodeKind,
    pub children: Vec<DomNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomDocument {
    pub children: Vec<DomNode>,
}

fn is_blank_ws(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
}

fn convert_roxml_node(node: roxmltree::Node<'_, '_>, strip_blanks: bool) -> Option<DomNode> {
    match node.node_type() {
        roxmltree::NodeType::Element => {
            let attrs = node
                .attributes()
                .map(|a| (a.name().to_string(), a.value().to_string()))
                .collect();
            let mut children = Vec::new();
            for child in node.children() {
                if let Some(c) = convert_roxml_node(child, strip_blanks) {
                    children.push(c);
                }
            }
            Some(DomNode {
                kind: DomNodeKind::Element {
                    name: node.tag_name().name().to_string(),
                    attrs,
                },
                children,
            })
        }
        roxmltree::NodeType::Text => {
            let text = node.text().unwrap_or("");
            if text.is_empty() || (strip_blanks && is_blank_ws(text)) {
                None
            } else {
                Some(DomNode {
                    kind: DomNodeKind::Text(text.to_string()),
                    children: Vec::new(),
                })
            }
        }
        roxmltree::NodeType::Comment => {
            let text = node.text().unwrap_or("");
            Some(DomNode {
                kind: DomNodeKind::Comment(text.to_string()),
                children: Vec::new(),
            })
        }
        roxmltree::NodeType::Root | roxmltree::NodeType::PI => None,
    }
}

/// Parse UTF-8 XML bytes cleanly; returns `None` on empty or malformed XML.
pub fn parse_xml_bytes(bytes: &[u8], strip_blanks: bool) -> Option<DomDocument> {
    if bytes.is_empty() {
        return None;
    }
    let text = core::str::from_utf8(bytes).ok()?;
    let doc = roxmltree::Document::parse(text).ok()?;
    let mut children = Vec::new();
    for child in doc.root().children() {
        if let Some(node) = convert_roxml_node(child, strip_blanks) {
            children.push(node);
        }
    }
    if children.is_empty() {
        None
    } else {
        Some(DomDocument { children })
    }
}

#[derive(Debug, Clone)]
enum ArenaNodeKind {
    Document,
    Doctype,
    Element(QualName, Vec<(String, String)>),
    Text(String),
    Comment(String),
    Pi,
}

#[derive(Debug, Clone)]
struct ArenaNode {
    kind: ArenaNodeKind,
    parent: Option<usize>,
    children: Vec<usize>,
}

#[derive(Debug)]
struct SinkElemName(QualName);

impl ElemName for SinkElemName {
    fn ns(&self) -> &Namespace {
        &self.0.ns
    }

    fn local_name(&self) -> &LocalName {
        &self.0.local
    }
}

struct HtmlArena {
    nodes: Vec<ArenaNode>,
}

impl HtmlArena {
    fn new() -> Self {
        Self {
            nodes: vec![ArenaNode {
                kind: ArenaNodeKind::Document,
                parent: None,
                children: Vec::new(),
            }],
        }
    }

    fn alloc(&mut self, kind: ArenaNodeKind) -> usize {
        let id = self.nodes.len();
        self.nodes.push(ArenaNode {
            kind,
            parent: None,
            children: Vec::new(),
        });
        id
    }

    fn detach(&mut self, id: usize) {
        if let Some(parent_id) = self.nodes[id].parent.take() {
            self.nodes[parent_id].children.retain(|&c| c != id);
        }
    }
}

struct HtmlSink {
    arena: RefCell<HtmlArena>,
}

impl HtmlSink {
    fn new() -> Self {
        Self {
            arena: RefCell::new(HtmlArena::new()),
        }
    }
}

impl TreeSink for HtmlSink {
    type Handle = usize;
    type Output = HtmlArena;
    type ElemName<'a>
        = SinkElemName
    where
        Self: 'a;

    fn finish(self) -> Self::Output {
        self.arena.into_inner()
    }

    fn parse_error(&self, _msg: Cow<'static, str>) {}

    fn get_document(&self) -> Self::Handle {
        0
    }

    fn elem_name<'a>(&'a self, target: &'a Self::Handle) -> Self::ElemName<'a> {
        let arena = self.arena.borrow();
        match &arena.nodes[*target].kind {
            ArenaNodeKind::Element(qname, _) => SinkElemName(qname.clone()),
            _ => panic!("elem_name called on non-element handle"),
        }
    }

    fn create_element(
        &self,
        name: QualName,
        attrs: Vec<Attribute>,
        _flags: ElementFlags,
    ) -> Self::Handle {
        let pairs = attrs
            .into_iter()
            .map(|a| (a.name.local.to_string(), a.value.to_string()))
            .collect();
        self.arena
            .borrow_mut()
            .alloc(ArenaNodeKind::Element(name, pairs))
    }

    fn create_comment(&self, text: StrTendril) -> Self::Handle {
        self.arena
            .borrow_mut()
            .alloc(ArenaNodeKind::Comment(text.to_string()))
    }

    fn create_pi(&self, _target: StrTendril, _data: StrTendril) -> Self::Handle {
        self.arena.borrow_mut().alloc(ArenaNodeKind::Pi)
    }

    fn append(&self, parent: &Self::Handle, child: NodeOrText<Self::Handle>) {
        let mut arena = self.arena.borrow_mut();
        match child {
            NodeOrText::AppendNode(child_id) => {
                arena.detach(child_id);
                arena.nodes[child_id].parent = Some(*parent);
                arena.nodes[*parent].children.push(child_id);
            }
            NodeOrText::AppendText(text) => {
                if let Some(&last_id) = arena.nodes[*parent].children.last() {
                    if let ArenaNodeKind::Text(ref mut existing) = arena.nodes[last_id].kind {
                        existing.push_str(&text);
                        return;
                    }
                }
                let text_id = arena.alloc(ArenaNodeKind::Text(text.to_string()));
                arena.nodes[text_id].parent = Some(*parent);
                arena.nodes[*parent].children.push(text_id);
            }
        }
    }

    fn append_based_on_parent_node(
        &self,
        element: &Self::Handle,
        prev_element: &Self::Handle,
        child: NodeOrText<Self::Handle>,
    ) {
        let has_parent = self.arena.borrow().nodes[*element].parent.is_some();
        if has_parent {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
    }

    fn append_doctype_to_document(
        &self,
        _name: StrTendril,
        _public_id: StrTendril,
        _system_id: StrTendril,
    ) {
        let mut arena = self.arena.borrow_mut();
        let id = arena.alloc(ArenaNodeKind::Doctype);
        arena.nodes[id].parent = Some(0);
        arena.nodes[0].children.push(id);
    }

    fn get_template_contents(&self, target: &Self::Handle) -> Self::Handle {
        *target
    }

    fn same_node(&self, x: &Self::Handle, y: &Self::Handle) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, _mode: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &Self::Handle, new_node: NodeOrText<Self::Handle>) {
        let mut arena = self.arena.borrow_mut();
        let Some(parent_id) = arena.nodes[*sibling].parent else {
            return;
        };
        let Some(pos) = arena.nodes[parent_id]
            .children
            .iter()
            .position(|&c| c == *sibling)
        else {
            return;
        };
        match new_node {
            NodeOrText::AppendNode(id) => {
                arena.detach(id);
                arena.nodes[id].parent = Some(parent_id);
                arena.nodes[parent_id].children.insert(pos, id);
            }
            NodeOrText::AppendText(text) => {
                if pos > 0 {
                    let prev_id = arena.nodes[parent_id].children[pos - 1];
                    if let ArenaNodeKind::Text(ref mut existing) = arena.nodes[prev_id].kind {
                        existing.push_str(&text);
                        return;
                    }
                }
                let text_id = arena.alloc(ArenaNodeKind::Text(text.to_string()));
                arena.nodes[text_id].parent = Some(parent_id);
                arena.nodes[parent_id].children.insert(pos, text_id);
            }
        }
    }

    fn add_attrs_if_missing(&self, target: &Self::Handle, attrs: Vec<Attribute>) {
        let mut arena = self.arena.borrow_mut();
        if let ArenaNodeKind::Element(_, ref mut existing) = arena.nodes[*target].kind {
            for attr in attrs {
                let name = attr.name.local.to_string();
                if !existing.iter().any(|(k, _)| *k == name) {
                    existing.push((name, attr.value.to_string()));
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &Self::Handle) {
        self.arena.borrow_mut().detach(*target);
    }

    fn reparent_children(&self, node: &Self::Handle, new_parent: &Self::Handle) {
        let mut arena = self.arena.borrow_mut();
        let kids = core::mem::take(&mut arena.nodes[*node].children);
        for kid in kids {
            arena.nodes[kid].parent = Some(*new_parent);
            arena.nodes[*new_parent].children.push(kid);
        }
    }
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

fn convert_html_node(
    arena: &HtmlArena,
    id: usize,
    strip_blanks: bool,
    has_explicit_head: bool,
) -> Option<DomNode> {
    match &arena.nodes[id].kind {
        ArenaNodeKind::Element(qname, attrs) => {
            let name = qname.local.to_string();
            let mut children = Vec::new();
            for &kid in &arena.nodes[id].children {
                if let Some(dom_kid) = convert_html_node(arena, kid, strip_blanks, has_explicit_head)
                {
                    children.push(dom_kid);
                }
            }
            // Omit implicit empty `<head>` synthesized by HTML5 parser unless `<head` was present.
            if name == "head" && !has_explicit_head && attrs.is_empty() && children.is_empty() {
                return None;
            }
            Some(DomNode {
                kind: DomNodeKind::Element {
                    name,
                    attrs: attrs.clone(),
                },
                children,
            })
        }
        ArenaNodeKind::Text(text) => {
            if text.is_empty() || (strip_blanks && is_blank_ws(text)) {
                None
            } else {
                Some(DomNode {
                    kind: DomNodeKind::Text(text.clone()),
                    children: Vec::new(),
                })
            }
        }
        ArenaNodeKind::Comment(text) => Some(DomNode {
            kind: DomNodeKind::Comment(text.clone()),
            children: Vec::new(),
        }),
        ArenaNodeKind::Document | ArenaNodeKind::Doctype | ArenaNodeKind::Pi => None,
    }
}

/// Parse HTML5 bytes cleanly with error recovery; returns `None` on empty input.
pub fn parse_html_bytes(bytes: &[u8], strip_blanks: bool) -> Option<DomDocument> {
    if bytes.is_empty() {
        return None;
    }
    let lossy = String::from_utf8_lossy(bytes);
    let has_explicit_head = contains_ci(&lossy, "<head");
    let parser = parse_document(HtmlSink::new(), ParseOpts::default());
    let arena = parser.from_utf8().one(bytes);
    let mut children = Vec::new();
    for &kid in &arena.nodes[0].children {
        if let Some(node) = convert_html_node(&arena, kid, strip_blanks, has_explicit_head) {
            children.push(node);
        }
    }
    if children.is_empty() {
        None
    } else {
        Some(DomDocument { children })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_and_html_dom_contracts() {
        let doc = parse_xml_bytes(br#"<root a="1"> <child>ok</child> </root>"#, true).expect("xml");
        assert_eq!(doc.children.len(), 1);
        match &doc.children[0].kind {
            DomNodeKind::Element { name, attrs } => {
                assert_eq!(name, "root");
                assert_eq!(attrs, &[("a".to_string(), "1".to_string())]);
            }
            other => panic!("unexpected root: {other:?}"),
        }
        assert!(parse_xml_bytes(b"", false).is_none());

        // Implicit empty `<head>` must be pruned unless `<head` appeared in input.
        let html_no_head = parse_html_bytes(b"<html><body><p>hi</p></body></html>", true).expect("html");
        let html_kids = &html_no_head.children[0].children;
        assert_eq!(html_kids.len(), 1);
        assert!(matches!(&html_kids[0].kind, DomNodeKind::Element { name, .. } if name == "body"));

        let html_with_head = parse_html_bytes(b"<html><head></head><body><p>hi</p></body></html>", true).expect("html2");
        assert_eq!(html_with_head.children[0].children.len(), 2);
    }
}
