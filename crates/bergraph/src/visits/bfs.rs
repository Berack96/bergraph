//! Breadth-first visit, available for any graph, directed or undirected.

use crate::{
    edges::GraphEdgeStorage,
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{Mark, Reaching, VertexMarks, VisitError, VisitResult},
};

/// Reusable buffers of the breadth-first visits: each visit touches only the vertices it reaches,
/// and allocates only when it outgrows every previous one.
#[derive(Debug)]
pub struct BfsBuffers<I: UnsignedId> {
    // A vertex is visited when its stamp is `generation`, a target when it is `generation - 1`.
    stamps: Vec<u32>,
    pub(super) generation: u32,
    /// Visited vertices in discovery order, or the path [`BfsToAny`](super::BfsToAny) found.
    pub(super) order: Vec<VertexId<I>>,
    /// Queue of `BfsToAny`: each vertex with the position of its predecessor.
    pub(super) queue: Vec<(VertexId<I>, usize)>,
    pub(super) reaching: Reaching<I>,
}

impl<I: UnsignedId> Default for BfsBuffers<I> {
    fn default() -> Self {
        Self {
            stamps: Vec::new(),
            generation: 0,
            order: Vec::new(),
            queue: Vec::new(),
            reaching: Vec::new(),
        }
    }
}

impl<I: UnsignedId> BfsBuffers<I> {
    /// Starts a new visit over ids below `len`, with every vertex unvisited.
    pub(super) fn prepare(&mut self, len: usize) {
        self.generation = self.generation.checked_add(2).unwrap_or_else(|| {
            // Stamps of past visits would match the generations about to be used again.
            self.stamps.fill(0);
            2
        });
        if self.stamps.len() < len {
            self.stamps.resize(len, 0);
        }
        self.order.clear();
        self.queue.clear();
        self.reaching.clear();
    }

    #[cold]
    #[inline(never)]
    fn grow_to(&mut self, len: usize) {
        self.stamps.resize(len, 0);
    }

    #[inline(always)]
    pub(super) fn stamp_mut(&mut self, vertex: VertexId<I>) -> &mut u32 {
        let idx = vertex.id();
        if idx >= self.stamps.len() {
            self.grow_to(idx + 1);
        }
        &mut self.stamps[idx]
    }

    /// Marks `vertex` visited, returning whether it was unvisited.
    #[inline(always)]
    pub(super) fn mark(&mut self, vertex: VertexId<I>) -> bool {
        let generation = self.generation;
        std::mem::replace(self.stamp_mut(vertex), generation) != generation
    }
}

/// Breadth-first traversal from a start vertex, returning the vertices in visit order.
#[derive(Debug, Clone, Copy)]
pub struct Bfs;

impl Bfs {
    /// Vertices reachable from `start`, in breadth-first order.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` is not in `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        start: VertexId<S::Id>,
    ) -> VisitResult<Vec<VertexId<S::Id>>> {
        if view.vertex(start).is_none() {
            return Err(VisitError::VertexNotFound);
        }

        let mut marks = VertexMarks::with_len(view.id_bound(), Mark::Unvisited);
        // Reuse `order` itself as the BFS queue with a `head` cursor — no separate `VecDeque`.
        let mut order = vec![start];
        marks.set(start, Mark::Visited);

        let mut head = 0;
        while head < order.len() {
            let current = order[head];
            head += 1;
            for edge in view.edges().of(current) {
                if *marks.get(edge.to) == Mark::Unvisited {
                    marks.set(edge.to, Mark::Visited);
                    order.push(edge.to);
                }
            }
        }

        Ok(order)
    }

    /// Same as [`visit`](Self::visit), reusing `buffers` instead of allocating new ones; the
    /// result borrows from them.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` is not in `view`.
    pub fn visit_with_buffers<'b, V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &'b mut BfsBuffers<S::Id>,
        view: &G,
        start: VertexId<S::Id>,
    ) -> VisitResult<&'b [VertexId<S::Id>]> {
        // shortcut: stops `u32::MAX` edges away from `start`, widen the depth if graphs get deeper.
        self.visit_within(buffers, view, start, u32::MAX, |_, _| false)?;
        Ok(&buffers.order)
    }

    /// Calls `stop` on each vertex at most `max_depth` edges from `start`, in breadth-first order
    /// with its depth, and returns the first one it accepts: a nearest match.
    ///
    /// ```
    /// use bergraph::{GraphBuilder, graph_edges::GraphEdgeStorageMut};
    /// use bergraph::graph_visit::{Bfs, BfsBuffers};
    ///
    /// let mut graph = GraphBuilder::<&str, ()>::new().build();
    /// let [a, b, c] = ["plain", "plain", "forest"].map(|cell| graph.add_vertex(cell));
    /// graph.edges_mut().add_edge(a, b, ());
    /// graph.edges_mut().add_edge(b, c, ());
    /// let mut buffers = BfsBuffers::default();
    ///
    /// let forest = Bfs.visit_within(&mut buffers, &graph, a, 2, |v, _| v == c).unwrap();
    /// assert_eq!(forest, Some((c, 2)));
    ///
    /// let mut in_radius = Vec::new();
    /// Bfs.visit_within(&mut buffers, &graph, a, 1, |v, _| {
    ///     in_radius.push(v);
    ///     false
    /// })
    /// .unwrap();
    /// assert_eq!(in_radius, [a, b]);
    /// ```
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` is not in `view`.
    pub fn visit_within<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &mut BfsBuffers<S::Id>,
        view: &G,
        start: VertexId<S::Id>,
        max_depth: u32,
        mut stop: impl FnMut(VertexId<S::Id>, u32) -> bool,
    ) -> VisitResult<Option<(VertexId<S::Id>, u32)>> {
        if view.vertex(start).is_none() {
            return Err(VisitError::VertexNotFound);
        }

        buffers.prepare(view.id_bound());
        buffers.mark(start);
        buffers.order.push(start);
        if stop(start, 0) {
            return Ok(Some((start, 0)));
        }

        let mut head = 0;
        for depth in 1..=max_depth {
            let level_end = buffers.order.len();
            if head == level_end {
                break;
            }
            while head < level_end {
                let current = buffers.order[head];
                head += 1;
                for edge in view.edges().of(current) {
                    if buffers.mark(edge.to) {
                        buffers.order.push(edge.to);
                        if stop(edge.to, depth) {
                            return Ok(Some((edge.to, depth)));
                        }
                    }
                }
            }
        }

        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GraphBuilder, edges::GraphEdgeStorageMut, visits::BfsToAny};

    // Inline: reaching the wrap-around through the public API takes 2^31 visits.
    #[test]
    fn stamp_wrap_around_forgets_previous_visits() {
        let mut graph = GraphBuilder::<(), ()>::new().build();
        let [a, b, c] = [(); 3].map(|()| graph.add_vertex(()));
        graph.edges_mut().add_edge(a, b, ());
        graph.edges_mut().add_edge(b, c, ());

        let mut buffers = BfsBuffers::default();
        // Leaves the stamps of the first generation, the one in use again after wrapping.
        Bfs.visit_with_buffers(&mut buffers, &graph, a).unwrap();
        let first = buffers.generation;
        buffers.generation = u32::MAX - 3;

        for expected in [u32::MAX - 1, first, first + 2] {
            let order = Bfs.visit_with_buffers(&mut buffers, &graph, a).unwrap();
            assert_eq!(order, [a, b, c]);
            assert_eq!(buffers.generation, expected);
        }

        // Stops at `a`, leaving the unreached `b` stamped as a target.
        let mut buffers = BfsBuffers::default();
        BfsToAny::new([a, b])
            .visit_with_buffers(&mut buffers, &graph, a)
            .unwrap();
        buffers.generation = u32::MAX - 1;
        let found = BfsToAny::new([c])
            .visit_with_buffers(&mut buffers, &graph, a)
            .unwrap();
        assert_eq!(found, Some((&[a, b, c][..], c)));
    }
}
