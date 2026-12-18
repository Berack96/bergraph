//! A* shortest-path visit, available for any graph, directed or undirected: Dijkstra guided
//! by a heuristic estimate of the remaining distance to `target`.

use std::fmt::{self, Debug, Formatter};

use crate::{
    edges::{EdgeView, GraphEdgeStorage},
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{SearchBuffers, VisitError, VisitResult, reconstruct_path_slice},
};

/// Shortest path from a start vertex to `target`, guided by `heuristic`: an estimate of the
/// remaining distance from a vertex to `target`. `heuristic` must be pure and never overestimate
/// the true remaining distance (be admissible), or the returned path may not be the shortest.
pub struct AStar<I: UnsignedId, H> {
    target: VertexId<I>,
    heuristic: H,
}

impl<I: UnsignedId, H> Debug for AStar<I, H> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("AStar")
            .field("target", &self.target)
            .finish_non_exhaustive()
    }
}

impl<I: UnsignedId, H> AStar<I, H>
where
    H: Fn(VertexId<I>) -> f64,
{
    /// Search for `target`, guided by `heuristic`.
    pub fn new(target: VertexId<I>, heuristic: H) -> Self {
        Self { target, heuristic }
    }

    /// Runs the visit from `start`, `cost` giving the non-negative weight of each edge.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` or the target is not in `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage<Id = I>, G: GraphView<V, S>>(
        &self,
        view: &G,
        start: VertexId<I>,
        cost: impl Fn(&EdgeView<'_, S::Edge, I, S::EdgeKey>) -> f64,
    ) -> VisitResult<Option<(Vec<VertexId<I>>, f64)>> {
        self.run::<_, _, _, false>(&mut SearchBuffers::default(), view, start, cost)
    }

    /// Same as [`visit`](Self::visit), reusing `buffers` instead of allocating new ones.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` or the target is not in `view`.
    pub fn visit_with<V: 'static, S: GraphEdgeStorage<Id = I>, G: GraphView<V, S>>(
        &self,
        buffers: &mut SearchBuffers<I>,
        view: &G,
        start: VertexId<I>,
        cost: impl Fn(&EdgeView<'_, S::Edge, I, S::EdgeKey>) -> f64,
    ) -> VisitResult<Option<(Vec<VertexId<I>>, f64)>> {
        self.run::<_, _, _, true>(buffers, view, start, cost)
    }

    fn run<
        V: 'static,
        S: GraphEdgeStorage<Id = I>,
        G: GraphView<V, S>,
        const TRACK_REACHED: bool,
    >(
        &self,
        buffers: &mut SearchBuffers<I>,
        view: &G,
        start: VertexId<I>,
        cost: impl Fn(&EdgeView<'_, S::Edge, I, S::EdgeKey>) -> f64,
    ) -> VisitResult<Option<(Vec<VertexId<I>>, f64)>> {
        if view.vertex(start).is_none() || view.vertex(self.target).is_none() {
            return Err(VisitError::VertexNotFound);
        }

        buffers.prepare(view.id_bound());
        buffers.reach::<TRACK_REACHED>(start, 0.0, None, (self.heuristic)(start));

        while let Some(entry) = buffers.heap.pop() {
            let priority = entry.priority();
            let vertex = entry.vertex;
            if vertex == self.target {
                break;
            }
            let distance = buffers.distance_of(vertex);
            // Stale entry: a shorter path to `vertex` was queued since, at a lower priority.
            // shortcut: recomputes the heuristic on every pop; keep the distance in the heap
            // entry if heuristics get expensive.
            if priority > distance + (self.heuristic)(vertex) {
                continue;
            }

            for edge in view.edges().of(vertex) {
                let next_distance = distance + cost(&edge);
                if next_distance < buffers.distance_of(edge.to) {
                    let priority = next_distance + (self.heuristic)(edge.to);
                    buffers.reach::<TRACK_REACHED>(edge.to, next_distance, Some(vertex), priority);
                }
            }
        }

        let total = buffers.distance_of(self.target);
        if !total.is_finite() {
            return Ok(None);
        }
        Ok(Some((
            reconstruct_path_slice(self.target, &buffers.previous),
            total,
        )))
    }
}
