//! Undirected connected-components visit, available for any graph, directed or undirected.

use crate::{
    edges::GraphEdgeStorage,
    graph::GraphView,
    vertices::VertexId,
    visits::{Mark, VertexMarks},
};

/// One entry per connected component, each holding its member vertices.
pub type Components<I> = Vec<Vec<VertexId<I>>>;

/// Partitions every vertex the view exposes into connected components, treating
/// [`GraphEdgeStorage::of`] as an undirected adjacency: on a graph built one direction at a
/// time via [`add_edge_directed`](crate::edges::GraphEdgeStorageDirectedMut::add_edge_directed),
/// this follows outgoing edges only, same as [`Bfs`](super::Bfs). To restrict which vertices
/// or edges count, run this over a [`GraphFilteredView`](crate::graph_view::GraphFilteredView)
/// instead of filtering inside the visit.
#[derive(Debug, Clone, Copy)]
pub struct ConnectedComponents;

impl ConnectedComponents {
    /// Runs the visit over the whole `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> Components<S::Id> {
        let mut marks = VertexMarks::with_len(view.id_bound(), Mark::Unvisited);
        let mut components = Vec::new();
        let mut stack = Vec::new();

        for start in view.ids() {
            if *marks.get(start) == Mark::Visited {
                continue;
            }

            let mut component = Vec::new();
            stack.push(start);
            marks.set(start, Mark::Visited);

            while let Some(current) = stack.pop() {
                component.push(current);
                for edge in view.edges().of(current) {
                    if *marks.get(edge.to) == Mark::Unvisited {
                        marks.set(edge.to, Mark::Visited);
                        stack.push(edge.to);
                    }
                }
            }
            components.push(component);
        }

        components
    }

    /// Labels each vertex the view exposes with the first vertex of its component, in `ids`
    /// order; indexed by vertex id up to [`id_bound`](GraphView::id_bound), `None` outside the view.
    pub fn labels<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> Vec<Option<VertexId<S::Id>>> {
        let mut labels = VertexMarks::with_len(view.id_bound(), None);
        let mut stack = Vec::new();

        for start in view.ids() {
            if labels.get(start).is_some() {
                continue;
            }
            stack.push(start);
            labels.set(start, Some(start));
            while let Some(current) = stack.pop() {
                for edge in view.edges().of(current) {
                    if labels.get(edge.to).is_none() {
                        labels.set(edge.to, Some(start));
                        stack.push(edge.to);
                    }
                }
            }
        }

        labels.marks
    }

    /// Assigns each vertex the view exposes a dense component index `0..count`, in order of each
    /// component's lowest vertex id; indexed by vertex id up to [`id_bound`](GraphView::id_bound),
    /// `None` outside the view. Returns `(ids, count)`.
    pub fn component_ids<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
    ) -> (Vec<Option<u32>>, usize) {
        let mut ids = VertexMarks::with_len(view.id_bound(), None);
        let mut stack = Vec::new();
        let mut count = 0usize;

        for start in view.ids() {
            if ids.get(start).is_some() {
                continue;
            }
            let id = u32::try_from(count).expect("component count fits u32");
            count += 1;
            stack.push(start);
            ids.set(start, Some(id));
            while let Some(current) = stack.pop() {
                for edge in view.edges().of(current) {
                    if ids.get(edge.to).is_none() {
                        ids.set(edge.to, Some(id));
                        stack.push(edge.to);
                    }
                }
            }
        }

        (ids.marks, count)
    }

    /// Streams `(component_id, vertex)` into `on_vertex` for every vertex the view exposes,
    /// returning the number of components, without allocating the component vectors.
    pub fn visit_each<V: 'static, S: GraphEdgeStorage, G: GraphView<V, S>>(
        &self,
        view: &G,
        mut on_vertex: impl FnMut(usize, VertexId<S::Id>),
    ) -> usize {
        let mut marks = VertexMarks::with_len(view.id_bound(), Mark::Unvisited);
        let mut stack = Vec::new();
        let mut count = 0usize;

        for start in view.ids() {
            if *marks.get(start) == Mark::Visited {
                continue;
            }
            let id = count;
            count += 1;
            stack.push(start);
            marks.set(start, Mark::Visited);

            while let Some(current) = stack.pop() {
                on_vertex(id, current);
                for edge in view.edges().of(current) {
                    if *marks.get(edge.to) == Mark::Unvisited {
                        marks.set(edge.to, Mark::Visited);
                        stack.push(edge.to);
                    }
                }
            }
        }

        count
    }
}
