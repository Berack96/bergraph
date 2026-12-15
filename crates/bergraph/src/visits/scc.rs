//! Strongly connected components visit, bound to directed graphs: Tarjan's algorithm in a
//! single iterative pass over [`GraphEdgeStorageDirected::children_of`].

use crate::{
    edges::GraphEdgeStorageDirected, graph::GraphView, vertices::VertexId, visits::VertexMarks,
};

/// One entry per strongly connected component, each holding its member vertices.
pub type SccComponents<I> = Vec<Vec<VertexId<I>>>;

/// Partitions every vertex the view exposes into strongly connected components: maximal sets
/// of vertices mutually reachable from one another following edge direction. Tarjan's
/// algorithm, run iteratively with explicit stacks so it never recurses, regardless of graph
/// size.
#[derive(Debug, Clone, Copy)]
pub struct StronglyConnectedComponents;

impl StronglyConnectedComponents {
    /// Runs the visit over the whole `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorageDirected, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> SccComponents<S::Id> {
        let bound = view.id_bound();
        let mut disc: VertexMarks<Option<u32>> = VertexMarks::with_len(bound, None);
        let mut low: VertexMarks<u32> = VertexMarks::with_len(bound, 0);
        let mut on_stack: VertexMarks<bool> = VertexMarks::with_len(bound, false);
        let mut timer = 0u32;

        let mut tarjan_stack: Vec<VertexId<S::Id>> = Vec::new();
        let mut neighbor_buf: Vec<VertexId<S::Id>> = Vec::new();
        let mut dfs_stack: Vec<(VertexId<S::Id>, usize, usize, usize)> = Vec::new();
        let mut components: SccComponents<S::Id> = Vec::new();

        for start in view.ids() {
            if disc.get(start).is_some() {
                continue;
            }

            disc.set(start, Some(timer));
            low.set(start, timer);
            timer += 1;
            on_stack.set(start, true);
            tarjan_stack.push(start);

            let n_start = neighbor_buf.len();
            neighbor_buf.extend(view.edges().children_of(start).map(|e| e.to));
            let n_end = neighbor_buf.len();
            dfs_stack.push((start, n_start, n_end, n_start));

            while let Some((vertex, n_start, n_end, mut cursor)) = dfs_stack.pop() {
                if cursor >= n_end {
                    neighbor_buf.truncate(n_start);
                    let v_low = *low.get(vertex);
                    if Some(v_low) == *disc.get(vertex) {
                        let mut members = Vec::new();
                        while let Some(w) = tarjan_stack.pop() {
                            on_stack.set(w, false);
                            members.push(w);
                            if w == vertex {
                                break;
                            }
                        }
                        components.push(members);
                    }
                    if let Some(&(parent, _, _, _)) = dfs_stack.last() {
                        let parent_low = (*low.get(parent)).min(v_low);
                        low.set(parent, parent_low);
                    }
                    continue;
                }

                let child = neighbor_buf[cursor];
                cursor += 1;
                dfs_stack.push((vertex, n_start, n_end, cursor));

                if let Some(child_disc) = *disc.get(child) {
                    if *on_stack.get(child) {
                        let updated = (*low.get(vertex)).min(child_disc);
                        low.set(vertex, updated);
                    }
                } else {
                    disc.set(child, Some(timer));
                    low.set(child, timer);
                    timer += 1;
                    on_stack.set(child, true);
                    tarjan_stack.push(child);

                    let c_start = neighbor_buf.len();
                    neighbor_buf.extend(view.edges().children_of(child).map(|e| e.to));
                    let c_end = neighbor_buf.len();
                    dfs_stack.push((child, c_start, c_end, c_start));
                }
            }
        }

        components
    }
}
