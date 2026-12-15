//! Betweenness centrality, available for any graph, directed or undirected: Brandes'
//! algorithm run over unweighted shortest paths, reading [`GraphEdgeStorage::of`] as an
//! adjacency between simple (no parallel edges) vertex pairs, same caveat as
//! [`Bridges`](super::Bridges).

use std::collections::VecDeque;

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
        let bound = view.id_bound();
        let mut score: VertexMarks<f64> = VertexMarks::with_len(bound, 0.0);
        let mut distance: VertexMarks<Option<u32>> = VertexMarks::with_len(bound, None);
        let mut sigma: VertexMarks<f64> = VertexMarks::with_len(bound, 0.0);
        let mut predecessors: VertexMarks<Vec<VertexId<S::Id>>> =
            VertexMarks::with_len(bound, Vec::new());
        let mut delta: VertexMarks<f64> = VertexMarks::with_len(bound, 0.0);
        let mut order = Vec::new();
        let mut queue = VecDeque::new();

        for source in view.ids() {
            distance.set(source, Some(0));
            sigma.set(source, 1.0);
            queue.push_back(source);

            while let Some(v) = queue.pop_front() {
                order.push(v);
                let dv: u32 = distance.get(v).expect("queued vertices have a distance");
                let sigma_v = *sigma.get(v);

                for edge in view.edges().of(v) {
                    let w = edge.to;
                    if distance.get(w).is_none() {
                        distance.set(w, Some(dv + 1));
                        queue.push_back(w);
                    }
                    if *distance.get(w) == Some(dv + 1) {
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
                distance.set(w, None);
                sigma.set(w, 0.0);
                delta.set(w, 0.0);
                predecessors.get_mut(w).clear();
            }
        }

        view.ids().map(|id| (id, *score.get(id))).collect()
    }
}
