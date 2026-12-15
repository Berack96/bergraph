//! Minimum spanning tree, available for any graph, directed or undirected: reads
//! [`GraphEdgeStorage::all`] as an undirected multiset of weighted arcs, same one-way
//! caveat as [`ConnectedComponents`](super::ConnectedComponents) on a graph built one
//! direction at a time via
//! [`add_edge_directed`](crate::edges::GraphEdgeStorageDirectedMut::add_edge_directed).

use crate::{
    edges::{GraphEdgeStorage, Weighted},
    graph::GraphView,
    vertices::VertexId,
};

/// One entry per selected edge, plus its weight.
pub type MstEdges<I> = Vec<(VertexId<I>, VertexId<I>, f64)>;

/// Builds a minimum spanning forest (one tree per connected component) via Kruskal's
/// algorithm: repeatedly takes the lightest remaining edge that doesn't close a cycle.
/// Returns the selected edges and their total weight.
#[derive(Debug, Clone, Copy)]
pub struct MinimumSpanningTree;

impl MinimumSpanningTree {
    /// Runs the visit over the whole `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> (MstEdges<S::Id>, f64)
    where
        S::Edge: Weighted,
    {
        let mut bound = view.id_bound();
        let mut edges: MstEdges<S::Id> = Vec::new();
        for edge in view.edges().all() {
            if edge.from == edge.to {
                continue;
            }
            bound = bound.max(edge.from.id() + 1).max(edge.to.id() + 1);
            edges.push((edge.from, edge.to, edge.data.weight()));
        }
        // Stable sort preserves exact deterministic tie-breaking by storage edge order.
        edges.sort_by(|a, b| a.2.total_cmp(&b.2));

        // Combined parent/size array: negative values encode roots (`-size`), non-negative values
        // encode parent indices, halving cache traffic compared to separate `parent` + `rank` arrays.
        let mut dsu = vec![-1isize; bound];
        let max_edges = view.len().saturating_sub(1);
        let mut mst = Vec::with_capacity(max_edges);
        let mut total = 0.0;

        for (from, to, weight) in edges {
            let root_from = find(&mut dsu, from.id());
            let root_to = find(&mut dsu, to.id());
            if root_from != root_to {
                if dsu[root_from] > dsu[root_to] {
                    // `root_from` has smaller size (less negative): attach it under `root_to`.
                    dsu[root_to] += dsu[root_from];
                    dsu[root_from] = root_to as isize;
                } else {
                    dsu[root_from] += dsu[root_to];
                    dsu[root_to] = root_from as isize;
                }
                mst.push((from, to, weight));
                total += weight;
                if mst.len() == max_edges {
                    break;
                }
            }
        }

        (mst, total)
    }
}

/// Iterative union-find lookup with full path compression over the combined parent/size array.
#[inline]
fn find(dsu: &mut [isize], x: usize) -> usize {
    let mut root = x;
    while dsu[root] >= 0 {
        root = dsu[root] as usize;
    }
    let mut current = x;
    while current != root {
        let next = dsu[current] as usize;
        dsu[current] = root as isize;
        current = next;
    }
    root
}
