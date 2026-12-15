//! Bellman-Ford shortest-path visit, available for any graph, directed or undirected: unlike
//! [`Dijkstra`](super::Dijkstra), it tolerates negative edge weights and reports a negative
//! cycle reachable from the start vertex instead of a path.

use crate::{
    edges::{GraphEdgeStorage, Weighted},
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{VisitError, VisitResult, reconstruct_path_slice},
};

/// Shortest path from a start vertex to `target`: the vertex sequence and its total weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BellmanFord<I: UnsignedId> {
    target: VertexId<I>,
}

type WeightedEdges<I> = Vec<(VertexId<I>, VertexId<I>, f64)>;

impl<I: UnsignedId> BellmanFord<I> {
    /// Search for the shortest path to `target`.
    pub fn new(target: VertexId<I>) -> Self {
        Self { target }
    }

    /// Runs the visit from `start`, edge weights from [`Weighted`](crate::graph_edges::Weighted).
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` or the target is not in `view`,
    /// [`VisitError::NegativeCycle`] if a negative-weight cycle is reachable from `start`.
    pub fn visit<V: 'static, S: GraphEdgeStorage<Id = I>, G: GraphView<V, S>>(
        &self,
        view: &G,
        start: VertexId<I>,
    ) -> VisitResult<Option<(Vec<VertexId<I>>, f64)>>
    where
        S::Edge: Weighted,
    {
        if view.vertex(start).is_none() || view.vertex(self.target).is_none() {
            return Err(VisitError::VertexNotFound);
        }

        let edges: WeightedEdges<S::Id> = view
            .edges()
            .all()
            .map(|edge| (edge.from, edge.to, edge.data.weight()))
            .collect();

        let bound = edges
            .iter()
            .map(|&(from, to, _)| from.id().max(to.id()) + 1)
            .max()
            .unwrap_or(0)
            .max(view.id_bound());
        let mut distance = vec![f64::INFINITY; bound];
        let mut previous = vec![None; bound];
        distance[start.id()] = 0.0;

        // A shortest simple path visits each vertex at most once, so at most `V - 1` (and at most
        // `E`) relaxation rounds suffice to settle every reachable vertex without a negative cycle.
        let max_rounds = view.len().saturating_sub(1).min(edges.len());
        for _ in 0..max_rounds {
            let mut changed = false;
            for &(from, to, weight) in &edges {
                let d_from = distance[from.id()];
                if d_from.is_finite() {
                    let candidate = d_from + weight;
                    if candidate < distance[to.id()] {
                        distance[to.id()] = candidate;
                        previous[to.id()] = Some(from);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }

        // One extra round: if any edge can still be relaxed, a negative cycle reachable from
        // `start` keeps driving some distance down forever.
        for &(from, to, weight) in &edges {
            let d_from = distance[from.id()];
            if d_from.is_finite() && d_from + weight < distance[to.id()] {
                return Err(VisitError::NegativeCycle);
            }
        }

        let total = distance[self.target.id()];
        if !total.is_finite() {
            return Ok(None);
        }

        Ok(Some((
            reconstruct_path_slice(self.target, &previous),
            total,
        )))
    }
}
