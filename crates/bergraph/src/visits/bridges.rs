//! Bridges and articulation points, available for any graph, directed or undirected: both
//! read [`GraphEdgeStorage::of`] as an undirected adjacency between simple (no parallel
//! edges) vertex pairs, same caveat as [`ConnectedComponents`](super::ConnectedComponents).

use crate::{edges::GraphEdgeStorage, graph::GraphView, vertices::VertexId, visits::VertexMarks};

/// One entry per bridge: an edge whose removal would split its component in two. Each is
/// reported once, in an arbitrary direction (undirected edges have no canonical one).
pub type BridgeEdges<I> = Vec<(VertexId<I>, VertexId<I>)>;

/// One entry per bridge: `(from, to, edge_key)` of an edge whose removal would split its component
/// in two. Each is reported once, in an arbitrary direction.
pub type BridgeEdgeKeys<I, K> = Vec<(VertexId<I>, VertexId<I>, K)>;

/// Finds every bridge in the view: an edge that is the only path between the two components
/// it would split into if removed.
#[derive(Debug, Clone, Copy)]
pub struct Bridges;

impl Bridges {
    /// Runs the visit over the whole `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> BridgeEdges<S::Id> {
        tarjan_low_link(view)
            .0
            .into_iter()
            .map(|(a, b, _)| (a, b))
            .collect()
    }

    /// Same as [`visit`](Self::visit), also returning each bridge's [`GraphEdgeStorage::EdgeKey`],
    /// avoiding a neighbor scan to recover the edge id.
    pub fn visit_edges<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> BridgeEdgeKeys<S::Id, S::EdgeKey> {
        tarjan_low_link(view).0
    }
}

/// Finds every articulation point (cut vertex) in the view: a vertex whose removal would
/// split its component in two.
#[derive(Debug, Clone, Copy)]
pub struct ArticulationPoints;

impl ArticulationPoints {
    /// Runs the visit over the whole `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> Vec<VertexId<S::Id>> {
        tarjan_low_link(view).1
    }
}

/// Tarjan's low-link DFS, run once for both [`Bridges`] and [`ArticulationPoints`]: they
/// examine the exact same DFS tree, just under different conditions on the same `disc`/`low`
/// values, so there is no reason to walk the graph twice.
#[allow(clippy::type_complexity)]
fn tarjan_low_link<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
    view: &G,
) -> (BridgeEdgeKeys<S::Id, S::EdgeKey>, Vec<VertexId<S::Id>>) {
    let bound = view.id_bound();
    let mut disc: VertexMarks<Option<u32>> = VertexMarks::with_len(bound, None);
    let mut low: VertexMarks<u32> = VertexMarks::with_len(bound, 0);
    let mut is_cut: VertexMarks<bool> = VertexMarks::with_len(bound, false);
    let mut timer = 0u32;
    let mut bridges = Vec::new();
    let mut neighbor_buf: Vec<(VertexId<S::Id>, S::EdgeKey)> = Vec::new();
    let mut stack = Vec::new();

    for root in view.ids() {
        if disc.get(root).is_some() {
            continue;
        }
        disc.set(root, Some(timer));
        low.set(root, timer);
        timer += 1;
        let mut root_children = 0u32;

        let start = neighbor_buf.len();
        neighbor_buf.extend(view.edges().of(root).map(|e| (e.to, e.key)));
        let end = neighbor_buf.len();
        stack.push((root, None, start, end, start));

        while let Some((vertex, parent, start, end, mut index)) = stack.pop() {
            if index >= end {
                neighbor_buf.truncate(start);
                if let Some((p, p_edge)) = parent {
                    let child_low = *low.get(vertex);
                    low.set(p, (*low.get(p)).min(child_low));
                    let parent_disc = disc
                        .get(p)
                        .expect("a parent is discovered before its child");
                    if child_low > parent_disc {
                        bridges.push((p, vertex, p_edge));
                    }
                    if p != root && child_low >= parent_disc {
                        is_cut.set(p, true);
                    }
                }
                continue;
            }

            let (next, edge_key) = neighbor_buf[index];
            index += 1;
            if parent.is_some_and(|(p, _)| p == next) {
                stack.push((vertex, parent, start, end, index));
            } else if let Some(next_disc) = *disc.get(next) {
                low.set(vertex, (*low.get(vertex)).min(next_disc));
                stack.push((vertex, parent, start, end, index));
            } else {
                if vertex == root {
                    root_children += 1;
                }
                disc.set(next, Some(timer));
                low.set(next, timer);
                timer += 1;
                let next_start = neighbor_buf.len();
                neighbor_buf.extend(view.edges().of(next).map(|e| (e.to, e.key)));
                let next_end = neighbor_buf.len();
                stack.push((vertex, parent, start, end, index));
                stack.push((
                    next,
                    Some((vertex, edge_key)),
                    next_start,
                    next_end,
                    next_start,
                ));
            }
        }

        if root_children > 1 {
            is_cut.set(root, true);
        }
    }

    let articulation_points = view.ids().filter(|&id| *is_cut.get(id)).collect();
    (bridges, articulation_points)
}
