use crate::{
    edges::{
        Edge, EdgeSimple, EdgeView, GraphEdgeStorage, GraphEdgeStorageDirected,
        GraphEdgeStorageDirectedMut, GraphEdgeStorageMut, MaybeSerde,
    },
    vertices::{UnsignedId, VertexId},
};

// Not `#[serde_feature]`: `[Option<EdgeSimple<E, I>>; N]` has a const-generic size N, and
// serde's derive can't generate (de)serialize impls for an array whose size is generic.
#[derive(Clone, Debug)]
/// Adjacency list with at most `N` outgoing edges per vertex, stored inline without a per-vertex
/// allocation.
///
/// # Panics
///
/// Adding an edge to a vertex that already has `N` outgoing edges panics.
pub struct AdjListFixed<E, I: UnsignedId, const N: usize> {
    edges: Vec<[Option<EdgeSimple<E, I>>; N]>,
    edge_count: usize,
}
impl<E: 'static, I: UnsignedId, const N: usize> AdjListFixed<E, I, N> {
    /// Empty storage.
    pub fn new() -> Self {
        Self {
            edges: Vec::new(),
            edge_count: 0,
        }
    }
}

impl<E: 'static, I: UnsignedId, const N: usize> Default for AdjListFixed<E, I, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde, const N: usize> GraphEdgeStorage
    for AdjListFixed<E, I, N>
{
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
            .map_while(move |edge| {
                edge.as_ref()
                    .map(|edge| EdgeView::new(id, edge.to, &edge.data, ()))
            })
    }

    fn all(&self) -> impl Iterator<Item = EdgeView<'_, E, I>> {
        self.edges.iter().enumerate().flat_map(|(from_id, edges)| {
            let from_vertex = VertexId::new(from_id);
            edges.iter().map_while(move |edge| {
                edge.as_ref()
                    .map(|edge| EdgeView::new(from_vertex, edge.to, &edge.data, ()))
            })
        })
    }

    fn get(&self, from: &VertexId<I>, to: &VertexId<I>) -> Option<&E> {
        self.edges
            .get(from.id())?
            .iter()
            .map_while(|edge| edge.as_ref())
            .find(|edge| edge.to == *to)
            .map(|edge| &edge.data)
    }

    fn has_edge(&self, from: &VertexId<I>, to: &VertexId<I>) -> bool {
        self.edges.get(from.id()).is_some_and(|edges| {
            edges
                .iter()
                .map_while(|edge| edge.as_ref())
                .any(|edge| edge.to == *to)
        })
    }

    fn count(&self) -> usize {
        self.edge_count
    }

    fn count_of(&self, id: VertexId<I>) -> usize {
        self.edges
            .get(id.id())
            .map(|edges| edges.iter().take_while(|edge| edge.is_some()).count())
            .unwrap_or(0)
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde, const N: usize> GraphEdgeStorageMut
    for AdjListFixed<E, I, N>
{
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
        let vertex_count = edges.iter().map(|e| e.from.id() + 1).max().unwrap_or(0);
        let mut adj_list = Self::with_capacity(vertex_count);
        for edge in edges {
            adj_list.add_edge_directed(edge.from, edge.to, edge.data);
        }
        adj_list
    }

    fn add_all(&mut self, from: VertexId<I>, edges: impl IntoIterator<Item = (VertexId<I>, E)>) {
        for (to, data) in edges {
            self.add_edge_directed(from, to, data);
        }
    }

    fn remove_all(&mut self, from: VertexId<I>) -> Vec<(VertexId<I>, E)> {
        let edges = self.edges.get_mut(from.id());
        if let Some(edges) = edges {
            let mut removed_edges = Vec::new();
            for edge in edges.iter_mut() {
                if let Some(edge) = edge.take() {
                    self.edge_count -= 1;
                    removed_edges.push((edge.to, edge.data));
                }
            }
            removed_edges
        } else {
            Vec::new()
        }
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde, const N: usize> GraphEdgeStorageDirected
    for AdjListFixed<E, I, N>
{
    fn children_of(&self, id: VertexId<I>) -> impl Iterator<Item = EdgeView<'_, E, I>> {
        self.of(id)
    }

    fn parents_of(&self, id: VertexId<I>) -> impl Iterator<Item = EdgeView<'_, E, I>> {
        self.all().filter(move |edge| edge.to == id)
    }

    fn count_incoming(&self, id: VertexId<I>) -> usize {
        self.all().filter(|edge| edge.to == id).count()
    }

    fn count_outgoing(&self, id: VertexId<I>) -> usize {
        self.count_of(id)
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde, const N: usize>
    GraphEdgeStorageDirectedMut for AdjListFixed<E, I, N>
{
    fn add_edge_directed(&mut self, from: VertexId<I>, to: VertexId<I>, data: E) {
        let from = from.id();
        if from + 1 > self.edges.len() {
            self.edges
                .resize_with(from + 1, || std::array::from_fn(|_| None));
        }
        let edge = self.edges[from]
            .iter_mut()
            .find(|edge| edge.is_none())
            .expect("maximum degree exceeded");
        *edge = Some(EdgeSimple { to, data });
        self.edge_count += 1;
    }

    fn remove_edge_directed(&mut self, from: VertexId<I>, to: VertexId<I>) -> Option<E> {
        let edges = self.edges.get_mut(from.id())?;
        let mut pos = None;
        let mut last = 0;
        for (i, slot) in edges.iter().enumerate() {
            let Some(edge) = slot else {
                break;
            };
            if pos.is_none() && edge.to == to {
                pos = Some(i);
            }
            last = i;
        }
        let pos = pos?;
        let removed = edges[pos].take().map(|edge| edge.data);
        if pos != last {
            edges[pos] = edges[last].take();
        }
        self.edge_count -= 1;
        removed
    }
}
