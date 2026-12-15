//! Transitive closure, bound to directed graphs: the full reachability relation, computed by
//! running a breadth-first visit from every vertex via
//! [`GraphEdgeStorageDirected::children_of`], O(V * (V + E)) in total, fine for answering many
//! "can X reach Y" queries once built but expensive to build on a large graph.

use crate::{
    edges::GraphEdgeStorageDirected, graph::GraphView, vertices::VertexId, visits::VertexMarks,
};

/// One entry per vertex, holding every vertex reachable from it. A vertex appears in its own
/// entry only if it lies on a cycle reachable from itself.
pub type Reachability<I> = Vec<(VertexId<I>, Vec<VertexId<I>>)>;

/// Computes the transitive closure of the view: for every vertex, every vertex reachable from
/// it following edge direction.
#[derive(Debug, Clone, Copy)]
pub struct TransitiveClosure;

impl TransitiveClosure {
    /// Runs the visit over the whole `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorageDirected, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> Reachability<S::Id> {
        let mut stamp: VertexMarks<u32> = VertexMarks::with_len(view.id_bound(), 0);
        let mut run = 0u32;
        let mut result = Vec::with_capacity(view.len());

        for source in view.ids() {
            run = run.wrapping_add(1);
            if run == 0 {
                stamp.marks.fill(0);
                run = 1;
            }
            // Reuse `reached` itself as the BFS queue with a `head` cursor — no separate `VecDeque`.
            let mut reached = Vec::new();
            let mut source_reached = false;

            stamp.set(source, run);
            for edge in view.edges().children_of(source) {
                if edge.to == source {
                    if !source_reached {
                        source_reached = true;
                        reached.push(source);
                    }
                } else if *stamp.get(edge.to) != run {
                    stamp.set(edge.to, run);
                    reached.push(edge.to);
                }
            }

            let mut head = 0;
            while head < reached.len() {
                let current = reached[head];
                head += 1;
                if current == source {
                    // Source was already expanded above; never re-explore it.
                    continue;
                }
                for edge in view.edges().children_of(current) {
                    if edge.to == source {
                        if !source_reached {
                            source_reached = true;
                            reached.push(source);
                        }
                    } else if *stamp.get(edge.to) != run {
                        stamp.set(edge.to, run);
                        reached.push(edge.to);
                    }
                }
            }

            result.push((source, reached));
        }

        result
    }
}
