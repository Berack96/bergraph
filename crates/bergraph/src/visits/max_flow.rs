//! Maximum flow visit, bound to directed graphs with weighted capacities: Dinic's algorithm
//! (level-graph BFS + iterative blocking-flow DFS with current-arc pointers) on a flat
//! CSR-style residual network. Capacities (edge weights) must be non-negative.

use crate::{
    edges::{GraphEdgeStorageDirected, Weighted},
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{VisitError, VisitResult},
};

/// One entry per min-cut edge: an original arc from the source side of the final residual
/// graph to the sink side.
pub type MinCutEdges<I> = Vec<(VertexId<I>, VertexId<I>)>;

#[derive(Debug, Clone, Copy)]
struct ResidualEdge {
    to: usize,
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

        // Collect in-view non-loop arcs once and build a flat CSR-style residual network.
        let mut raw_edges = Vec::new();
        let mut bound = view.id_bound();
        for edge in view.edges().all() {
            if edge.from == edge.to
                || view.vertex(edge.from).is_none()
                || view.vertex(edge.to).is_none()
            {
                continue;
            }
            let u = edge.from.id();
            let v = edge.to.id();
            bound = bound.max(u + 1).max(v + 1);
            raw_edges.push((edge.from, edge.to, edge.data.weight()));
        }

        let mut offsets = vec![0usize; bound + 1];
        for &(from, to, _) in &raw_edges {
            offsets[from.id() + 1] += 1;
            offsets[to.id() + 1] += 1;
        }
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }

        let mut cursor = offsets[..bound].to_vec();
        let mut edges = vec![
            ResidualEdge {
                to: 0,
                rev: 0,
                cap: 0.0,
            };
            offsets[bound]
        ];
        for &(from, to, cap) in &raw_edges {
            let u = from.id();
            let v = to.id();
            let fwd_idx = cursor[u];
            cursor[u] += 1;
            let rev_idx = cursor[v];
            cursor[v] += 1;
            edges[fwd_idx] = ResidualEdge {
                to: v,
                rev: rev_idx,
                cap,
            };
            edges[rev_idx] = ResidualEdge {
                to: u,
                rev: fwd_idx,
                cap: 0.0,
            };
        }

        const UNREACHED: u32 = u32::MAX;
        let start_idx = start.id();
        let sink_idx = self.sink.id();
        let mut level = vec![UNREACHED; bound];
        let mut queue = Vec::with_capacity(bound);
        let mut current_arc = vec![0usize; bound];
        let mut path: Vec<(usize, usize)> = Vec::new();
        let mut max_flow = 0.0;

        loop {
            // 1. Build level graph via BFS from `start_idx`.
            level.fill(UNREACHED);
            level[start_idx] = 0;
            queue.clear();
            queue.push(start_idx);

            let mut head = 0;
            while head < queue.len() {
                let u = queue[head];
                head += 1;
                let next_level = level[u] + 1;
                for edge in &edges[offsets[u]..offsets[u + 1]] {
                    if edge.cap > 0.0 && level[edge.to] == UNREACHED {
                        level[edge.to] = next_level;
                        queue.push(edge.to);
                    }
                }
            }

            if level[sink_idx] == UNREACHED {
                break;
            }

            // 2. Find a blocking flow via iterative DFS with current-arc pointers.
            current_arc.copy_from_slice(&offsets[..bound]);
            path.clear();
            let mut u = start_idx;
            loop {
                if u == sink_idx {
                    let mut bottleneck = f64::INFINITY;
                    for &(_, e_idx) in &path {
                        bottleneck = bottleneck.min(edges[e_idx].cap);
                    }
                    let mut retreat_to = path.len();
                    for (depth, &(_, e_idx)) in path.iter().enumerate() {
                        let rev_idx = edges[e_idx].rev;
                        edges[e_idx].cap -= bottleneck;
                        edges[rev_idx].cap += bottleneck;
                        if edges[e_idx].cap <= 0.0 && retreat_to == path.len() {
                            retreat_to = depth;
                        }
                    }
                    max_flow += bottleneck;
                    u = path[retreat_to].0;
                    path.truncate(retreat_to);
                    current_arc[u] += 1;
                    continue;
                }

                let end = offsets[u + 1];
                let expected_level = level[u] + 1;
                let mut advanced = false;
                while current_arc[u] < end {
                    let e_idx = current_arc[u];
                    let edge = edges[e_idx];
                    if edge.cap > 0.0 && level[edge.to] == expected_level {
                        path.push((u, e_idx));
                        u = edge.to;
                        advanced = true;
                        break;
                    }
                    current_arc[u] += 1;
                }

                if !advanced {
                    // Dead end in the current level graph: prune `u` for the rest of this phase.
                    level[u] = UNREACHED;
                    let Some((prev, _)) = path.pop() else {
                        break;
                    };
                    current_arc[prev] += 1;
                    u = prev;
                }
            }
        }

        // The last BFS failed to reach `sink_idx`, so `level[v] != UNREACHED` is the exact
        // source-side reachable set in the final residual graph.
        let min_cut: MinCutEdges<S::Id> = raw_edges
            .into_iter()
            .filter(|&(from, to, _)| level[from.id()] != UNREACHED && level[to.id()] == UNREACHED)
            .map(|(from, to, _)| (from, to))
            .collect();

        Ok((max_flow, min_cut))
    }
}
