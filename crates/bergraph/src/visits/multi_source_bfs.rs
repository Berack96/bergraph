//! Multi-source breadth-first visit, available for any graph, directed or undirected.

use crate::{
    edges::GraphEdgeStorage,
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{BfsBuffers, Mark, VertexMarks, VisitError, VisitResult},
};

/// Distance from, and identity of, the source that reached a vertex first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reached<I: UnsignedId> {
    /// Number of edges from the source.
    pub distance: u32,
    /// The source that reaches the vertex first.
    pub source: VertexId<I>,
}

/// One `(vertex, reached)` entry per vertex a multi-source visit reached.
pub type Reaching<I> = Vec<(VertexId<I>, Reached<I>)>;

/// Same as [`Reaching`], borrowed from the visit's buffers.
type ReachingSlice<'b, I> = &'b [(VertexId<I>, Reached<I>)];

/// Breadth-first traversal from several start vertices at once: every reachable vertex is
/// attributed to whichever source's wavefront reaches it first, ties broken by `sources`
/// input order, rather than by running one BFS per source and merging the results.
#[derive(Debug, Clone, Copy)]
pub struct MultiSourceBfs;

impl MultiSourceBfs {
    /// Runs the visit; the result lists every reached vertex, sources first, in discovery
    /// order.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
    ) -> VisitResult<Reaching<S::Id>> {
        let mut marks = VertexMarks::with_len(view.id_bound(), Mark::Unvisited);
        // Reuse `order` itself as the BFS queue with a `head` cursor — no separate `VecDeque`
        // and no `Option<Reached>` table (1 byte/vertex `Mark` instead of 12 bytes/vertex).
        let mut order = Vec::new();

        for source in sources {
            if view.vertex(source).is_none() {
                return Err(VisitError::VertexNotFound);
            }
            if *marks.get(source) == Mark::Visited {
                continue;
            }
            marks.set(source, Mark::Visited);
            order.push((
                source,
                Reached {
                    distance: 0,
                    source,
                },
            ));
        }

        let mut head = 0;
        while head < order.len() {
            let (current, Reached { distance, source }) = order[head];
            head += 1;
            let next_distance = distance + 1;

            for edge in view.edges().of(current) {
                if *marks.get(edge.to) == Mark::Unvisited {
                    marks.set(edge.to, Mark::Visited);
                    order.push((
                        edge.to,
                        Reached {
                            distance: next_distance,
                            source,
                        },
                    ));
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
    /// [`VisitError::VertexNotFound`] if a source is not in `view`.
    pub fn visit_with_buffers<'b, V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        buffers: &'b mut BfsBuffers<S::Id>,
        view: &G,
        sources: impl IntoIterator<Item = VertexId<S::Id>>,
    ) -> VisitResult<ReachingSlice<'b, S::Id>> {
        buffers.prepare(view.id_bound());

        for source in sources {
            if view.vertex(source).is_none() {
                return Err(VisitError::VertexNotFound);
            }
            if buffers.mark(source) {
                let distance = 0;
                buffers
                    .reaching
                    .push((source, Reached { distance, source }));
            }
        }

        let mut head = 0;
        while head < buffers.reaching.len() {
            let (current, Reached { distance, source }) = buffers.reaching[head];
            head += 1;
            let distance = distance + 1;

            for edge in view.edges().of(current) {
                if buffers.mark(edge.to) {
                    buffers
                        .reaching
                        .push((edge.to, Reached { distance, source }));
                }
            }
        }

        Ok(&buffers.reaching)
    }
}
