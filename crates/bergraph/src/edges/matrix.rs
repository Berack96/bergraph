use std::marker::PhantomData;

#[cfg(feature = "serde")]
use bergraph_derive::serde_feature;

use crate::{
    edges::{
        Edge, EdgeView, GraphEdgeStorage, GraphEdgeStorageDirected, GraphEdgeStorageDirectedMut,
        GraphEdgeStorageMut, MaybeSerde,
    },
    vertices::{UnsignedId, VertexId},
};

/// Dense adjacency matrix: a flattened, row-major `n * n` grid of cells, one per ordered
/// vertex pair. `get`/`has_edge`/`add_edge_directed`/`remove_edge_directed` are O(1) — direct
/// cell access, no scanning. `of`/`count_of` are O(n) (a row scan), and, unlike `AdjList`,
/// `parents_of`/`count_incoming` are O(n) too (a column scan) rather than O(E).
///
/// The trade-off is memory: O(V²) regardless of how many edges actually exist, and growing
/// to a higher vertex id reallocates the whole grid (O(n²)). Good fit for dense graphs with a
/// known-ish vertex count; wasteful for large sparse graphs, where `AdjList` fits better.
#[derive(Debug)]
#[cfg_attr(feature = "serde", serde_feature)]
pub struct AdjMatrix<E, I: UnsignedId> {
    cells: Vec<Option<E>>,
    size: usize,
    edge_count: usize,
    #[cfg_attr(feature = "serde", serde(skip))]
    _marker: PhantomData<I>,
}

impl<E: 'static, I: UnsignedId> AdjMatrix<E, I> {
    /// Empty storage.
    pub fn new() -> Self {
        Self {
            cells: Vec::new(),
            size: 0,
            edge_count: 0,
            _marker: PhantomData,
        }
    }

    /// Storage with the `capacity * capacity` grid allocated upfront, so adding edges between the
    /// first `capacity` vertices never grows it.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            cells: (0..capacity * capacity).map(|_| None).collect(),
            size: capacity,
            edge_count: 0,
            _marker: PhantomData,
        }
    }

    fn ensure_size(&mut self, min_size: usize) {
        if min_size <= self.size {
            return;
        }
        let new_size = self.size.saturating_mul(2).max(min_size);
        let old_size = self.size;
        let mut old_cells = std::mem::take(&mut self.cells);
        let mut new_cells: Vec<Option<E>> = Vec::with_capacity(new_size * new_size);
        new_cells.resize_with(new_size * new_size, || None);
        for row in 0..old_size {
            let src = &mut old_cells[row * old_size..(row + 1) * old_size];
            let dst = &mut new_cells[row * new_size..row * new_size + old_size];
            for (d, s) in dst.iter_mut().zip(src.iter_mut()) {
                *d = s.take();
            }
        }
        self.cells = new_cells;
        self.size = new_size;
    }
}

impl<E: 'static, I: UnsignedId> Default for AdjMatrix<E, I> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde> GraphEdgeStorage for AdjMatrix<E, I> {
    type Edge = E;
    type Id = I;
    type EdgeKey = ();

    #[inline]
    fn of(&self, id: VertexId<I>) -> impl Iterator<Item = EdgeView<'_, E, I>> {
        let row = id.id();
        let slice = if row < self.size {
            &self.cells[row * self.size..(row + 1) * self.size]
        } else {
            &[]
        };
        slice.iter().enumerate().filter_map(move |(col, cell)| {
            cell.as_ref()
                .map(|data| EdgeView::new(id, VertexId::new(col), data, ()))
        })
    }

    fn all(&self) -> impl Iterator<Item = EdgeView<'_, E, I>> {
        let size = self.size;
        let chunks = if size == 0 {
            self.cells.chunks_exact(1)
        } else {
            self.cells.chunks_exact(size)
        };
        chunks.enumerate().flat_map(move |(row, slice)| {
            let from = VertexId::new(row);
            slice.iter().enumerate().filter_map(move |(col, cell)| {
                cell.as_ref()
                    .map(|data| EdgeView::new(from, VertexId::new(col), data, ()))
            })
        })
    }

    fn get(&self, from: &VertexId<I>, to: &VertexId<I>) -> Option<&E> {
        let (row, col) = (from.id(), to.id());
        if row >= self.size || col >= self.size {
            return None;
        }
        self.cells[row * self.size + col].as_ref()
    }

    fn has_edge(&self, from: &VertexId<I>, to: &VertexId<I>) -> bool {
        self.get(from, to).is_some()
    }

    fn count(&self) -> usize {
        self.edge_count
    }

    fn count_of(&self, id: VertexId<I>) -> usize {
        let row = id.id();
        if row >= self.size {
            return 0;
        }
        self.cells[row * self.size..(row + 1) * self.size]
            .iter()
            .filter(|cell| cell.is_some())
            .count()
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde> GraphEdgeStorageMut for AdjMatrix<E, I> {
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
        Self::with_capacity(capacity)
    }

    fn with_edges(edges: Vec<Edge<E, I>>) -> Self {
        let vertex_count = edges
            .iter()
            .map(|edge| edge.from.id().max(edge.to.id()) + 1)
            .max()
            .unwrap_or(0);
        let mut matrix = Self::with_capacity(vertex_count);
        for edge in edges {
            matrix.add_edge_directed(edge.from, edge.to, edge.data);
        }
        matrix
    }

    fn add_all(&mut self, from: VertexId<I>, edges: impl IntoIterator<Item = (VertexId<I>, E)>) {
        for (to, data) in edges {
            self.add_edge_directed(from, to, data);
        }
    }

    fn remove_all(&mut self, from: VertexId<I>) -> Vec<(VertexId<I>, E)> {
        let row = from.id();
        if row >= self.size {
            return Vec::new();
        }
        let start = row * self.size;
        let mut removed = Vec::new();
        for (col, cell) in self.cells[start..start + self.size].iter_mut().enumerate() {
            if let Some(data) = cell.take() {
                self.edge_count -= 1;
                removed.push((VertexId::new(col), data));
            }
        }
        removed
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde> GraphEdgeStorageDirected
    for AdjMatrix<E, I>
{
    fn children_of(&self, id: VertexId<I>) -> impl Iterator<Item = EdgeView<'_, E, I>> {
        self.of(id)
    }

    fn parents_of(&self, id: VertexId<I>) -> impl Iterator<Item = EdgeView<'_, E, I>> {
        let col = id.id();
        let rows = if col < self.size { 0..self.size } else { 0..0 };
        rows.filter_map(move |row| {
            self.cells[row * self.size + col]
                .as_ref()
                .map(|data| EdgeView::new(VertexId::new(row), id, data, ()))
        })
    }

    fn count_incoming(&self, id: VertexId<I>) -> usize {
        let col = id.id();
        if col >= self.size {
            return 0;
        }
        (0..self.size)
            .filter(|&row| self.cells[row * self.size + col].is_some())
            .count()
    }

    fn count_outgoing(&self, id: VertexId<I>) -> usize {
        self.count_of(id)
    }
}

impl<E: 'static + MaybeSerde, I: UnsignedId + MaybeSerde> GraphEdgeStorageDirectedMut
    for AdjMatrix<E, I>
{
    fn add_edge_directed(&mut self, from: VertexId<I>, to: VertexId<I>, data: E) {
        let (row, col) = (from.id(), to.id());
        self.ensure_size(row.max(col) + 1);
        let idx = row * self.size + col;
        if self.cells[idx].is_none() {
            self.edge_count += 1;
        }
        self.cells[idx] = Some(data);
    }

    fn remove_edge_directed(&mut self, from: VertexId<I>, to: VertexId<I>) -> Option<E> {
        let (row, col) = (from.id(), to.id());
        if row >= self.size || col >= self.size {
            return None;
        }
        let removed = self.cells[row * self.size + col].take();
        if removed.is_some() {
            self.edge_count -= 1;
        }
        removed
    }
}
