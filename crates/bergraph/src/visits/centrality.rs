//! Betweenness centrality, available for any graph, directed or undirected: Brandes'
//! algorithm run over unweighted shortest paths, reading [`GraphEdgeStorage::of`] as an
//! adjacency between simple (no parallel edges) vertex pairs, same caveat as
//! [`Bridges`](super::Bridges).

use crate::{edges::GraphEdgeStorage, graph::GraphView, vertices::VertexId, visits::VertexMarks};

/// One entry per vertex, its betweenness centrality score: how often it sits on a shortest
/// path between two other vertices, summed over every ordered pair that has one.
pub type Centrality<I> = Vec<(VertexId<I>, f64)>;

/// Computes betweenness centrality for every vertex the view exposes, via Brandes'
/// algorithm on unweighted shortest paths.
#[derive(Debug, Clone, Copy)]
pub struct BetweennessCentrality;

impl BetweennessCentrality {
    /// Runs the visit over the whole `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> Centrality<S::Id> {
        const UNREACHED: u32 = u32::MAX;
        let bound = view.id_bound();
        let mut score: VertexMarks<f64> = VertexMarks::with_len(bound, 0.0);
        let mut distance: VertexMarks<u32> = VertexMarks::with_len(bound, UNREACHED);
        let mut sigma: VertexMarks<f64> = VertexMarks::with_len(bound, 0.0);
        let mut predecessors: VertexMarks<Vec<VertexId<S::Id>>> =
            VertexMarks::with_len(bound, Vec::new());
        let mut delta: VertexMarks<f64> = VertexMarks::with_len(bound, 0.0);
        // Reuse `order` as the BFS queue with a `head` cursor — no separate `VecDeque`.
        let mut order = Vec::new();

        for source in view.ids() {
            distance.set(source, 0);
            sigma.set(source, 1.0);
            order.push(source);

            let mut head = 0;
            while head < order.len() {
                let v = order[head];
                head += 1;
                let next_d = *distance.get(v) + 1;
                let sigma_v = *sigma.get(v);

                for edge in view.edges().of(v) {
                    let w = edge.to;
                    let mut dw = *distance.get(w);
                    if dw == UNREACHED {
                        distance.set(w, next_d);
                        order.push(w);
                        dw = next_d;
                    }
                    if dw == next_d {
                        *sigma.get_mut(w) += sigma_v;
                        predecessors.get_mut(w).push(v);
                    }
                }
            }

            for &w in order.iter().rev() {
                let coefficient = (1.0 + *delta.get(w)) / *sigma.get(w);
                for &v in predecessors.get(w) {
                    *delta.get_mut(v) += *sigma.get(v) * coefficient;
                }
                if w != source {
                    *score.get_mut(w) += *delta.get(w);
                }
            }

            for w in order.drain(..) {
                distance.set(w, UNREACHED);
                sigma.set(w, 0.0);
                delta.set(w, 0.0);
                predecessors.get_mut(w).clear();
            }
        }

        view.ids().map(|id| (id, *score.get(id))).collect()
    }
}
