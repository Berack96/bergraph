#[cfg(feature = "serde")]
use bergraph_derive::serde_feature;

use crate::{
    edges::{
        Edge, EdgeSimple, EdgeView, GraphEdgeStorage, GraphEdgeStorageDirected,
        GraphEdgeStorageDirectedMut, GraphEdgeStorageMut, MaybeSerde,
    },
    vertices::{UnsignedId, VertexId},
};

#[derive(Debug)]
#[cfg_attr(feature = "serde", serde_feature)]
/// Growable adjacency list: each vertex keeps the target and data of its outgoing edges.
pub struct AdjList<E, I: UnsignedId> {
    edges: Vec<Vec<EdgeSimple<E, I>>>,
    edge_count: usize,
}

impl<E: 'static, I: UnsignedId> AdjList<E, I> {
    /// Empty storage.
    pub fn new() -> Self {
        Self {
            edges: Vec::new(),
            edge_count: 0,
        }
    }

    /// Empty storage with room for `capacity` vertices.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            edges: Vec::with_capacity(capacity),
            edge_count: 0,
        }
    }
}

impl<E: 'static, I: UnsignedId> Default for AdjList<E, I> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde> GraphEdgeStorage for AdjList<E, I> {
    type Edge = E;
    type Id = I;
    type EdgeKey = ();

    #[inline]
    fn of(&self, id: VertexId<I>) -> impl Iterator<Item = EdgeView<'_, E, I>> {
        let vert_id = id.id();
        self.edges
            .get(vert_id)
            .into_iter()
            .flatten()
            .map(move |edge| EdgeView::new(id, edge.to, &edge.data, ()))
    }

    fn all(&self) -> impl Iterator<Item = EdgeView<'_, E, I>> {
        self.edges.iter().enumerate().flat_map(|(from_id, edges)| {
            let from_vertex = VertexId::new(from_id);
            edges
                .iter()
                .map(move |edge| EdgeView::new(from_vertex, edge.to, &edge.data, ()))
        })
    }

    fn get(&self, from: &VertexId<I>, to: &VertexId<I>) -> Option<&E> {
        self.edges
            .get(from.id())
            .and_then(|edges| edges.iter().find(|edge| edge.to == *to))
            .map(|edge| &edge.data)
    }

    fn has_edge(&self, from: &VertexId<I>, to: &VertexId<I>) -> bool {
        self.edges
            .get(from.id())
            .is_some_and(|edges| edges.iter().any(|edge| edge.to == *to))
    }

    fn count(&self) -> usize {
        self.edge_count
    }

    #[inline]
    fn count_of(&self, id: VertexId<I>) -> usize {
        self.edges.get(id.id()).map_or(0, |edges| edges.len())
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde> GraphEdgeStorageMut for AdjList<E, I> {
    fn add_edge(&mut self, from: VertexId<I>, to: VertexId<I>, data: E)
    where
        E: Clone,
    {
        if from == to {
            self.add_edge_directed(from, to, data);
        } else {
            self.add_edge_directed(from, to, data.clone());
            self.add_edge_directed(to, from, data);
        }
    }

    fn remove_edge(&mut self, from: VertexId<I>, to: VertexId<I>) -> Option<E> {
        let removed = self.remove_edge_directed(from, to);
        if from != to {
            self.remove_edge_directed(to, from);
        }
        removed
    }

    fn with_capacity(capacity: usize) -> Self {
        Self {
            edges: Vec::with_capacity(capacity),
            edge_count: 0,
        }
    }

    fn with_edges(edges: Vec<Edge<E, I>>) -> Self {
        let Some(max_from) = edges.iter().map(|e| e.from.id()).max() else {
            return Self::new();
        };
        let vertex_count = max_from + 1;
        let mut degrees = vec![0usize; vertex_count];
        for edge in &edges {
            degrees[edge.from.id()] += 1;
        }
        let mut adj: Vec<Vec<EdgeSimple<E, I>>> =
            degrees.into_iter().map(Vec::with_capacity).collect();
        let edge_count = edges.len();
        for edge in edges {
            adj[edge.from.id()].push(EdgeSimple {
                to: edge.to,
                data: edge.data,
            });
        }
        Self {
            edges: adj,
            edge_count,
        }
    }

    fn add_all(&mut self, from: VertexId<I>, edges: impl IntoIterator<Item = (VertexId<I>, E)>) {
        let mut iter = edges.into_iter();
        let Some((first_to, first_data)) = iter.next() else {
            return;
        };
        let from_id = from.id();
        if from_id + 1 > self.edges.len() {
            self.edges.resize_with(from_id + 1, Vec::new);
        }
        let list = &mut self.edges[from_id];
        let (lower, _) = iter.size_hint();
        list.reserve(lower + 1);
        list.push(EdgeSimple {
            to: first_to,
            data: first_data,
        });
        let mut added = 1usize;
        for (to, data) in iter {
            list.push(EdgeSimple { to, data });
            added += 1;
        }
        self.edge_count += added;
    }

    fn remove_all(&mut self, from: VertexId<I>) -> Vec<(VertexId<I>, E)> {
        if let Some(edges) = self.edges.get_mut(from.id()) {
            self.edge_count -= edges.len();
            edges.drain(..).map(|edge| (edge.to, edge.data)).collect()
        } else {
            Vec::new()
        }
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde> GraphEdgeStorageDirected
    for AdjList<E, I>
{
    fn children_of(&self, id: VertexId<I>) -> impl Iterator<Item = EdgeView<'_, E, I>> {
        self.of(id)
    }

    fn parents_of(&self, id: VertexId<I>) -> impl Iterator<Item = EdgeView<'_, E, I>> {
        self.all().filter(move |edge| id == edge.to)
    }

    fn count_incoming(&self, id: VertexId<I>) -> usize {
        self.parents_of(id).count()
    }

    fn count_outgoing(&self, id: VertexId<I>) -> usize {
        self.count_of(id)
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde> GraphEdgeStorageDirectedMut
    for AdjList<E, I>
{
    fn add_edge_directed(&mut self, from: VertexId<I>, to: VertexId<I>, data: E) {
        let from = from.id();
        if from + 1 > self.edges.len() {
            self.edges.resize_with(from + 1, Vec::new);
        }
        self.edges[from].push(EdgeSimple { to, data });
        self.edge_count += 1;
    }

    fn remove_edge_directed(&mut self, from: VertexId<I>, to: VertexId<I>) -> Option<E> {
        let edges = self.edges.get_mut(from.id())?;
        let index = edges.iter().position(|edge| edge.to == to)?;
        self.edge_count -= 1;
        Some(edges.swap_remove(index).data)
    }
}
