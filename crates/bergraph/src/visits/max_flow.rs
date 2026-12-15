//! Maximum flow visit, bound to directed graphs with weighted capacities: Edmonds-Karp,
//! repeatedly augmenting along the shortest (fewest-arc) available path in the residual
//! graph. Capacities (edge weights) must be non-negative.

use std::collections::VecDeque;

use crate::{
    edges::{GraphEdgeStorageDirected, Weighted},
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{VertexMarks, VisitError, VisitResult},
};

/// One entry per min-cut edge: an original arc from the source side of the final residual
/// graph to the sink side.
pub type MinCutEdges<I> = Vec<(VertexId<I>, VertexId<I>)>;

#[derive(Debug, Clone, Copy)]
struct ResidualEdge<I: UnsignedId> {
    to: VertexId<I>,
    rev: usize,
    cap: f64,
}

/// Maximum flow from a start vertex to `sink`: the total flow value, and the min-cut edges
/// whose combined capacity equals it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaxFlow<I: UnsignedId> {
    sink: VertexId<I>,
}

impl<I: UnsignedId> MaxFlow<I> {
    /// Flow search towards `sink`.
    pub fn new(sink: VertexId<I>) -> Self {
        Self { sink }
    }

    /// Runs the visit from the source `start`, edge capacities from
    /// [`Weighted`](crate::graph_edges::Weighted).
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` or the sink is not in `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorageDirected<Id = I>, G: GraphView<V, S>>(
        &self,
        view: &G,
        start: VertexId<I>,
    ) -> VisitResult<(f64, MinCutEdges<I>)>
    where
        S::Edge: Weighted,
    {
        if view.vertex(start).is_none() || view.vertex(self.sink).is_none() {
            return Err(VisitError::VertexNotFound);
        }
        if start == self.sink {
            return Ok((0.0, Vec::new()));
        }

        // Indexed residual adjacency list built in a single O(V + E) pass over `all()`, avoiding
        // both `HashMap` lookups and O(V * E) `parents_of` scans on adjacency lists.
        let bound = view.id_bound();
        let mut adj: VertexMarks<Vec<ResidualEdge<I>>> = VertexMarks::with_len(bound, Vec::new());
        for edge in view.edges().all() {
            if edge.from == edge.to
                || view.vertex(edge.from).is_none()
                || view.vertex(edge.to).is_none()
            {
                continue;
            }
            let cap = edge.data.weight();
            let rev_for_from = adj.get(edge.to).len();
            let rev_for_to = adj.get(edge.from).len();
            adj.get_mut(edge.from).push(ResidualEdge {
                to: edge.to,
                rev: rev_for_from,
                cap,
            });
            adj.get_mut(edge.to).push(ResidualEdge {
                to: edge.from,
                rev: rev_for_to,
                cap: 0.0,
            });
        }

        let mut stamp: VertexMarks<u32> = VertexMarks::with_len(bound, 0);
        let mut parent_vertex: VertexMarks<Option<VertexId<I>>> =
            VertexMarks::with_len(bound, None);
        let mut parent_edge: VertexMarks<usize> = VertexMarks::with_len(bound, 0);
        let mut queue = VecDeque::new();
        let mut run = 0u32;
        let mut max_flow = 0.0;

        let final_run = loop {
            run = run.wrapping_add(1);
            if run == 0 {
                stamp.marks.fill(0);
                run = 1;
            }
            queue.clear();
            stamp.set(start, run);
            queue.push_back(start);

            let mut found_sink = false;
            while let Some(v) = queue.pop_front() {
                for (edge_idx, edge) in adj.get(v).iter().enumerate() {
                    if *stamp.get(edge.to) != run && edge.cap > 0.0 {
                        stamp.set(edge.to, run);
                        parent_vertex.set(edge.to, Some(v));
                        parent_edge.set(edge.to, edge_idx);
                        if edge.to == self.sink {
                            found_sink = true;
                            break;
                        }
                        queue.push_back(edge.to);
                    }
                }
                if found_sink {
                    break;
                }
            }

            if !found_sink {
                break run;
            }

            let mut bottleneck = f64::INFINITY;
            let mut cur = self.sink;
            while cur != start {
                let prev = parent_vertex
                    .get(cur)
                    .expect("augmenting path always has a parent");
                let e_idx = *parent_edge.get(cur);
                bottleneck = bottleneck.min(adj.get(prev)[e_idx].cap);
                cur = prev;
            }

            let mut cur = self.sink;
            while cur != start {
                let prev = parent_vertex
                    .get(cur)
                    .expect("augmenting path always has a parent");
                let e_idx = *parent_edge.get(cur);
                let rev_idx = adj.get(prev)[e_idx].rev;
                adj.get_mut(prev)[e_idx].cap -= bottleneck;
                adj.get_mut(cur)[rev_idx].cap += bottleneck;
                cur = prev;
            }
            max_flow += bottleneck;
        };

        // `all` isn't vertex-filtered, so it's checked against `view.vertex` here too: an
        // arc from a reachable in-view vertex to one a `GraphFilteredView` excludes would
        // otherwise be reported as a cut edge, even though its far endpoint isn't part of the
        // view at all.
        let min_cut: MinCutEdges<S::Id> = view
            .edges()
            .all()
            .filter(|edge| view.vertex(edge.from).is_some() && view.vertex(edge.to).is_some())
            .filter(|edge| *stamp.get(edge.from) == final_run && *stamp.get(edge.to) != final_run)
            .map(|edge| (edge.from, edge.to))
            .collect();

        Ok((max_flow, min_cut))
    }
}
