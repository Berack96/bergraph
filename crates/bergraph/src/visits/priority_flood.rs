//! Priority-Flood visit, available for any graph, directed or undirected.

use crate::{
    edges::GraphEdgeStorage,
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{MinEntry, MinHeap4, VertexMarks, VisitError, VisitResult},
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
    visited: VertexMarks<bool>,
    from: VertexMarks<Option<VertexId<I>>>,
    heap: MinHeap4<MinEntry<I>>,
    drained: MinHeap4<MinEntry<I>>,
    reached: Vec<VertexId<I>>,
}

impl<I: UnsignedId> Default for PriorityFloodBuffers<I> {
    fn default() -> Self {
        Self {
            visited: VertexMarks::new(false),
            from: VertexMarks::new(None),
            heap: MinHeap4::new(),
            drained: MinHeap4::new(),
            reached: Vec::new(),
        }
    }
}

impl<I: UnsignedId> PriorityFloodBuffers<I> {
    fn prepare(&mut self, len: usize) {
        for vertex in self.reached.drain(..) {
            self.visited.set(vertex, false);
            self.from.set(vertex, None);
        }
        if self.visited.marks.len() < len {
            self.visited.marks.resize(len, false);
            self.from.marks.resize(len, None);
        }
        self.heap.clear();
        self.drained.clear();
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
        self.visit_with(&mut PriorityFloodBuffers::default(), view, seeds, priority)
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
        buffers.prepare(view.id_bound());

        for seed in seeds {
            if view.vertex(seed).is_none() {
                return Err(VisitError::VertexNotFound);
            }
            if *buffers.visited.get(seed) {
                continue;
            }
            let level = priority(seed);
            buffers.visited.set(seed, true);
            buffers.from.set(seed, None);
            buffers.reached.push(seed);
            buffers.heap.push(MinEntry {
                priority: level,
                vertex: seed,
            });
        }

        // Vertices flooded at the level being drained wait in a heap of their own: popping the
        // lower top of the two gives the same order as one heap, with shorter sifts.
        let mut order = Vec::new();
        while let Some(MinEntry {
            priority: level,
            vertex,
        }) = match (buffers.heap.peek(), buffers.drained.peek()) {
            (Some(raised), Some(lower)) if raised < lower => buffers.heap.pop(),
            (_, Some(_)) => buffers.drained.pop(),
            _ => buffers.heap.pop(),
        } {
            let from = *buffers.from.get(vertex);
            order.push((vertex, Flooded { level, from }));

            for edge in view.edges().of(vertex) {
                if *buffers.visited.get(edge.to) {
                    continue;
                }
                let next_level = priority(edge.to).max(level);
                buffers.visited.set(edge.to, true);
                buffers.from.set(edge.to, Some(vertex));
                buffers.reached.push(edge.to);
                let entry = MinEntry {
                    priority: next_level,
                    vertex: edge.to,
                };
                if next_level == level {
                    buffers.drained.push(entry);
                } else {
                    buffers.heap.push(entry);
                }
            }
        }

        Ok(order)
    }
}
