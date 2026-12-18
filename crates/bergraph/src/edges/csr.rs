use std::fmt;

#[cfg(feature = "serde")]
use bergraph_derive::serde_feature;

use crate::{
    edges::{EdgeId, EdgeView, GraphEdgeStorage, GraphEdgeStorageDirected, MaybeSerde},
    vertices::{UnsignedId, VertexId},
};

type ReverseEdges<VI, EI> = Vec<(VertexId<VI>, EdgeId<EI>)>;

/// Static Compressed Sparse Row storage, built once from a full edge list. An edge's position in
/// the packed arrays is its [`EdgeId`]; its data `E` is stored there too, free when `E = ()`.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", serde_feature)]
#[cfg_attr(feature = "serde", serde(try_from = "CsrArrays<E, VI, EI>"))]
pub struct AdjCsr<E = (), VI: UnsignedId = u32, EI: UnsignedId = u32> {
    offsets: Vec<EI>,
    targets: Vec<VertexId<VI>>,
    data: Vec<E>,
    twins: Vec<EdgeId<EI>>,
    // Directed only: the incoming edges of each vertex, in edge id order, indexed like `offsets`.
    #[cfg_attr(feature = "serde", serde(skip))]
    in_offsets: Vec<EI>,
    #[cfg_attr(feature = "serde", serde(skip))]
    in_edges: ReverseEdges<VI, EI>,
}

/// The serialized arrays of an [`AdjCsr`], checked by its `TryFrom` before they become one.
#[cfg(feature = "serde")]
#[derive(serde::Deserialize)]
struct CsrArrays<E, VI: UnsignedId, EI: UnsignedId> {
    offsets: Vec<EI>,
    targets: Vec<VertexId<VI>>,
    data: Vec<E>,
    twins: Vec<EdgeId<EI>>,
}

#[cfg(feature = "serde")]
impl<E, VI: UnsignedId, EI: UnsignedId> TryFrom<CsrArrays<E, VI, EI>> for AdjCsr<E, VI, EI> {
    type Error = &'static str;

    fn try_from(arrays: CsrArrays<E, VI, EI>) -> Result<Self, Self::Error> {
        let CsrArrays {
            offsets,
            targets,
            data,
            twins,
        } = arrays;
        let vertex_count = offsets
            .len()
            .checked_sub(1)
            .ok_or("csr offsets are empty")?;
        if VI::try_from_usize(vertex_count).is_none() {
            return Err("csr vertex count does not fit the vertex id type");
        }
        if offsets[0].to_usize() != 0
            || offsets
                .windows(2)
                .any(|w| w[0].to_usize() > w[1].to_usize())
            || offsets[vertex_count].to_usize() != targets.len()
        {
            return Err("csr offsets do not partition the edges");
        }
        if data.len() != targets.len() {
            return Err("csr edge data and targets differ in length");
        }
        if targets.iter().any(|to| to.id() >= vertex_count) {
            return Err("csr edge target is not below the vertex count");
        }
        if !twins.is_empty() {
            // An involution where each twin points back at its edge's source makes every pair
            // reverse half-edges; a self-loop is its own twin. Twin data is not compared.
            let consistent = twins.len() == targets.len()
                && (0..vertex_count).all(|from| {
                    Self::range_in(&offsets, VertexId::new(from)).all(|edge| {
                        let twin = twins[edge].id();
                        twin < twins.len()
                            && twins[twin].id() == edge
                            && targets[twin].id() == from
                            && (targets[edge].id() != from || twin == edge)
                    })
                });
            if !consistent {
                return Err("csr twins are not reverse half-edges of each other");
            }
        }
        let (in_offsets, in_edges) = if twins.is_empty() {
            Self::reverse_index(vertex_count, &offsets, &targets)
        } else {
            (Vec::new(), Vec::new())
        };
        Ok(Self {
            offsets,
            targets,
            data,
            twins,
            in_offsets,
            in_edges,
        })
    }
}

/// Why an edge list cannot become an [`AdjCsr`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsrError {
    /// The vertex count does not fit the vertex id type.
    TooManyVertices,
    /// The edge count does not fit the edge index type.
    TooManyEdges,
    /// An edge endpoint is not below the vertex count.
    VertexOutOfRange,
    /// The input edges were not sorted in non-decreasing order of source vertex.
    EdgesNotSorted,
}

impl fmt::Display for CsrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooManyVertices => "vertex count does not fit the vertex id type",
            Self::TooManyEdges => "edge count does not fit the edge index type",
            Self::VertexOutOfRange => "edge endpoint is not below the vertex count",
            Self::EdgesNotSorted => "edges are not sorted in non-decreasing order of source vertex",
        })
    }
}

impl std::error::Error for CsrError {}

impl<E, VI: UnsignedId, EI: UnsignedId> AdjCsr<E, VI, EI> {
    /// Directed graph with one edge per `(from, to, data)`; returns the id of each input edge,
    /// in order.
    ///
    /// # Errors
    ///
    /// [`CsrError::TooManyVertices`] or [`CsrError::TooManyEdges`] if a count does not fit its
    /// index type, [`CsrError::VertexOutOfRange`] if an endpoint is not below `vertex_count`.
    pub fn directed(
        vertex_count: usize,
        edges: &[(VertexId<VI>, VertexId<VI>, E)],
    ) -> Result<(Self, Vec<EdgeId<EI>>), CsrError>
    where
        E: Clone,
    {
        Self::build(vertex_count, edges, false, true)
    }

    /// Directed graph without building the incoming-edge reverse index.
    ///
    /// Opt-in optimization for directed graphs that only traverse outgoing edges (`of` /
    /// `children_of`), cutting build time roughly in half and reducing memory usage. Calling
    /// `parents_of` or `count_incoming` still works, falling back to an O(E) scan.
    ///
    /// # Errors
    ///
    /// [`CsrError::TooManyVertices`] or [`CsrError::TooManyEdges`] if a count does not fit its
    /// index type, [`CsrError::VertexOutOfRange`] if an endpoint is not below `vertex_count`.
    pub fn directed_forward_only(
        vertex_count: usize,
        edges: &[(VertexId<VI>, VertexId<VI>, E)],
    ) -> Result<(Self, Vec<EdgeId<EI>>), CsrError>
    where
        E: Clone,
    {
        Self::build(vertex_count, edges, false, false)
    }

    /// Directed graph built in a single streaming pass from `edges` already sorted in
    /// non-decreasing order of source vertex (`from`).
    ///
    /// Opt-in optimization when edges are generated or pre-sorted by source vertex: avoids the
    /// counting-sort scatter pass and temporary index buffers. Because edges keep their input
    /// order, input edge `i` always has [`EdgeId::new(i)`](EdgeId::new).
    ///
    /// # Errors
    ///
    /// [`CsrError::TooManyVertices`] or [`CsrError::TooManyEdges`] if a count does not fit its
    /// index type, [`CsrError::VertexOutOfRange`] if an endpoint is not below `vertex_count`, or
    /// [`CsrError::EdgesNotSorted`] if a source vertex decreases.
    pub fn directed_from_sorted(
        vertex_count: usize,
        edges: &[(VertexId<VI>, VertexId<VI>, E)],
    ) -> Result<Self, CsrError>
    where
        E: Clone,
    {
        Self::build_directed_sorted(vertex_count, edges, true)
    }

    /// Like [`directed_from_sorted`](Self::directed_from_sorted), also skipping the incoming-edge
    /// reverse index (as [`directed_forward_only`](Self::directed_forward_only)).
    ///
    /// # Errors
    ///
    /// Same as [`directed_from_sorted`](Self::directed_from_sorted).
    pub fn directed_from_sorted_forward_only(
        vertex_count: usize,
        edges: &[(VertexId<VI>, VertexId<VI>, E)],
    ) -> Result<Self, CsrError>
    where
        E: Clone,
    {
        Self::build_directed_sorted(vertex_count, edges, false)
    }

    /// Undirected graph: each edge becomes two twin half-edges with a copy of its data each, one
    /// for a self-loop; returns the id of each input `from -> to` half-edge, in order.
    ///
    /// # Errors
    ///
    /// [`CsrError::TooManyVertices`] or [`CsrError::TooManyEdges`] if a count does not fit its
    /// index type, [`CsrError::VertexOutOfRange`] if an endpoint is not below `vertex_count`.
    pub fn undirected(
        vertex_count: usize,
        edges: &[(VertexId<VI>, VertexId<VI>, E)],
    ) -> Result<(Self, Vec<EdgeId<EI>>), CsrError>
    where
        E: Clone,
    {
        Self::build(vertex_count, edges, true, false)
    }

    /// The reverse half-edge of `edge` in an undirected graph, `None` in a directed one.
    pub fn twin(&self, edge: EdgeId<EI>) -> Option<EdgeId<EI>> {
        self.twins.get(edge.id()).copied()
    }

    fn build_directed_sorted(
        vertex_count: usize,
        edges: &[(VertexId<VI>, VertexId<VI>, E)],
        with_reverse_index: bool,
    ) -> Result<Self, CsrError>
    where
        E: Clone,
    {
        if VI::try_from_usize(vertex_count).is_none() || vertex_count == usize::MAX {
            return Err(CsrError::TooManyVertices);
        }
        let edge_count = edges.len();
        EI::try_from_usize(edge_count).ok_or(CsrError::TooManyEdges)?;

        let zero_ei = EI::try_from_usize(0).expect("0 fits every UnsignedId");
        let mut offsets = vec![zero_ei; vertex_count + 1];
        let mut targets = Vec::with_capacity(edge_count);
        let zst_data = std::mem::size_of::<E>() == 0;
        let mut data = if zst_data {
            Vec::new()
        } else {
            Vec::with_capacity(edge_count)
        };

        let mut prev_from = 0usize;
        for (idx, (from, to, edge_data)) in edges.iter().enumerate() {
            let from_id = from.id();
            let to_id = to.id();
            if from_id >= vertex_count || to_id >= vertex_count {
                return Err(CsrError::VertexOutOfRange);
            }
            if from_id < prev_from {
                return Err(CsrError::EdgesNotSorted);
            }
            if from_id > prev_from {
                let offset = EI::try_from_usize(idx).expect("idx < edge_count fits EI");
                offsets[prev_from + 1..=from_id].fill(offset);
                prev_from = from_id;
            }
            targets.push(*to);
            if !zst_data {
                data.push(edge_data.clone());
            }
        }
        let end_offset = EI::try_from_usize(edge_count).expect("edge_count fits EI");
        offsets[prev_from + 1..].fill(end_offset);

        if zst_data && edge_count > 0 {
            data = vec![edges[0].2.clone(); edge_count];
        }

        let (in_offsets, in_edges) = if with_reverse_index {
            Self::reverse_index(vertex_count, &offsets, &targets)
        } else {
            (Vec::new(), Vec::new())
        };

        Ok(Self {
            offsets,
            targets,
            data,
            twins: Vec::new(),
            in_offsets,
            in_edges,
        })
    }

    fn build(
        vertex_count: usize,
        edges: &[(VertexId<VI>, VertexId<VI>, E)],
        undirected: bool,
        with_reverse_index: bool,
    ) -> Result<(Self, Vec<EdgeId<EI>>), CsrError>
    where
        E: Clone,
    {
        if VI::try_from_usize(vertex_count).is_none() || vertex_count == usize::MAX {
            return Err(CsrError::TooManyVertices);
        }

        let mut offsets = vec![0usize; vertex_count + 1];
        for (from, to, _) in edges {
            let from_id = from.id();
            let to_id = to.id();
            if from_id >= vertex_count || to_id >= vertex_count {
                return Err(CsrError::VertexOutOfRange);
            }
            offsets[from_id + 1] += 1;
            if undirected && from_id != to_id {
                offsets[to_id + 1] += 1;
            }
        }
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }
        let edge_count = offsets[vertex_count];
        EI::try_from_usize(edge_count).ok_or(CsrError::TooManyEdges)?;

        let offsets_ei: Vec<EI> = offsets
            .iter()
            .map(|&offset| EI::try_from_usize(offset).expect("offsets never exceed the edge count"))
            .collect();
        // Reuse `offsets` as the scatter cursor to avoid cloning it.
        let mut cursor = offsets;
        let mut targets = vec![VertexId::new(0); edge_count];
        // Input index of each half-edge, to copy its data into place once every edge is placed.
        // Skipped when `E` is zero-sized (e.g. `()`), avoiding an O(E) temporary allocation.
        let track_inputs = std::mem::size_of::<E>() != 0;
        let mut inputs = if track_inputs {
            vec![0; edge_count]
        } else {
            Vec::new()
        };
        let mut place = |from: VertexId<VI>, to: VertexId<VI>, input: usize| {
            let from_id = from.id();
            let edge = cursor[from_id];
            cursor[from_id] = edge + 1;
            targets[edge] = to;
            if track_inputs {
                inputs[edge] = input;
            }
            edge
        };
        let mut twins = if undirected {
            vec![EdgeId::new(0); edge_count]
        } else {
            Vec::new()
        };
        let mut ids = Vec::with_capacity(edges.len());
        for (input, &(from, to, _)) in edges.iter().enumerate() {
            let forward = place(from, to, input);
            if undirected {
                let backward = if from == to {
                    forward
                } else {
                    place(to, from, input)
                };
                twins[forward] = EdgeId::new(backward);
                twins[backward] = EdgeId::new(forward);
            }
            ids.push(EdgeId::new(forward));
        }

        let data = if !track_inputs {
            if edge_count == 0 {
                Vec::new()
            } else {
                vec![edges[0].2.clone(); edge_count]
            }
        } else {
            inputs.iter().map(|&input| edges[input].2.clone()).collect()
        };
        let (in_offsets, in_edges) = if !undirected && with_reverse_index {
            Self::reverse_index(vertex_count, &offsets_ei, &targets)
        } else {
            (Vec::new(), Vec::new())
        };
        let csr = Self {
            offsets: offsets_ei,
            targets,
            data,
            twins,
            in_offsets,
            in_edges,
        };
        Ok((csr, ids))
    }

    /// Counting sort of the incoming `(source, edge_id)` pairs by target, in edge id order.
    fn reverse_index(
        vertex_count: usize,
        offsets: &[EI],
        targets: &[VertexId<VI>],
    ) -> (Vec<EI>, ReverseEdges<VI, EI>) {
        let mut in_offsets = vec![0usize; vertex_count + 1];
        for to in targets {
            in_offsets[to.id() + 1] += 1;
        }
        for i in 1..in_offsets.len() {
            in_offsets[i] += in_offsets[i - 1];
        }
        let in_offsets_ei: Vec<EI> = in_offsets
            .iter()
            .map(|&offset| EI::try_from_usize(offset).expect("offsets never exceed the edge count"))
            .collect();
        let mut cursor = in_offsets;
        let mut edges = vec![(VertexId::new(0), EdgeId::new(0)); targets.len()];
        for (from_idx, w) in offsets.windows(2).enumerate() {
            let from = VertexId::new(from_idx);
            let start = w[0].to_usize();
            let end = w[1].to_usize();
            for (offset, to) in targets[start..end].iter().enumerate() {
                let to_id = to.id();
                let pos = cursor[to_id];
                cursor[to_id] = pos + 1;
                edges[pos] = (from, EdgeId::new(start + offset));
            }
        }
        (in_offsets_ei, edges)
    }

    #[inline]
    fn range_of(&self, id: VertexId<VI>) -> std::ops::Range<usize> {
        Self::range_in(&self.offsets, id)
    }

    #[inline]
    fn range_in(offsets: &[EI], id: VertexId<VI>) -> std::ops::Range<usize> {
        let idx = id.id();
        match (offsets.get(idx), offsets.get(idx + 1)) {
            (Some(start), Some(end)) => start.to_usize()..end.to_usize(),
            _ => 0..0,
        }
    }
}

impl<E: 'static + MaybeSerde, VI: UnsignedId + MaybeSerde, EI: UnsignedId + MaybeSerde>
    GraphEdgeStorage for AdjCsr<E, VI, EI>
{
    type Edge = E;
    type Id = VI;
    type EdgeKey = EdgeId<EI>;

    fn all(&self) -> impl Iterator<Item = EdgeView<'_, E, VI, EdgeId<EI>>> {
        self.offsets
            .windows(2)
            .enumerate()
            .flat_map(move |(from_idx, w)| {
                let from = VertexId::new(from_idx);
                let start = w[0].to_usize();
                let end = w[1].to_usize();
                self.targets[start..end]
                    .iter()
                    .zip(&self.data[start..end])
                    .enumerate()
                    .map(move |(offset, (&to, data))| {
                        EdgeView::new(from, to, data, EdgeId::new(start + offset))
                    })
            })
    }

    fn count(&self) -> usize {
        self.targets.len()
    }

    #[inline]
    fn of(&self, id: VertexId<VI>) -> impl Iterator<Item = EdgeView<'_, E, VI, EdgeId<EI>>> {
        let range = self.range_of(id);
        let start = range.start;
        self.targets[range.clone()]
            .iter()
            .zip(&self.data[range])
            .enumerate()
            .map(move |(offset, (&to, data))| {
                EdgeView::new(id, to, data, EdgeId::new(start + offset))
            })
    }

    #[inline]
    fn count_of(&self, id: VertexId<VI>) -> usize {
        self.range_of(id).len()
    }

    fn get(&self, from: &VertexId<VI>, to: &VertexId<VI>) -> Option<&E> {
        let range = self.range_of(*from);
        let pos = self.targets[range.clone()].iter().position(|t| t == to)?;
        Some(&self.data[range.start + pos])
    }

    fn has_edge(&self, from: &VertexId<VI>, to: &VertexId<VI>) -> bool {
        let range = self.range_of(*from);
        self.targets[range].contains(to)
    }
}

impl<E: 'static + MaybeSerde, VI: UnsignedId + MaybeSerde, EI: UnsignedId + MaybeSerde>
    GraphEdgeStorageDirected for AdjCsr<E, VI, EI>
{
    fn children_of(
        &self,
        id: VertexId<VI>,
    ) -> impl Iterator<Item = EdgeView<'_, E, VI, EdgeId<EI>>> {
        self.of(id)
    }

    /// The incoming edges of `id`: in edge id order on a directed graph, in the order of
    /// [`of`](GraphEdgeStorage::of) on an undirected one, where they are the twins of its outgoing edges.
    fn parents_of(
        &self,
        id: VertexId<VI>,
    ) -> impl Iterator<Item = EdgeView<'_, E, VI, EdgeId<EI>>> {
        // Three mutually exclusive cases:
        // 1. Undirected (`!twins.is_empty()`): reverse half-edges via `twins`.
        // 2. Directed with reverse index (`!in_offsets.is_empty()`): O(in-degree) via `in_edges`.
        // 3. Forward-only directed (both empty): O(E) fallback scan over `all()`.
        let has_reverse = !self.in_offsets.is_empty();
        let has_twins = !self.twins.is_empty();
        let directed = self.in_edges[Self::range_in(&self.in_offsets, id)]
            .iter()
            .map(move |&(from, edge)| EdgeView::new(from, id, &self.data[edge.id()], edge));
        let twins = if has_twins { self.range_of(id) } else { 0..0 }.map(move |edge| {
            let twin = self.twins[edge];
            EdgeView::new(self.targets[edge], id, &self.data[twin.id()], twin)
        });
        let fallback = (!has_reverse && !has_twins)
            .then(|| self.all().filter(move |edge| edge.to == id))
            .into_iter()
            .flatten();
        directed.chain(twins).chain(fallback)
    }

    fn count_incoming(&self, id: VertexId<VI>) -> usize {
        if !self.twins.is_empty() {
            self.count_of(id)
        } else if !self.in_offsets.is_empty() {
            Self::range_in(&self.in_offsets, id).len()
        } else {
            self.targets.iter().filter(|&&to| to == id).count()
        }
    }

    fn count_outgoing(&self, id: VertexId<VI>) -> usize {
        self.count_of(id)
    }
}
