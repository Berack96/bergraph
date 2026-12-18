//! Bellman-Ford shortest-path visit (queue-based SPFA), available for any graph, directed or
//! undirected: unlike [`Dijkstra`](super::Dijkstra), it tolerates negative edge weights and
//! reports a negative cycle reachable from the start vertex instead of a path.

use std::collections::VecDeque;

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

        let bound = view
            .id_bound()
            .max(start.id() + 1)
            .max(self.target.id() + 1);
        let mut distance = vec![f64::INFINITY; bound];
        let mut previous = vec![None; bound];
        let mut path_len = vec![0usize; bound];
        let mut in_queue = vec![false; bound];
        let mut queue = VecDeque::new();

        let start_idx = start.id();
        distance[start_idx] = 0.0;
        in_queue[start_idx] = true;
        queue.push_back(start);
        let mut reached_count = 1usize;

        while let Some(u) = queue.pop_front() {
            let u_idx = u.id();
            in_queue[u_idx] = false;
            let d_u = distance[u_idx];
            let next_len = path_len[u_idx] + 1;

            for edge in view.edges().of(u) {
                let v = edge.to;
                let v_idx = v.id();
                if v_idx >= distance.len() {
                    let new_len = v_idx + 1;
                    distance.resize(new_len, f64::INFINITY);
                    previous.resize(new_len, None);
                    path_len.resize(new_len, 0);
                    in_queue.resize(new_len, false);
                }

                let candidate = d_u + edge.data.weight();
                if candidate < distance[v_idx] {
                    if !distance[v_idx].is_finite() {
                        reached_count += 1;
                    }
                    // A simple path among `reached_count` reached vertices has at most
                    // `reached_count - 1` edges; exceeding it implies a negative cycle.
                    if next_len >= reached_count {
                        return Err(VisitError::NegativeCycle);
                    }
                    distance[v_idx] = candidate;
                    previous[v_idx] = Some(u);
                    path_len[v_idx] = next_len;
                    if !in_queue[v_idx] {
                        in_queue[v_idx] = true;
                        queue.push_back(v);
                    }
                }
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
