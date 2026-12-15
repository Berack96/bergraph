//! Eccentricity and diameter, available for any graph, directed or undirected: a breadth-first
//! visit from every vertex via [`GraphEdgeStorage::of`], where an unreachable vertex
//! contributes no distance, so on a disconnected graph each vertex's eccentricity is the
//! farthest distance within its own reach, not infinity.

use std::collections::VecDeque;

use crate::{edges::GraphEdgeStorage, graph::GraphView, vertices::VertexId, visits::VertexMarks};

/// One entry per vertex, its eccentricity: the greatest shortest-path distance from it to any
/// vertex it can reach.
pub type Eccentricities<I> = Vec<(VertexId<I>, u32)>;

/// Computes the eccentricity of every vertex the view exposes, and the graph's diameter: the
/// greatest eccentricity among them. `None` diameter only for an empty graph.
#[derive(Debug, Clone, Copy)]
pub struct Eccentricity;

impl Eccentricity {
    /// Runs the visit over the whole `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> (Eccentricities<S::Id>, Option<u32>) {
        let bound = view.id_bound();
        let mut eccentricities = Vec::with_capacity(view.len());
        let mut diameter = None;
        let mut stamp: VertexMarks<u32> = VertexMarks::with_len(bound, 0);
        let mut distance: VertexMarks<u32> = VertexMarks::with_len(bound, 0);
        let mut queue = VecDeque::new();
        let mut run = 0u32;

        for source in view.ids() {
            run = run.wrapping_add(1);
            if run == 0 {
                stamp.marks.fill(0);
                run = 1;
            }
            let mut farthest = 0u32;

            stamp.set(source, run);
            distance.set(source, 0);
            queue.push_back(source);

            while let Some(v) = queue.pop_front() {
                let dv = *distance.get(v);
                farthest = farthest.max(dv);
                for edge in view.edges().of(v) {
                    if *stamp.get(edge.to) != run {
                        stamp.set(edge.to, run);
                        distance.set(edge.to, dv + 1);
                        queue.push_back(edge.to);
                    }
                }
            }

            eccentricities.push((source, farthest));
            diameter = Some(diameter.unwrap_or(0).max(farthest));
        }

        (eccentricities, diameter)
    }
}
