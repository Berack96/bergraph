//! Minimum spanning tree, available for any graph, directed or undirected: reads
//! [`GraphEdgeStorage::all`] as an undirected multiset of weighted arcs, same one-way
//! caveat as [`ConnectedComponents`](super::ConnectedComponents) on a graph built one
//! direction at a time via
//! [`add_edge_directed`](crate::edges::GraphEdgeStorageDirectedMut::add_edge_directed).

use crate::{
    edges::{GraphEdgeStorage, Weighted},
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::VertexMarks,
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
        let mut edges: MstEdges<S::Id> = view
            .edges()
            .all()
            .map(|edge| (edge.from, edge.to, edge.data.weight()))
            .collect();
        edges.sort_by(|a, b| a.2.total_cmp(&b.2));

        let bound = view.id_bound();
        let mut parent: VertexMarks<Option<VertexId<S::Id>>> = VertexMarks::with_len(bound, None);
        let mut rank: VertexMarks<u8> = VertexMarks::with_len(bound, 0);
        let max_edges = view.len().saturating_sub(1);
        let mut mst = Vec::with_capacity(max_edges);
        let mut total = 0.0;

        for (from, to, weight) in edges {
            if from == to {
                continue;
            }
            let root_from = find(&mut parent, from);
            let root_to = find(&mut parent, to);
            if root_from != root_to {
                let rank_from = *rank.get(root_from);
                let rank_to = *rank.get(root_to);
                if rank_from < rank_to {
                    parent.set(root_from, Some(root_to));
                } else if rank_from > rank_to {
                    parent.set(root_to, Some(root_from));
                } else {
                    parent.set(root_to, Some(root_from));
                    rank.set(root_from, rank_from + 1);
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

/// Union-find lookup with path compression, iterative to keep the depth bounded regardless of
/// graph size. Keyed by raw vertex id via [`VertexMarks`] rather than a `Vec` sized to
/// `view.len()`, since ids from a [`GraphFilteredView`](crate::views::GraphFilteredView) aren't
/// contiguous in `0..view.len()`. A vertex with no parent recorded is its own root.
fn find<I: UnsignedId>(
    parent: &mut VertexMarks<Option<VertexId<I>>>,
    x: VertexId<I>,
) -> VertexId<I> {
    let mut root = x;
    while let Some(next) = *parent.get(root) {
        root = next;
    }
    let mut current = x;
    while current != root {
        let next = parent
            .get(current)
            .expect("non-root node has a parent link");
        parent.set(current, Some(root));
        current = next;
    }
    root
}
