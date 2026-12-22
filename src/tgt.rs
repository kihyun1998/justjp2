//! The tag tree of ITU-T T.800 B.10.2: a quad-tree of minima that codes, per
//! code-block, the layer of first inclusion and the missing bit-planes.
use crate::bio::{BioReader, BioWriter};
use crate::error::Result;

/// One node of a [`TgtTree`].
#[derive(Debug, Clone, Default)]
pub struct TgtNode {
    /// The node's value.
    pub value: i32,
    /// The lower bound known so far.
    pub low: i32,
    /// Whether the value is known.
    pub known: bool,
}

/// A tag tree over `num_leafs_h` × `num_leafs_v` leaves.
#[derive(Debug)]
pub struct TgtTree {
    /// Leaves across.
    pub num_leafs_h: u32,
    /// Leaves down.
    pub num_leafs_v: u32,
    /// Every node, level by level from the leaves.
    pub nodes: Vec<TgtNode>,
    levels: Vec<(usize, u32, u32)>,
}

impl TgtTree {
    /// A tree over `num_leafs_h` × `num_leafs_v` leaves.
    ///
    /// A dimension of zero is taken as one, so the tree always has a root.
    pub fn create(num_leafs_h: u32, num_leafs_v: u32) -> Self {
        let (num_levels, total_nodes) = Self::shape(num_leafs_h, num_leafs_v);
        let mut levels = Vec::with_capacity(num_levels);
        levels.extend(Self::levels(num_leafs_h, num_leafs_v));
        Self {
            num_leafs_h,
            num_leafs_v,
            nodes: vec![TgtNode::default(); total_nodes],
            levels,
        }
    }

    /// The bytes [`TgtTree::create`] allocates for a tree of `num_leafs_h` ×
    /// `num_leafs_v` leaves.
    pub fn heap_bytes(num_leafs_h: u32, num_leafs_v: u32) -> u64 {
        let (num_levels, total_nodes) = Self::shape(num_leafs_h, num_leafs_v);
        (num_levels * std::mem::size_of::<(usize, u32, u32)>()
            + total_nodes * std::mem::size_of::<TgtNode>()) as u64
    }

    fn shape(num_leafs_h: u32, num_leafs_v: u32) -> (usize, usize) {
        Self::levels(num_leafs_h, num_leafs_v).fold((0, 0), |(count, _), (start, w, h)| {
            (count + 1, start + w as usize * h as usize)
        })
    }

    fn levels(num_leafs_h: u32, num_leafs_v: u32) -> impl Iterator<Item = (usize, u32, u32)> {
        let leaves = (0, num_leafs_h.max(1), num_leafs_v.max(1));
        std::iter::successors(Some(leaves), |&(start, w, h)| {
            (w > 1 || h > 1).then(|| {
                (
                    start + w as usize * h as usize,
                    w.div_ceil(2),
                    h.div_ceil(2),
                )
            })
        })
    }

    /// The number of nodes.
    pub fn num_nodes(&self) -> usize {
        self.nodes.len()
    }

    /// The number of levels.
    pub fn num_levels(&self) -> usize {
        self.levels.len()
    }

    /// Clears every value and bound.
    pub fn reset(&mut self) {
        for node in &mut self.nodes {
            node.low = 0;
            node.known = false;
        }
    }

    /// Sets a leaf's value, and each ancestor's to the minimum below it.
    pub fn setvalue(&mut self, leaf_h: u32, leaf_v: u32, value: i32) {
        let idx = self.node_index(0, leaf_h, leaf_v);
        self.nodes[idx].value = value;

        for level in 1..self.levels.len() {
            let (ph, pv) = Self::ancestor(level, leaf_h, leaf_v);
            let (start, child_w, child_h) = self.levels[level - 1];

            let c0h = ph * 2;
            let c0v = pv * 2;
            let mut min_val = i32::MAX;
            for cv in c0v..std::cmp::min(c0v + 2, child_h) {
                for ch in c0h..std::cmp::min(c0h + 2, child_w) {
                    let ci = start + (cv as usize) * (child_w as usize) + (ch as usize);
                    min_val = std::cmp::min(min_val, self.nodes[ci].value);
                }
            }
            let parent_idx = self.node_index(level, ph, pv);
            self.nodes[parent_idx].value = min_val;
        }
    }

    /// Codes a leaf's value up to `threshold`.
    pub fn encode(&mut self, bio: &mut BioWriter, leaf_h: u32, leaf_v: u32, threshold: i32) {
        let mut low = 0i32;
        for level in (0..self.levels.len()).rev() {
            let idx = self.ancestor_index(level, leaf_h, leaf_v);
            let node = &self.nodes[idx];
            if node.known {
                low = node.value;
                continue;
            }

            let node_low = std::cmp::max(low, node.low);
            let node_value = node.value;

            let mut current = node_low;
            while current < threshold {
                if current >= node_value {
                    bio.putbit(1);
                    let node = &mut self.nodes[idx];
                    node.known = true;
                    node.low = node_value;
                    low = node_value;
                    break;
                } else {
                    bio.putbit(0);
                    current += 1;
                }
            }

            if !self.nodes[idx].known {
                self.nodes[idx].low = current;
                low = current;
            }
        }
    }

    /// Decode the leaf at (`leaf_h`, `leaf_v`) against `threshold` (T.800 B.10.2).
    ///
    /// Reads only the bits needed to tell whether the leaf's value is below
    /// `threshold`, continuing from what earlier calls on this tree learned.
    /// Returns `Some(value)` when it is, `None` when the value is known only
    /// to be at least `threshold`.
    pub fn decode(
        &mut self,
        bio: &mut BioReader,
        leaf_h: u32,
        leaf_v: u32,
        threshold: i32,
    ) -> Result<Option<i32>> {
        let mut least = 0;
        for level in (0..self.levels.len()).rev() {
            match self.decode_node(bio, level, leaf_h, leaf_v, least, threshold)? {
                Some(value) => least = value,
                None => return Ok(None),
            }
        }
        Ok(Some(least))
    }

    pub(crate) fn parent_value(&self, level: usize, leaf_h: u32, leaf_v: u32) -> Option<i32> {
        let parent = level + 1;
        (parent < self.levels.len())
            .then(|| self.nodes[self.ancestor_index(parent, leaf_h, leaf_v)].value)
    }

    pub(crate) fn decode_node(
        &mut self,
        bio: &mut BioReader,
        level: usize,
        leaf_h: u32,
        leaf_v: u32,
        least: i32,
        threshold: i32,
    ) -> Result<Option<i32>> {
        let idx = self.ancestor_index(level, leaf_h, leaf_v);
        let node = &mut self.nodes[idx];
        if node.known {
            return Ok(Some(node.value));
        }
        node.low = node.low.max(least);
        while node.low < threshold {
            if bio.getbit()? == 1 {
                node.value = node.low;
                node.known = true;
                return Ok(Some(node.value));
            }
            node.low += 1;
        }
        Ok(None)
    }

    fn node_index(&self, level: usize, h: u32, v: u32) -> usize {
        let (start, w, _) = self.levels[level];
        start + (v as usize) * (w as usize) + (h as usize)
    }

    fn ancestor(level: usize, leaf_h: u32, leaf_v: u32) -> (u32, u32) {
        let shift = level as u32;
        (
            leaf_h.checked_shr(shift).unwrap_or(0),
            leaf_v.checked_shr(shift).unwrap_or(0),
        )
    }

    fn ancestor_index(&self, level: usize, leaf_h: u32, leaf_v: u32) -> usize {
        let (h, v) = Self::ancestor(level, leaf_h, leaf_v);
        self.node_index(level, h, v)
    }
}
