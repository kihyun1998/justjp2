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

        let mut lh = leaf_h;
        let mut lv = leaf_v;
        for level in 1..self.levels.len() {
            let ph = lh / 2;
            let pv = lv / 2;
            let parent_idx = self.node_index(level, ph, pv);

            let (start, w, _h) = self.levels[level - 1];
            let child_w = self.levels[level - 1].1;
            let child_h = self.levels[level - 1].2;

            let c0h = ph * 2;
            let c0v = pv * 2;
            let mut min_val = i32::MAX;
            for cv in c0v..std::cmp::min(c0v + 2, child_h) {
                for ch in c0h..std::cmp::min(c0h + 2, child_w) {
                    let ci = start + (cv as usize) * (w as usize) + (ch as usize);
                    min_val = std::cmp::min(min_val, self.nodes[ci].value);
                }
            }
            self.nodes[parent_idx].value = min_val;

            lh = ph;
            lv = pv;
        }
    }

    /// Codes a leaf's value up to `threshold`.
    pub fn encode(&mut self, bio: &mut BioWriter, leaf_h: u32, leaf_v: u32, threshold: i32) {
        let path = self.collect_path(leaf_h, leaf_v);

        let mut low = 0i32;
        for &idx in &path {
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
        let path = self.collect_path(leaf_h, leaf_v);

        let mut low = 0i32;
        for &idx in &path {
            let node = &self.nodes[idx];
            if node.known {
                low = node.value;
                continue;
            }

            let node_low = std::cmp::max(low, node.low);

            let mut current = node_low;
            while current < threshold {
                let bit = bio.getbit()?;
                if bit == 1 {
                    let node = &mut self.nodes[idx];
                    node.value = current;
                    node.known = true;
                    node.low = current;
                    low = current;
                    break;
                }
                current += 1;
            }

            if !self.nodes[idx].known {
                self.nodes[idx].low = current;
                low = current;
            }
        }

        let leaf = &self.nodes[self.node_index(0, leaf_h, leaf_v)];
        Ok(leaf.known.then_some(leaf.value))
    }

    fn node_index(&self, level: usize, h: u32, v: u32) -> usize {
        let (start, w, _) = self.levels[level];
        start + (v as usize) * (w as usize) + (h as usize)
    }

    fn collect_path(&self, leaf_h: u32, leaf_v: u32) -> Vec<usize> {
        let mut path = Vec::with_capacity(self.levels.len());
        let mut h = leaf_h;
        let mut v = leaf_v;

        for level in 0..self.levels.len() {
            path.push(self.node_index(level, h, v));
            h /= 2;
            v /= 2;
        }

        path.reverse();
        path
    }
}
