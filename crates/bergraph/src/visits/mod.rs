//! Generic traversal (visit) framework, running over any [`GraphView`] rather than a
//! concrete `Graph`.
//!
//! A visit is bound to the kind of graph it supports through the storage bound `S`:
//! a bound of `S: GraphEdgeStorage` accepts any graph, directed or undirected,
//! while `S: GraphEdgeStorageDirected` restricts the visit to graphs whose storage
//! exposes direction-aware navigation ([`children_of`](crate::edges::GraphEdgeStorageDirected::children_of) /
//! [`parents_of`](crate::edges::GraphEdgeStorageDirected::parents_of)).

mod astar;
mod bellman_ford;
mod bfs;
mod bfs_to_any;
mod biconnected;
mod bipartite;
mod bridges;
mod centrality;
mod connected_components;
mod cycle;
mod dfs;
mod dijkstra;
mod eccentricity;
mod eulerian;
mod max_flow;
mod mst;
mod multi_source_bfs;
mod multi_source_dijkstra;
mod priority_flood;
mod scc;
mod simple_paths;
mod topological_sort;
mod transitive_closure;

pub use astar::AStar;
pub use bellman_ford::BellmanFord;
pub use bfs::{Bfs, BfsBuffers};
pub use bfs_to_any::BfsToAny;
pub use biconnected::{BiconnectedComponents, BiconnectedEdges};
pub use bipartite::{Bipartite, Bipartition};
pub use bridges::{ArticulationPoints, BridgeEdgeKeys, BridgeEdges, Bridges};
pub use centrality::{BetweennessCentrality, Centrality};
pub use connected_components::{Components, ConnectedComponents};
pub use cycle::CycleDetection;
pub use dfs::Dfs;
pub use dijkstra::{BidirectionalSearchBuffers, Dijkstra, ShortestPathTree};
pub use eccentricity::{Eccentricities, Eccentricity};
pub use eulerian::EulerianTrail;
pub use max_flow::{MaxFlow, MinCutEdges};
pub use mst::{MinimumSpanningTree, MstEdges};
pub use multi_source_bfs::{MultiSourceBfs, Reached, Reaching};
pub use multi_source_dijkstra::{DijkstraReached, DijkstraReaching, MultiSourceDijkstra};
pub use priority_flood::{Flooded, Flooding, PriorityFlood, PriorityFloodBuffers};
pub use scc::{SccComponents, StronglyConnectedComponents};
pub use simple_paths::AllSimplePaths;
pub use topological_sort::TopologicalSort;
pub use transitive_closure::{Reachability, TransitiveClosure};

use std::{cmp::Ordering, fmt};

use crate::vertices::{UnsignedId, VertexId};

/// Result of a visit.
pub type VisitResult<T> = Result<T, VisitError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Why a visit could not run.
pub enum VisitError {
    /// A vertex the visit needs is not in the view.
    VertexNotFound,
    /// A negative-weight cycle is reachable from the start vertex, so no shortest path is
    /// well-defined: its cost can be driven arbitrarily low by looping through it.
    NegativeCycle,
}

impl fmt::Display for VisitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::VertexNotFound => "vertex not found in the graph view",
            Self::NegativeCycle => "negative-weight cycle reachable from the start vertex",
        })
    }
}

impl std::error::Error for VisitError {}

/// Visited/unvisited marker shared by the visits that don't need extra per-vertex data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    Unvisited,
    Visited,
}

/// Per-vertex marking storage shared by visits, backed by a densely-indexed growable array.
/// Each visit picks its own mark type `M` (a visited/unvisited enum, a distance, ...).
#[derive(Debug)]
pub struct VertexMarks<M> {
    marks: Vec<M>,
    default: M,
}

impl<M: Clone> VertexMarks<M> {
    pub fn with_len(len: usize, default: M) -> Self {
        Self {
            marks: vec![default.clone(); len],
            default,
        }
    }

    #[cold]
    #[inline(never)]
    fn grow_to(&mut self, len: usize) {
        self.marks.resize(len, self.default.clone());
    }

    #[inline(always)]
    pub fn get<I: UnsignedId>(&self, id: VertexId<I>) -> &M {
        self.marks.get(id.id()).unwrap_or(&self.default)
    }

    #[inline(always)]
    pub fn set<I: UnsignedId>(&mut self, id: VertexId<I>, mark: M) {
        let idx = id.id();
        if idx >= self.marks.len() {
            self.grow_to(idx + 1);
        }
        self.marks[idx] = mark;
    }

    #[inline(always)]
    pub fn get_mut<I: UnsignedId>(&mut self, id: VertexId<I>) -> &mut M {
        let idx = id.id();
        if idx >= self.marks.len() {
            self.grow_to(idx + 1);
        }
        &mut self.marks[idx]
    }
}

/// 4-ary min-heap shared by priority visits for better cache locality than a binary heap.
#[derive(Debug)]
pub(crate) struct MinHeap4<T> {
    data: Vec<T>,
}

impl<T: Ord + Copy> MinHeap4<T> {
    pub(crate) fn new() -> Self {
        Self { data: Vec::new() }
    }

    #[inline]
    pub(crate) fn peek(&self) -> Option<&T> {
        self.data.first()
    }

    #[inline]
    pub(crate) fn clear(&mut self) {
        self.data.clear();
    }

    #[inline]
    pub(crate) fn push(&mut self, item: T) {
        let mut idx = self.data.len();
        self.data.push(item);
        while idx > 0 {
            let parent = (idx - 1) >> 2;
            let parent_val = self.data[parent];
            if item < parent_val {
                self.data[idx] = parent_val;
                idx = parent;
            } else {
                break;
            }
        }
        self.data[idx] = item;
    }

    #[inline]
    pub(crate) fn pop(&mut self) -> Option<T> {
        let last = self.data.pop()?;
        if self.data.is_empty() {
            return Some(last);
        }
        let top = self.data[0];
        let len = self.data.len();
        let mut idx = 0;
        loop {
            let first = (idx << 2) + 1;
            if first >= len {
                break;
            }
            let best = if first + 3 < len {
                // Full 4-child node: single slice bounds check + branchless 2-level tournament.
                let children = &self.data[first..first + 4];
                let b01 = if children[1] < children[0] { 1 } else { 0 };
                let b23 = if children[3] < children[2] { 3 } else { 2 };
                first
                    + if children[b23] < children[b01] {
                        b23
                    } else {
                        b01
                    }
            } else {
                let mut best = first;
                for c in (first + 1)..len {
                    if self.data[c] < self.data[best] {
                        best = c;
                    }
                }
                best
            };
            let best_val = self.data[best];
            if best_val < last {
                self.data[idx] = best_val;
                idx = best;
            } else {
                break;
            }
        }
        self.data[idx] = last;
        Some(top)
    }
}

/// Bijective, order-preserving encoding of `f64` matching [`f64::total_cmp`].
#[inline(always)]
pub(crate) fn encode_total_order(v: f64) -> i64 {
    let bits = v.to_bits() as i64;
    bits ^ (((bits >> 63) as u64) >> 1) as i64
}

/// Inverse of [`encode_total_order`].
#[inline(always)]
pub(crate) fn decode_total_order(key: i64) -> f64 {
    let bits = key ^ (((key >> 63) as u64) >> 1) as i64;
    f64::from_bits(bits as u64)
}

/// Min-heap entry of the priority searches: smallest `priority` first (by `total_cmp`), ties
/// broken by the lower vertex id, so the pop order never depends on the heap's internals.
/// The priority is pre-encoded via [`encode_total_order`] on push so heap comparisons are plain
/// integer comparisons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MinEntry<I: UnsignedId> {
    pub(crate) key: i64,
    pub(crate) vertex: VertexId<I>,
}

impl<I: UnsignedId> MinEntry<I> {
    #[inline(always)]
    pub(crate) fn new(priority: f64, vertex: VertexId<I>) -> Self {
        Self {
            key: encode_total_order(priority),
            vertex,
        }
    }

    #[inline(always)]
    pub(crate) fn priority(self) -> f64 {
        decode_total_order(self.key)
    }
}

impl<I: UnsignedId> PartialOrd for MinEntry<I> {
    #[inline(always)]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }

    #[inline(always)]
    fn lt(&self, other: &Self) -> bool {
        (self.key, self.vertex) < (other.key, other.vertex)
    }
}
impl<I: UnsignedId> Ord for MinEntry<I> {
    #[inline(always)]
    fn cmp(&self, other: &Self) -> Ordering {
        self.key
            .cmp(&other.key)
            .then_with(|| self.vertex.cmp(&other.vertex))
    }
}

/// Per-vertex arrays and heap of the shortest-path searches, reusable across `visit_with` calls:
/// each search resets only the vertices the previous one reached, not the whole graph.
#[derive(Debug)]
pub struct SearchBuffers<I: UnsignedId> {
    // `f64::INFINITY` marks unreached vertices: 8 bytes/vertex instead of `Option<f64>`'s 16.
    distance: Vec<f64>,
    // The predecessor on a path search, the source on a multi-source search.
    previous: Vec<Option<VertexId<I>>>,
    heap: MinHeap4<MinEntry<I>>,
    reached: Vec<VertexId<I>>,
}

impl<I: UnsignedId> Default for SearchBuffers<I> {
    fn default() -> Self {
        Self {
            distance: Vec::new(),
            previous: Vec::new(),
            heap: MinHeap4::new(),
            reached: Vec::new(),
        }
    }
}

impl<I: UnsignedId> SearchBuffers<I> {
    pub(crate) fn prepare(&mut self, len: usize) {
        if !self.reached.is_empty() {
            if self.reached.len() * 4 >= self.distance.len() {
                self.distance.fill(f64::INFINITY);
                self.previous.fill(None);
                self.reached.clear();
            } else {
                for vertex in self.reached.drain(..) {
                    let idx = vertex.id();
                    self.distance[idx] = f64::INFINITY;
                    self.previous[idx] = None;
                }
            }
        }
        if self.distance.len() < len {
            self.distance.resize(len, f64::INFINITY);
            self.previous.resize(len, None);
        }
        self.heap.clear();
    }

    #[cold]
    #[inline(never)]
    fn grow_to(&mut self, len: usize) {
        self.distance.resize(len, f64::INFINITY);
        self.previous.resize(len, None);
    }

    #[inline(always)]
    pub(crate) fn distance_of(&self, vertex: VertexId<I>) -> f64 {
        self.distance
            .get(vertex.id())
            .copied()
            .unwrap_or(f64::INFINITY)
    }

    #[inline(always)]
    pub(crate) fn previous_of(&self, vertex: VertexId<I>) -> Option<VertexId<I>> {
        self.previous.get(vertex.id()).copied().flatten()
    }

    /// Records `distance` and `previous` for `vertex` and queues it at `priority`.
    #[inline(always)]
    pub(crate) fn reach<const TRACK_REACHED: bool>(
        &mut self,
        vertex: VertexId<I>,
        distance: f64,
        previous: Option<VertexId<I>>,
        priority: f64,
    ) {
        let idx = vertex.id();
        if idx >= self.distance.len() {
            self.grow_to(idx + 1);
        }
        if TRACK_REACHED && self.distance[idx] == f64::INFINITY {
            self.reached.push(vertex);
        }
        self.distance[idx] = distance;
        self.previous[idx] = previous;
        self.heap.push(MinEntry::new(priority, vertex));
    }
}

/// Rebuilds the vertex sequence from `target` back to its start, by walking the `previous`
/// pointers a shortest-path visit set while relaxing edges, then reversing them into order.
pub(crate) fn reconstruct_path<I: UnsignedId>(
    target: VertexId<I>,
    previous: &VertexMarks<Option<VertexId<I>>>,
) -> Vec<VertexId<I>> {
    reconstruct_path_slice(target, &previous.marks)
}

/// Slice-backed counterpart of [`reconstruct_path`].
pub(crate) fn reconstruct_path_slice<I: UnsignedId>(
    target: VertexId<I>,
    previous: &[Option<VertexId<I>>],
) -> Vec<VertexId<I>> {
    let mut path = vec![target];
    while let Some(prev) = previous.get(path.last().unwrap().id()).copied().flatten() {
        path.push(prev);
    }
    path.reverse();
    path
}

/// 64-bucket monotone radix heap for non-negative `f64` keys.
///
/// Exploits the monotonicity of Dijkstra (popped distances never decrease) and the fact that
/// IEEE-754 bit patterns of non-negative `f64` values have sign bit `0` and preserve numeric
/// order, so `key ^ last` spans at most 63 bits (`0..=63`, fitting a `u64` bitmask). `push` is
/// O(1) without sifting; `pop` finds the lowest non-empty bucket in O(1) via `trailing_zeros`.
#[derive(Debug)]
pub(crate) struct RadixHeap<I: UnsignedId> {
    buckets: [Vec<(u64, VertexId<I>)>; 64],
    scratch: Vec<(u64, VertexId<I>)>,
    non_empty: u64,
    last: u64,
    len: usize,
}

impl<I: UnsignedId> RadixHeap<I> {
    pub(crate) fn new() -> Self {
        Self {
            buckets: std::array::from_fn(|_| Vec::new()),
            scratch: Vec::new(),
            non_empty: 0,
            last: 0,
            len: 0,
        }
    }

    pub(crate) fn clear(&mut self) {
        let mut mask = self.non_empty;
        while mask != 0 {
            let idx = mask.trailing_zeros() as usize;
            self.buckets[idx].clear();
            mask &= mask - 1;
        }
        self.scratch.clear();
        self.non_empty = 0;
        self.last = 0;
        self.len = 0;
    }

    #[inline(always)]
    fn bucket_index(key: u64, last: u64) -> usize {
        if key == last {
            0
        } else {
            (64 - (key ^ last).leading_zeros()) as usize
        }
    }

    #[inline(always)]
    pub(crate) fn push(&mut self, distance: f64, vertex: VertexId<I>) {
        let key = if distance == 0.0 {
            0
        } else {
            distance.to_bits()
        };
        debug_assert!(
            key < (1u64 << 63) && key >= self.last,
            "radix heap requires non-negative, monotonically non-decreasing keys"
        );
        let idx = Self::bucket_index(key, self.last);
        self.buckets[idx].push((key, vertex));
        self.non_empty |= 1u64 << idx;
        self.len += 1;
    }

    #[inline]
    pub(crate) fn pop(&mut self) -> Option<(f64, VertexId<I>)> {
        if self.len == 0 {
            return None;
        }
        if self.buckets[0].is_empty() {
            let idx = self.non_empty.trailing_zeros() as usize;
            self.non_empty &= !(1u64 << idx);
            if self.buckets[idx].len() == 1 {
                let (key, vertex) = self.buckets[idx].pop().expect("non-empty bucket");
                self.last = key;
                self.len -= 1;
                return Some((f64::from_bits(key), vertex));
            }
            std::mem::swap(&mut self.scratch, &mut self.buckets[idx]);
            let mut min_key = u64::MAX;
            for &(key, _) in &self.scratch {
                min_key = min_key.min(key);
            }
            self.last = min_key;
            for (key, vertex) in self.scratch.drain(..) {
                let dst = Self::bucket_index(key, min_key);
                self.buckets[dst].push((key, vertex));
                self.non_empty |= 1u64 << dst;
            }
        }
        self.len -= 1;
        let (key, vertex) = self.buckets[0].pop().expect("bucket 0 is non-empty");
        if self.buckets[0].is_empty() {
            self.non_empty &= !1u64;
        }
        Some((f64::from_bits(key), vertex))
    }
}

/// Reusable per-vertex arrays and 64-bucket radix heap for radix-based Dijkstra visits,
/// resetting only the vertices reached by the previous search.
#[derive(Debug)]
pub struct RadixSearchBuffers<I: UnsignedId> {
    distance: Vec<f64>,
    previous: Vec<Option<VertexId<I>>>,
    heap: RadixHeap<I>,
    reached: Vec<VertexId<I>>,
}

impl<I: UnsignedId> Default for RadixSearchBuffers<I> {
    fn default() -> Self {
        Self {
            distance: Vec::new(),
            previous: Vec::new(),
            heap: RadixHeap::new(),
            reached: Vec::new(),
        }
    }
}

impl<I: UnsignedId> RadixSearchBuffers<I> {
    pub(crate) fn prepare(&mut self, len: usize) {
        if !self.reached.is_empty() {
            if self.reached.len() * 4 >= self.distance.len() {
                self.distance.fill(f64::INFINITY);
                self.previous.fill(None);
                self.reached.clear();
            } else {
                for vertex in self.reached.drain(..) {
                    let idx = vertex.id();
                    self.distance[idx] = f64::INFINITY;
                    self.previous[idx] = None;
                }
            }
        }
        if self.distance.len() < len {
            self.distance.resize(len, f64::INFINITY);
            self.previous.resize(len, None);
        }
        self.heap.clear();
    }

    #[cold]
    #[inline(never)]
    fn grow_to(&mut self, len: usize) {
        self.distance.resize(len, f64::INFINITY);
        self.previous.resize(len, None);
    }

    #[inline(always)]
    pub(crate) fn distance_of(&self, vertex: VertexId<I>) -> f64 {
        self.distance
            .get(vertex.id())
            .copied()
            .unwrap_or(f64::INFINITY)
    }

    #[inline(always)]
    pub(crate) fn previous_of(&self, vertex: VertexId<I>) -> Option<VertexId<I>> {
        self.previous.get(vertex.id()).copied().flatten()
    }

    #[inline(always)]
    pub(crate) fn reach<const TRACK_REACHED: bool>(
        &mut self,
        vertex: VertexId<I>,
        distance: f64,
        previous: Option<VertexId<I>>,
    ) {
        let idx = vertex.id();
        if idx >= self.distance.len() {
            self.grow_to(idx + 1);
        }
        if TRACK_REACHED && self.distance[idx] == f64::INFINITY {
            self.reached.push(vertex);
        }
        self.distance[idx] = distance;
        self.previous[idx] = previous;
        self.heap.push(distance, vertex);
    }
}
