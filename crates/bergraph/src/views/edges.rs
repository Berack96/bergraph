use std::fmt::{self, Debug, Formatter};

use crate::{
    VertexId,
    edges::{EdgeView, GraphEdgeStorage, GraphEdgeStorageDirected},
};

/// Edge storage seen through a vertex predicate `FV` and an edge predicate `FE`.
pub struct EdgeFilteredView<'a, V, S: GraphEdgeStorage, FV, FE> {
    edge_storage: &'a S,
    filter_edges: FE,
    vertices: &'a [V],
    filter_vertices: FV,
}

impl<V: Debug, S: GraphEdgeStorage + Debug, FV, FE> Debug for EdgeFilteredView<'_, V, S, FV, FE> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("EdgeFilteredView")
            .field("edge_storage", &self.edge_storage)
            .field("vertices", &self.vertices)
            .finish_non_exhaustive()
    }
}

impl<'a, V: 'static, S: GraphEdgeStorage, FV, FE> EdgeFilteredView<'a, V, S, FV, FE>
where
    FV: Fn(VertexId<S::Id>, &V) -> bool,
    FE: Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> bool,
{
    pub(crate) fn new(
        edge_storage: &'a S,
        filter_edges: FE,
        vertices: &'a [V],
        filter_vertices: FV,
    ) -> Self {
        Self {
            edge_storage,
            filter_edges,
            vertices,
            filter_vertices,
        }
    }

    #[inline]
    pub(crate) fn accepts_vertex(&self, id: VertexId<S::Id>, vertex: &V) -> bool {
        (self.filter_vertices)(id, vertex)
    }

    /// Whether `id` names a vertex both present in `vertices` and accepted by
    /// `filter_vertices`: an edge reaching outside this is no more "in the view" than one
    /// `filter_edges` rejects.
    #[inline]
    pub(crate) fn vertex_in_view(&self, id: VertexId<S::Id>) -> bool {
        self.vertices
            .get(id.id())
            .is_some_and(|v| (self.filter_vertices)(id, v))
    }

    #[inline]
    fn edge_in_view(&self, edge: &EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> bool {
        (self.filter_edges)(edge) && self.vertex_in_view(edge.from) && self.vertex_in_view(edge.to)
    }
}

impl<'a, V: 'static, S: GraphEdgeStorage, FV, FE> GraphEdgeStorage
    for EdgeFilteredView<'a, V, S, FV, FE>
where
    FV: Fn(VertexId<S::Id>, &V) -> bool,
    FE: Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> bool,
{
    type Edge = S::Edge;
    type Id = S::Id;
    type EdgeKey = S::EdgeKey;

    fn all(&self) -> impl Iterator<Item = EdgeView<'_, S::Edge, S::Id, S::EdgeKey>> {
        self.edge_storage
            .all()
            .filter(|edge| self.edge_in_view(edge))
    }

    fn count(&self) -> usize {
        self.all().count()
    }

    #[inline]
    fn of(
        &self,
        id: VertexId<S::Id>,
    ) -> impl Iterator<Item = EdgeView<'_, S::Edge, S::Id, S::EdgeKey>> {
        self.vertex_in_view(id)
            .then(|| {
                self.edge_storage
                    .of(id)
                    .filter(|edge| (self.filter_edges)(edge) && self.vertex_in_view(edge.to))
            })
            .into_iter()
            .flatten()
    }

    fn count_of(&self, id: VertexId<S::Id>) -> usize {
        self.of(id).count()
    }

    fn get(&self, from: &VertexId<S::Id>, to: &VertexId<S::Id>) -> Option<&S::Edge> {
        if !self.vertex_in_view(*from) || !self.vertex_in_view(*to) {
            return None;
        }
        // shortcut: scans `of(from)` (O(V) on `AdjMatrix`) to give the edge filter its key; switch
        // to a keyed `get` on the storage if filtered lookups get hot.
        self.edge_storage
            .of(*from)
            .find(|edge| edge.to == *to && (self.filter_edges)(edge))
            .map(|edge| edge.data)
    }

    fn has_edge(&self, from: &VertexId<S::Id>, to: &VertexId<S::Id>) -> bool {
        self.get(from, to).is_some()
    }
}

impl<'a, V: 'static, S: GraphEdgeStorageDirected, FV, FE> GraphEdgeStorageDirected
    for EdgeFilteredView<'a, V, S, FV, FE>
where
    FV: Fn(VertexId<S::Id>, &V) -> bool,
    FE: Fn(&EdgeView<'_, S::Edge, S::Id, S::EdgeKey>) -> bool,
{
    #[inline]
    fn children_of(
        &self,
        id: VertexId<S::Id>,
    ) -> impl Iterator<Item = EdgeView<'_, S::Edge, S::Id, S::EdgeKey>> {
        self.vertex_in_view(id)
            .then(|| {
                self.edge_storage
                    .children_of(id)
                    .filter(|edge| (self.filter_edges)(edge) && self.vertex_in_view(edge.to))
            })
            .into_iter()
            .flatten()
    }

    #[inline]
    fn parents_of(
        &self,
        id: VertexId<S::Id>,
    ) -> impl Iterator<Item = EdgeView<'_, S::Edge, S::Id, S::EdgeKey>> {
        self.vertex_in_view(id)
            .then(|| {
                self.edge_storage
                    .parents_of(id)
                    .filter(|edge| (self.filter_edges)(edge) && self.vertex_in_view(edge.from))
            })
            .into_iter()
            .flatten()
    }

    fn count_incoming(&self, id: VertexId<S::Id>) -> usize {
        self.parents_of(id).count()
    }

    fn count_outgoing(&self, id: VertexId<S::Id>) -> usize {
        self.children_of(id).count()
    }
}
