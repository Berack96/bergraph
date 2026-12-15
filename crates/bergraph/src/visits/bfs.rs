//! Breadth-first visit, available for any graph, directed or undirected.

use crate::{
    edges::GraphEdgeStorage,
    graph::GraphView,
    vertices::VertexId,
    visits::{Mark, VertexMarks, VisitError, VisitResult},
};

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
}
