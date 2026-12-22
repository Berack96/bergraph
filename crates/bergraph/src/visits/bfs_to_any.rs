//! Unweighted breadth-first visit from a start vertex to the first of several target
//! vertices it reaches, available for any graph, directed or undirected.

use std::collections::VecDeque;

use crate::{
    edges::GraphEdgeStorage,
    graph::GraphView,
    vertices::{UnsignedId, VertexId},
    visits::{BfsBuffers, Mark, VertexMarks, VisitError, VisitResult, reconstruct_path},
};

/// Path to the reached target, and that target.
type PathToTarget<I> = (Vec<VertexId<I>>, VertexId<I>);

/// Same as [`PathToTarget`], the path borrowed from the visit's buffers.
type PathSliceToTarget<'b, I> = (&'b [VertexId<I>], VertexId<I>);

/// Unweighted shortest path from a start vertex to the first of `targets` a breadth-first
/// search reaches, along with which target that was. Unlike [`Dijkstra`](crate::visits::Dijkstra)
/// or [`AStar`](crate::visits::AStar), it needs no edge cost: every edge costs 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BfsToAny<I: UnsignedId> {
    targets: Vec<VertexId<I>>,
}

impl<I: UnsignedId> BfsToAny<I> {
    /// Search for the nearest of `targets`.
    pub fn new(targets: impl IntoIterator<Item = VertexId<I>>) -> Self {
        Self {
            targets: targets.into_iter().collect(),
        }
    }

    /// Runs the visit from `start`.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` or any target is not in `view`.
    pub fn visit<V: 'static, S: GraphEdgeStorage<Id = I>, G: GraphView<V, S>>(
        &self,
        view: &G,
        start: VertexId<I>,
    ) -> VisitResult<Option<PathToTarget<I>>> {
        if view.vertex(start).is_none() {
            return Err(VisitError::VertexNotFound);
        }

        let bound = view.id_bound();
        let mut is_target = VertexMarks::with_len(bound, false);
        for &target in &self.targets {
            if view.vertex(target).is_none() {
                return Err(VisitError::VertexNotFound);
            }
            is_target.set(target, true);
        }

        let mut marks = VertexMarks::with_len(bound, Mark::Unvisited);
        let mut previous: VertexMarks<Option<VertexId<S::Id>>> = VertexMarks::with_len(bound, None);
        let mut queue = VecDeque::new();

        marks.set(start, Mark::Visited);
        queue.push_back(start);

        while let Some(current) = queue.pop_front() {
            if *is_target.get(current) {
                return Ok(Some((reconstruct_path(current, &previous), current)));
            }
            for edge in view.edges().of(current) {
                if *marks.get(edge.to) == Mark::Unvisited {
                    marks.set(edge.to, Mark::Visited);
                    previous.set(edge.to, Some(current));
                    queue.push_back(edge.to);
                }
            }
        }

        Ok(None)
    }

    /// Same as [`visit`](Self::visit), reusing `buffers` instead of allocating new ones; the
    /// path borrows from them.
    ///
    /// # Errors
    ///
    /// [`VisitError::VertexNotFound`] if `start` or any target is not in `view`.
    pub fn visit_with_buffers<'b, V: 'static, S: GraphEdgeStorage<Id = I>, G: GraphView<V, S>>(
        &self,
        buffers: &'b mut BfsBuffers<I>,
        view: &G,
        start: VertexId<I>,
    ) -> VisitResult<Option<PathSliceToTarget<'b, I>>> {
        if view.vertex(start).is_none() {
            return Err(VisitError::VertexNotFound);
        }

        buffers.prepare(view.id_bound());
        let visited = buffers.generation;
        let is_target = visited - 1;
        for &target in &self.targets {
            if view.vertex(target).is_none() {
                return Err(VisitError::VertexNotFound);
            }
            *buffers.stamp_mut(target) = is_target;
        }

        let found = *buffers.stamp_mut(start) == is_target;
        buffers.mark(start);
        buffers.queue.push((start, 0));
        if found {
            return Ok(Some(path_to_last(buffers)));
        }

        let mut head = 0;
        while head < buffers.queue.len() {
            let (current, _) = buffers.queue[head];
            for edge in view.edges().of(current) {
                let stamp = buffers.stamp_mut(edge.to);
                if *stamp == visited {
                    continue;
                }
                let found = *stamp == is_target;
                *stamp = visited;
                buffers.queue.push((edge.to, head));
                if found {
                    return Ok(Some(path_to_last(buffers)));
                }
            }
            head += 1;
        }

        Ok(None)
    }
}

/// Path from the start to the last queued vertex, and that vertex.
fn path_to_last<I: UnsignedId>(buffers: &mut BfsBuffers<I>) -> PathSliceToTarget<'_, I> {
    let mut position = buffers.queue.len() - 1;
    let (target, _) = buffers.queue[position];
    while position != 0 {
        let (vertex, previous) = buffers.queue[position];
        buffers.order.push(vertex);
        position = previous;
    }
    buffers.order.push(buffers.queue[0].0);
    buffers.order.reverse();
    (&buffers.order, target)
}
