//! Topological sort, bound to directed graphs: Kahn's algorithm needs in-degree via
//! [`GraphEdgeStorageDirected::count_incoming`].

use crate::{
    edges::GraphEdgeStorageDirected, graph::GraphView, vertices::VertexId, visits::VertexMarks,
};

/// Topologically sorts every vertex the view exposes: an order where every edge goes from an
/// earlier vertex to a later one. `None` if the graph has a cycle, since no such order exists.
#[derive(Debug, Clone, Copy)]
pub struct TopologicalSort;

impl TopologicalSort {
    /// Runs the visit over the whole `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorageDirected, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> Option<Vec<VertexId<S::Id>>> {
        // Computed from `children_of` on each in-view vertex, rather than `count_incoming`
        // directly: the latter isn't vertex-filtered, so it would count arcs from predecessors
        // a `GraphFilteredView` excludes, which then never arrive to decrement it to 0.
        let mut in_degree: VertexMarks<usize> = VertexMarks::with_len(view.id_bound(), 0);
        for vertex in view.ids() {
            for edge in view.edges().children_of(vertex) {
                if view.vertex(edge.to).is_some() {
                    *in_degree.get_mut(edge.to) += 1;
                }
            }
        }

        // Reuse `order` itself as the Kahn queue with a `head` cursor — no separate `VecDeque`.
        let mut order: Vec<VertexId<S::Id>> = Vec::with_capacity(view.len());
        order.extend(view.ids().filter(|&v| *in_degree.get(v) == 0));

        let mut head = 0;
        while head < order.len() {
            let vertex = order[head];
            head += 1;
            for edge in view.edges().children_of(vertex) {
                if view.vertex(edge.to).is_none() {
                    continue;
                }
                let deg = in_degree.get_mut(edge.to);
                *deg -= 1;
                if *deg == 0 {
                    order.push(edge.to);
                }
            }
        }

        if order.len() == view.len() {
            Some(order)
        } else {
            None
        }
    }
}
