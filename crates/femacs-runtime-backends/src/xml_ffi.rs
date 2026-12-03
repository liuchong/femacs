//! C-ABI `libxml2` compatibility layer backed by `xml.rs` (`roxmltree` + `html5ever`, `C12`).
//!
//! Exports `xmlCheckVersion`, `xmlReadMemory`, `htmlReadMemory`, `xmlDocGetRootElement`,
//! `xmlFreeDoc`, and `xmlCleanupParser` for `crates/lisp-vm/src/ported/src/xml.rs`.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::{c_char, c_int, c_void};
use std::ffi::CString;

use crate::xml::{parse_html_bytes, parse_xml_bytes, DomDocument, DomNode, DomNodeKind};

pub const XML_ELEMENT_NODE: c_int = 1;
pub const XML_TEXT_NODE: c_int = 3;
pub const XML_COMMENT_NODE: c_int = 8;
pub const XML_PARSE_NOBLANKS: c_int = 1 << 8;

#[repr(C)]
pub struct xmlNode {
    pub _private: *mut c_void,
    pub r#type: c_int,
    pub name: *const u8,
    pub children: *mut xmlNode,
    pub last: *mut xmlNode,
    pub parent: *mut xmlNode,
    pub next: *mut xmlNode,
    pub prev: *mut xmlNode,
    pub doc: *mut xmlDoc,
    pub ns: *mut c_void,
    pub content: *mut u8,
    pub properties: *mut xmlAttr,
    pub nsDef: *mut c_void,
    pub psvi: *mut c_void,
    pub line: u16,
    pub extra: u16,
}

#[repr(C)]
pub struct xmlAttr {
    pub _private: *mut c_void,
    pub r#type: c_int,
    pub name: *const u8,
    pub children: *mut xmlNode,
    pub last: *mut xmlNode,
    pub parent: *mut xmlNode,
    pub next: *mut xmlAttr,
    pub prev: *mut xmlAttr,
    pub doc: *mut xmlDoc,
    pub ns: *mut c_void,
    pub atype: c_int,
    pub psvi: *mut c_void,
}

#[repr(C)]
pub struct xmlDoc {
    pub _private: *mut c_void,
    pub r#type: c_int,
    pub name: *mut c_char,
    pub children: *mut xmlNode,
    pub last: *mut xmlNode,
    pub parent: *mut xmlNode,
    pub next: *mut xmlNode,
    pub prev: *mut xmlNode,
    pub doc: *mut xmlDoc,
    pub compression: c_int,
    pub standalone: c_int,
    pub intSubset: *mut c_void,
    pub extSubset: *mut c_void,
    pub oldNs: *mut c_void,
    pub version: *const u8,
    pub encoding: *const u8,
    pub ids: *mut c_void,
    pub refs: *mut c_void,
    pub URL: *const u8,
    pub charset: c_int,
    pub dict: *mut c_void,
    pub psvi: *mut c_void,
    pub parseFlags: c_int,
    pub properties: c_int,
}

fn cstring_sanitized(s: &str) -> CString {
    if !s.as_bytes().contains(&0) {
        // NUL-free validated above.
        CString::new(s).unwrap_or_default()
    } else {
        let filtered: Vec<u8> = s.bytes().filter(|&b| b != 0).collect();
        CString::new(filtered).unwrap_or_default()
    }
}

struct XmlDocArena {
    nodes: Vec<Box<xmlNode>>,
    attrs: Vec<Box<xmlAttr>>,
    strings: Vec<CString>,
    root_element: *mut xmlNode,
}

impl XmlDocArena {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            attrs: Vec::new(),
            strings: Vec::new(),
            root_element: core::ptr::null_mut(),
        }
    }

    fn alloc_str(&mut self, s: &str) -> *const u8 {
        let cstr = cstring_sanitized(s);
        let ptr = cstr.as_ptr().cast::<u8>();
        self.strings.push(cstr);
        ptr
    }

    fn alloc_node(&mut self, doc_ptr: *mut xmlDoc, node: &DomNode) -> *mut xmlNode {
        let mut cnode = Box::new(xmlNode {
            _private: core::ptr::null_mut(),
            r#type: match node.kind {
                DomNodeKind::Element { .. } => XML_ELEMENT_NODE,
                DomNodeKind::Text(_) => XML_TEXT_NODE,
                DomNodeKind::Comment(_) => XML_COMMENT_NODE,
            },
            name: core::ptr::null(),
            children: core::ptr::null_mut(),
            last: core::ptr::null_mut(),
            parent: core::ptr::null_mut(),
            next: core::ptr::null_mut(),
            prev: core::ptr::null_mut(),
            doc: doc_ptr,
            ns: core::ptr::null_mut(),
            content: core::ptr::null_mut(),
            properties: core::ptr::null_mut(),
            nsDef: core::ptr::null_mut(),
            psvi: core::ptr::null_mut(),
            line: 0,
            extra: 0,
        });

        match &node.kind {
            DomNodeKind::Element { name, attrs } => {
                cnode.name = self.alloc_str(name);
                let mut first_attr: *mut xmlAttr = core::ptr::null_mut();
                let mut prev_attr: *mut xmlAttr = core::ptr::null_mut();
                for (k, v) in attrs {
                    let val_c = self.alloc_str(v);
                    let mut val_node = Box::new(xmlNode {
                        _private: core::ptr::null_mut(),
                        r#type: XML_TEXT_NODE,
                        name: core::ptr::null(),
                        children: core::ptr::null_mut(),
                        last: core::ptr::null_mut(),
                        parent: core::ptr::null_mut(),
                        next: core::ptr::null_mut(),
                        prev: core::ptr::null_mut(),
                        doc: doc_ptr,
                        ns: core::ptr::null_mut(),
                        content: val_c.cast_mut(),
                        properties: core::ptr::null_mut(),
                        nsDef: core::ptr::null_mut(),
                        psvi: core::ptr::null_mut(),
                        line: 0,
                        extra: 0,
                    });
                    let val_ptr: *mut xmlNode = &mut *val_node;
                    self.nodes.push(val_node);

                    let key_c = self.alloc_str(k);
                    let mut cattr = Box::new(xmlAttr {
                        _private: core::ptr::null_mut(),
                        r#type: 2,
                        name: key_c,
                        children: val_ptr,
                        last: val_ptr,
                        parent: core::ptr::null_mut(),
                        next: core::ptr::null_mut(),
                        prev: prev_attr,
                        doc: doc_ptr,
                        ns: core::ptr::null_mut(),
                        atype: 0,
                        psvi: core::ptr::null_mut(),
                    });
                    let attr_ptr: *mut xmlAttr = &mut *cattr;
                    if first_attr.is_null() {
                        first_attr = attr_ptr;
                    }
                    if !prev_attr.is_null() {
                        // SAFETY: `prev_attr` points to a Box already stored inside `self.attrs`.
                        unsafe { (*prev_attr).next = attr_ptr };
                    }
                    prev_attr = attr_ptr;
                    self.attrs.push(cattr);
                }
                cnode.properties = first_attr;
            }
            DomNodeKind::Text(text) | DomNodeKind::Comment(text) => {
                cnode.content = self.alloc_str(text).cast_mut();
            }
        }

        let node_ptr: *mut xmlNode = &mut *cnode;
        self.nodes.push(cnode);

        let mut first_child: *mut xmlNode = core::ptr::null_mut();
        let mut prev_child: *mut xmlNode = core::ptr::null_mut();
        for kid in &node.children {
            let kid_ptr = self.alloc_node(doc_ptr, kid);
            // SAFETY: `kid_ptr` and `prev_child` point to Boxed nodes stored inside `self.nodes`.
            unsafe {
                (*kid_ptr).parent = node_ptr;
                (*kid_ptr).prev = prev_child;
                if !prev_child.is_null() {
                    (*prev_child).next = kid_ptr;
                }
            }
            if first_child.is_null() {
                first_child = kid_ptr;
            }
            prev_child = kid_ptr;
        }
        // SAFETY: `node_ptr` points to the Box just pushed into `self.nodes`.
        unsafe {
            (*node_ptr).children = first_child;
            (*node_ptr).last = prev_child;
        }
        node_ptr
    }
}

unsafe fn build_c_doc(dom: DomDocument) -> *mut xmlDoc {
    let mut doc = Box::new(xmlDoc {
        _private: core::ptr::null_mut(),
        r#type: 9,
        name: core::ptr::null_mut(),
        children: core::ptr::null_mut(),
        last: core::ptr::null_mut(),
        parent: core::ptr::null_mut(),
        next: core::ptr::null_mut(),
        prev: core::ptr::null_mut(),
        doc: core::ptr::null_mut(),
        compression: 0,
        standalone: -1,
        intSubset: core::ptr::null_mut(),
        extSubset: core::ptr::null_mut(),
        oldNs: core::ptr::null_mut(),
        version: core::ptr::null(),
        encoding: core::ptr::null(),
        ids: core::ptr::null_mut(),
        refs: core::ptr::null_mut(),
        URL: core::ptr::null(),
        charset: 1,
        dict: core::ptr::null_mut(),
        psvi: core::ptr::null_mut(),
        parseFlags: 0,
        properties: 0,
    });
    let doc_ptr: *mut xmlDoc = &mut *doc;
    let mut arena = Box::new(XmlDocArena::new());

    let mut first_top: *mut xmlNode = core::ptr::null_mut();
    let mut prev_top: *mut xmlNode = core::ptr::null_mut();
    for top in &dom.children {
        let node_ptr = arena.alloc_node(doc_ptr, top);
        if arena.root_element.is_null() && matches!(top.kind, DomNodeKind::Element { .. }) {
            arena.root_element = node_ptr;
        }
        // SAFETY: `node_ptr` and `prev_top` point to Boxed nodes owned inside `arena.nodes`.
        unsafe {
            (*node_ptr).prev = prev_top;
            if !prev_top.is_null() {
                (*prev_top).next = node_ptr;
            }
        }
        if first_top.is_null() {
            first_top = node_ptr;
        }
        prev_top = node_ptr;
    }

    doc.children = first_top;
    doc.last = prev_top;
    doc.doc = doc_ptr;
    doc._private = Box::into_raw(arena).cast::<c_void>();
    Box::into_raw(doc)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn xmlCheckVersion(_version: c_int) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn xmlReadMemory(
    buffer: *const c_char,
    size: c_int,
    _url: *const c_char,
    _encoding: *const c_char,
    options: c_int,
) -> *mut xmlDoc {
    if buffer.is_null() || size <= 0 {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller supplies readable UTF-8/byte buffer of `size` bytes.
    let bytes = unsafe { core::slice::from_raw_parts(buffer.cast::<u8>(), size as usize) };
    let strip_blanks = (options & XML_PARSE_NOBLANKS) != 0;
    let Some(dom) = parse_xml_bytes(bytes, strip_blanks) else {
        return core::ptr::null_mut();
    };
    // SAFETY: `build_c_doc` constructs a heap-owned `xmlDoc` freed by `xmlFreeDoc`.
    unsafe { build_c_doc(dom) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn htmlReadMemory(
    buffer: *const c_char,
    size: c_int,
    _url: *const c_char,
    _encoding: *const c_char,
    options: c_int,
) -> *mut xmlDoc {
    if buffer.is_null() || size <= 0 {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller supplies readable byte buffer of `size` bytes.
    let bytes = unsafe { core::slice::from_raw_parts(buffer.cast::<u8>(), size as usize) };
    let strip_blanks = (options & XML_PARSE_NOBLANKS) != 0;
    let Some(dom) = parse_html_bytes(bytes, strip_blanks) else {
        return core::ptr::null_mut();
    };
    // SAFETY: `build_c_doc` constructs a heap-owned `xmlDoc` freed by `xmlFreeDoc`.
    unsafe { build_c_doc(dom) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn xmlDocGetRootElement(doc: *const xmlDoc) -> *mut xmlNode {
    if doc.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: `doc` was returned by `xmlReadMemory` / `htmlReadMemory` with boxed `XmlDocArena`.
    unsafe {
        let priv_ptr = (*doc)._private;
        if priv_ptr.is_null() {
            return core::ptr::null_mut();
        }
        let arena = &*(priv_ptr.cast::<XmlDocArena>());
        arena.root_element
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn xmlFreeDoc(doc: *mut xmlDoc) {
    if doc.is_null() {
        return;
    }
    // SAFETY: `doc` was returned by `build_c_doc`; release both the `xmlDoc` and `XmlDocArena`.
    unsafe {
        let mut doc_box = Box::from_raw(doc);
        if !doc_box._private.is_null() {
            let arena_ptr = doc_box._private.cast::<XmlDocArena>();
            doc_box._private = core::ptr::null_mut();
            drop(Box::from_raw(arena_ptr));
        }
        drop(doc_box);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn xmlCleanupParser() {}

pub fn anchor() {
    let _ = (
        xmlCheckVersion as *const (),
        xmlReadMemory as *const (),
        htmlReadMemory as *const (),
        xmlDocGetRootElement as *const (),
        xmlFreeDoc as *const (),
        xmlCleanupParser as *const (),
    );
}
