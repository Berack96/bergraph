//! Priority-Flood visit, available for any graph, directed or undirected.

use std::{cmp::Ordering, collections::VecDeque};

use crate::{
    edges::GraphEdgeStorage,
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{MinEntry, MinHeap4, VisitError, VisitResult},
};

/// Level a vertex is flooded at, and the vertex it was flooded from (`None` on a seed).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flooded<I: UnsignedId> {
    /// Level the vertex is flooded at.
    pub level: f64,
    /// Vertex it was flooded from, `None` on a seed.
    pub from: Option<VertexId<I>>,
}

/// One `(vertex, flooded)` entry per vertex a Priority-Flood visit reached.
pub type Flooding<I> = Vec<(VertexId<I>, Flooded<I>)>;

/// Per-vertex arrays and heaps of [`PriorityFlood`], reusable across [`PriorityFlood::visit_with`]
/// calls: each flood resets only the vertices the previous one reached.
#[derive(Debug)]
pub struct PriorityFloodBuffers<I: UnsignedId> {
    visited: Vec<bool>,
    from: Vec<Option<VertexId<I>>>,
    heap: MinHeap4<MinEntry<I>>,
    // Every vertex in `drained` shares the same current flood level, so storing only `VertexId<I>`
    // shrinks entries 4x (4 bytes vs 16) and replaces `f64::total_cmp` with a single integer compare.
    drained: MinHeap4<VertexId<I>>,
    // Used by `visit_unordered_with`: O(1) FIFO queue for the drained level when tie-breaking by
    // vertex id is not required (Barnes 2014 Priority-Flood).
    drained_fifo: VecDeque<VertexId<I>>,
    reached: Vec<VertexId<I>>,
}

impl<I: UnsignedId> Default for PriorityFloodBuffers<I> {
    fn default() -> Self {
        Self {
            visited: Vec::new(),
            from: Vec::new(),
            heap: MinHeap4::new(),
            drained: MinHeap4::new(),
            drained_fifo: VecDeque::new(),
            reached: Vec::new(),
        }
    }
}

impl<I: UnsignedId> PriorityFloodBuffers<I> {
    fn prepare(&mut self, len: usize) {
        if !self.reached.is_empty() {
            if self.reached.len() * 4 >= self.visited.len() {
                self.visited.fill(false);
                self.from.fill(None);
                self.reached.clear();
            } else {
                for vertex in self.reached.drain(..) {
                    let idx = vertex.id();
                    self.visited[idx] = false;
                    self.from[idx] = None;
                }
            }
        }
        if self.visited.len() < len {
            self.visited.resize(len, false);
            self.from.resize(len, None);
        }
        self.heap.clear();
        self.drained.clear();
        self.drained_fifo.clear();
    }

    #[cold]
    #[inline(never)]
    fn grow_to(&mut self, len: usize) {
        self.visited.resize(len, false);
        self.from.resize(len, None);
    }

    #[inline(always)]
    fn is_visited(&self, vertex: VertexId<I>) -> bool {
        self.visited.get(vertex.id()).copied().unwrap_or(false)
    }

    #[inline(always)]
    fn mark<const TRACK_REACHED: bool>(&mut self, vertex: VertexId<I>, from: Option<VertexId<I>>) {
        let idx = vertex.id();
        if idx >= self.visited.len() {
            self.grow_to(idx + 1);
        }
        self.visited[idx] = true;
        self.from[idx] = from;
        if TRACK_REACHED {
            self.reached.push(vertex);
        }
    }
}

/// Expansion from seed vertices in order of a per-vertex priority, ties broken by the lower
/// vertex id: each vertex is flooded at the higher of its own priority and its flooder's level.
#[derive(Debug, Clone, Copy)]
pub struct PriorityFlood;

impl PriorityFlood {
    /// Runs the visit; lists every reached vertex in the order it was flooded.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a seed is not in `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        seeds: impl IntoIterator<Item = VertexId<S::Id>>,
        priority: impl Fn(VertexId<S::Id>) -> f64,
    ) -> VisitResult<Flooding<S::Id>> {
        let mut order = Vec::new();
        self.run_each::<_, _, _, false>(
            &mut PriorityFloodBuffers::default(),
            view,
            seeds,
            priority,
            None,
            |v, flooded, _| order.push((v, flooded)),
        )?;
        Ok(order)
    }

    /// Same as [`visit`](Self::visit), reusing `buffers` instead of allocating new ones.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a seed is not in `view`.
    pub fn visit_with<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &mut PriorityFloodBuffers<S::Id>,
        view: &G,
        seeds: impl IntoIterator<Item = VertexId<S::Id>>,
        priority: impl Fn(VertexId<S::Id>) -> f64,
    ) -> VisitResult<Flooding<S::Id>> {
        let mut order = Vec::new();
        self.run_each::<_, _, _, true>(buffers, view, seeds, priority, None, |v, flooded, _| {
            order.push((v, flooded));
        })?;
        Ok(order)
    }

    /// Streams each flooded vertex into `on_flood` in the same order as [`visit`](Self::visit),
    /// avoiding the intermediate [`Flooding`] allocation.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a seed is not in `view`.
    pub fn visit_each<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        seeds: impl IntoIterator<Item = VertexId<S::Id>>,
        priority: impl Fn(VertexId<S::Id>) -> f64,
        mut on_flood: impl FnMut(VertexId<S::Id>, Flooded<S::Id>),
    ) -> VisitResult<()> {
        self.run_each::<_, _, _, false>(
            &mut PriorityFloodBuffers::default(),
            view,
            seeds,
            priority,
            None,
            |v, flooded, _| on_flood(v, flooded),
        )
    }

    /// Same as [`visit_each`](Self::visit_each), reusing `buffers` across calls.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a seed is not in `view`.
    pub fn visit_each_with<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &mut PriorityFloodBuffers<S::Id>,
        view: &G,
        seeds: impl IntoIterator<Item = VertexId<S::Id>>,
        priority: impl Fn(VertexId<S::Id>) -> f64,
        mut on_flood: impl FnMut(VertexId<S::Id>, Flooded<S::Id>),
    ) -> VisitResult<()> {
        self.run_each::<_, _, _, true>(buffers, view, seeds, priority, None, |v, flooded, _| {
            on_flood(v, flooded);
        })
    }

    /// Same as [`visit_each`](Self::visit_each), also passing the [`GraphEdgeStorage::EdgeKey`] of
    /// the edge that flooded each non-seed vertex (`None` on a seed), avoiding a neighbor scan to
    /// recover the flooding edge.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a seed is not in `view`.
    pub fn visit_edges_each<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        seeds: impl IntoIterator<Item = VertexId<S::Id>>,
        priority: impl Fn(VertexId<S::Id>) -> f64,
        on_flood: impl FnMut(VertexId<S::Id>, Flooded<S::Id>, Option<S::EdgeKey>),
    ) -> VisitResult<()> {
        let mut from_edge = vec![None; view.id_bound()];
        self.run_each::<_, _, _, false>(
            &mut PriorityFloodBuffers::default(),
            view,
            seeds,
            priority,
            Some(&mut from_edge),
            on_flood,
        )
    }

    /// Same as [`visit_edges_each`](Self::visit_edges_each), reusing `buffers` across calls.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a seed is not in `view`.
    pub fn visit_edges_each_with<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &mut PriorityFloodBuffers<S::Id>,
        view: &G,
        seeds: impl IntoIterator<Item = VertexId<S::Id>>,
        priority: impl Fn(VertexId<S::Id>) -> f64,
        on_flood: impl FnMut(VertexId<S::Id>, Flooded<S::Id>, Option<S::EdgeKey>),
    ) -> VisitResult<()> {
        let mut from_edge = vec![None; view.id_bound()];
        self.run_each::<_, _, _, true>(
            buffers,
            view,
            seeds,
            priority,
            Some(&mut from_edge),
            on_flood,
        )
    }

    /// Faster Priority-Flood that relaxes tie-breaking order within the same flood level.
    ///
    /// Opt-in optimization (Barnes 2014): vertices flooded at the current level are queued in a
    /// plain FIFO `VecDeque` (O(1) push/pop) instead of a heap. Every vertex receives the exact
    /// same flooded `level` as [`visit`](Self::visit), while vertices sharing the same level may
    /// appear in an arbitrary order and with a different equal-level `from` parent.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a seed is not in `view`.
    pub fn visit_unordered<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        seeds: impl IntoIterator<Item = VertexId<S::Id>>,
        priority: impl Fn(VertexId<S::Id>) -> f64,
    ) -> VisitResult<Flooding<S::Id>> {
        self.run_unordered::<_, _, _, false>(
            &mut PriorityFloodBuffers::default(),
            view,
            seeds,
            priority,
        )
    }

    /// Same as [`visit_unordered`](Self::visit_unordered), reusing `buffers` across calls.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a seed is not in `view`.
    pub fn visit_unordered_with<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &mut PriorityFloodBuffers<S::Id>,
        view: &G,
        seeds: impl IntoIterator<Item = VertexId<S::Id>>,
        priority: impl Fn(VertexId<S::Id>) -> f64,
    ) -> VisitResult<Flooding<S::Id>> {
        self.run_unordered::<_, _, _, true>(buffers, view, seeds, priority)
    }

    fn run_unordered<
        V: 'static,
        S: GraphEdgeStorage,
        G: GraphView<V, S>,
        const TRACK_REACHED: bool,
    >(
        &self,
        buffers: &mut PriorityFloodBuffers<S::Id>,
        view: &G,
        seeds: impl IntoIterator<Item = VertexId<S::Id>>,
        priority: impl Fn(VertexId<S::Id>) -> f64,
    ) -> VisitResult<Flooding<S::Id>> {
        buffers.prepare(view.id_bound());

        for seed in seeds {
            if view.vertex(seed).is_none() {
                return Err(VisitError::VertexNotFound);
            }
            if buffers.is_visited(seed) {
                continue;
            }
            let level = priority(seed);
            buffers.mark::<TRACK_REACHED>(seed, None);
            buffers.heap.push(MinEntry {
                priority: level,
                vertex: seed,
            });
        }

        let mut drained_level = f64::NEG_INFINITY;
        let mut order = Vec::new();
        loop {
            let (level, vertex) = if let Some(v) = buffers.drained_fifo.pop_front() {
                (drained_level, v)
            } else if let Some(MinEntry {
                priority: level,
                vertex,
            }) = buffers.heap.pop()
            {
                drained_level = level;
                (level, vertex)
            } else {
                break;
            };

            let from = buffers.from[vertex.id()];
            order.push((vertex, Flooded { level, from }));

            for edge in view.edges().of(vertex) {
                if buffers.is_visited(edge.to) {
                    continue;
                }
                let p = priority(edge.to);
                buffers.mark::<TRACK_REACHED>(edge.to, Some(vertex));
                if p <= level {
                    buffers.drained_fifo.push_back(edge.to);
                } else {
                    buffers.heap.push(MinEntry {
                        priority: p,
                        vertex: edge.to,
                    });
                }
            }
        }

        Ok(order)
    }

    fn run_each<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>, const TRACK_REACHED: bool>(
        &self,
        buffers: &mut PriorityFloodBuffers<S::Id>,
        view: &G,
        seeds: impl IntoIterator<Item = VertexId<S::Id>>,
        priority: impl Fn(VertexId<S::Id>) -> f64,
        mut from_edge: Option<&mut Vec<Option<S::EdgeKey>>>,
        mut on_flood: impl FnMut(VertexId<S::Id>, Flooded<S::Id>, Option<S::EdgeKey>),
    ) -> VisitResult<()> {
        buffers.prepare(view.id_bound());

        for seed in seeds {
            if view.vertex(seed).is_none() {
                return Err(VisitError::VertexNotFound);
            }
            if buffers.is_visited(seed) {
                continue;
            }
            let level = priority(seed);
            buffers.mark::<TRACK_REACHED>(seed, None);
            if let Some(edges) = from_edge.as_deref_mut() {
                let idx = seed.id();
                if idx >= edges.len() {
                    edges.resize(idx + 1, None);
                }
                edges[idx] = None;
            }
            buffers.heap.push(MinEntry {
                priority: level,
                vertex: seed,
            });
        }

        // Vertices flooded at the level being drained wait in a compact `VertexId` heap of their
        // own: every entry in `drained` has bit-identical `drained_level`, so comparing against
        // `heap.peek()` gives the exact same order as one heap with shorter, smaller sifts.
        let mut drained_level = f64::NEG_INFINITY;
        loop {
            let (level, vertex) = match (buffers.heap.peek(), buffers.drained.peek()) {
                (Some(raised), Some(&lower))
                    if raised
                        .priority
                        .total_cmp(&drained_level)
                        .then_with(|| raised.vertex.cmp(&lower))
                        == Ordering::Less =>
                {
                    let entry = buffers.heap.pop().expect("peeked Some");
                    (entry.priority, entry.vertex)
                }
                (_, Some(_)) => (drained_level, buffers.drained.pop().expect("peeked Some")),
                (Some(_), None) => {
                    let entry = buffers.heap.pop().expect("peeked Some");
                    drained_level = entry.priority;
                    (entry.priority, entry.vertex)
                }
                (None, None) => break,
            };

            let from = buffers.from[vertex.id()];
            let edge_key = from_edge.as_deref().and_then(|e| e[vertex.id()]);
            on_flood(vertex, Flooded { level, from }, edge_key);

            for edge in view.edges().of(vertex) {
                if buffers.is_visited(edge.to) {
                    continue;
                }
                let next_level = priority(edge.to).max(level);
                buffers.mark::<TRACK_REACHED>(edge.to, Some(vertex));
                if let Some(edges) = from_edge.as_deref_mut() {
                    let idx = edge.to.id();
                    if idx >= edges.len() {
                        edges.resize(idx + 1, None);
                    }
                    edges[idx] = Some(edge.key);
                }
                if next_level.to_bits() == level.to_bits() {
                    buffers.drained.push(edge.to);
                } else {
                    buffers.heap.push(MinEntry {
                        priority: next_level,
                        vertex: edge.to,
                    });
                }
            }
        }

        Ok(())
    }
}
