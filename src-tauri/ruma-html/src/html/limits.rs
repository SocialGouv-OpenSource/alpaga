//! Alpaga: bounds on the tree built from a message. Not part of upstream ruma-html.

use std::{cell::Cell, rc::Rc};

use html5ever::{Attribute, tendril::StrTendril};

use super::{Node, NodeRef};

/// The most elements in a tree. An event is at most 64 KiB, so a message that
/// writes each of its elements itself stays below.
const MAX_ELEMENTS: usize = 24_000;

/// The most bytes of attributes in a tree, counted by [`Size::add_element()`].
/// Same reasoning as for [`MAX_ELEMENTS`].
const MAX_ATTRIBUTES: usize = 300_000;

/// The deepest level kept, twice what the Matrix specification allows.
const MAX_DEPTH: usize = 200;

/// The size of the tree built so far.
#[derive(Debug, Default)]
pub(super) struct Size {
    elements: Cell<usize>,
    attributes: Cell<usize>,
}

impl Size {
    /// Count a new element, with its attributes.
    pub(super) fn add_element(&self, attrs: &[Attribute]) {
        let bytes: usize = attrs.iter().map(|attr| attr.name.local.len() + attr.value.len() + 8).sum();
        self.elements.set(self.elements.get() + 1);
        self.attributes.set(self.attributes.get() + bytes);
    }

    /// Whether the rest of the input should be left out.
    pub(super) fn is_full(&self) -> bool {
        self.elements.get() > MAX_ELEMENTS || self.attributes.get() > MAX_ATTRIBUTES
    }
}

/// The input, split before each tag.
pub(super) fn parts(input: &StrTendril) -> impl Iterator<Item = StrTendril> {
    let mut start = 0;
    std::iter::from_fn(move || {
        let rest = input.get(start..).filter(|rest| !rest.is_empty())?;
        let len = rest.match_indices('<').map(|(at, _)| at).find(|at| *at > 0).unwrap_or(rest.len());
        let part = input.subtendril(start as u32, len as u32);
        start += len;
        Some(part)
    })
}

/// Remove what is nested deeper than [`MAX_DEPTH`], without recursion.
pub(super) fn cut_depth(document: &NodeRef) {
    let mut pending = vec![(document.clone(), 0)];
    while let Some((node, depth)) = pending.pop() {
        if depth > MAX_DEPTH {
            for child in node.0.children.take() {
                child.0.parent.take();
            }
        } else {
            pending.extend(node.0.children.borrow().iter().map(|child| (child.clone(), depth + 1)));
        }
    }
}

/// Free the descendants without recursion.
impl Drop for Node {
    fn drop(&mut self) {
        let mut pending = self.children.take();
        while let Some(NodeRef(child)) = pending.pop() {
            if let Some(node) = Rc::into_inner(child) {
                pending.append(&mut node.children.borrow_mut());
            }
        }
    }
}
