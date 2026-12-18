use crate::sentinel2_ndvi::{Sentinel2NdviChangeSummary, Sentinel2NdviChangeTileSummary};

/// Connected groups of tile indices in a temporal NDVI change summary.
pub trait Sentinel2NdviTileTopology {
    /// Returns deterministic connected components; isolated tiles are singleton components.
    fn tile_connected_components(&self) -> Vec<Vec<usize>>;

    /// Returns aggregate pixel statistics for each connected component.
    fn tile_component_summaries(&self) -> Vec<Sentinel2NdviTileComponentSummary>;

    /// Returns physical surface metrics, restricted to recognized metre-based UTM CRSs.
    fn tile_component_surface_summaries(
        &self,
    ) -> Result<Vec<Sentinel2TileSurfaceSummary>, Sentinel2TileSurfaceError>;

    /// Ranks components for human review by degraded area, then degraded share. No-data is reported, never scored as degradation.
    fn rank_tile_components_for_review(
        &self,
    ) -> Result<Vec<Sentinel2TileComponentPriority>, Sentinel2TileSurfaceError>;

    /// Exports one WGS84 MultiPolygon feature per connected component, enriched with physical surface metrics.
    fn tile_component_feature_collection(
        &self,
    ) -> Result<serde_json::Value, crate::sentinel2_ndvi::Sentinel2TemporalChangeError>;
}

/// One tile's aggregate observation, identified by its stable spatial footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2NdviTemporalTileObservation {
    width: usize,
    height: usize,
    grid: crate::sentinel2_ndvi::Sentinel2RasterGrid,
    improved_pixels: usize,
    degraded_pixels: usize,
    stable_pixels: usize,
    no_data_pixels: usize,
}

impl Sentinel2NdviTemporalTileObservation {
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn grid(&self) -> &crate::sentinel2_ndvi::Sentinel2RasterGrid {
        &self.grid
    }
    pub fn improved_pixels(&self) -> usize {
        self.improved_pixels
    }
    pub fn degraded_pixels(&self) -> usize {
        self.degraded_pixels
    }
    pub fn stable_pixels(&self) -> usize {
        self.stable_pixels
    }
    pub fn no_data_pixels(&self) -> usize {
        self.no_data_pixels
    }
    pub fn total_pixels(&self) -> usize {
        self.improved_pixels + self.degraded_pixels + self.stable_pixels + self.no_data_pixels
    }
}

/// One aggregate observation from a pair of Sentinel-2 acquisitions.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2NdviTemporalObservation {
    earlier_acquired_at: i64,
    later_acquired_at: i64,
    tiles: Vec<Sentinel2NdviTemporalTileObservation>,
    components: Vec<Vec<usize>>,
    improved_pixels: usize,
    degraded_pixels: usize,
    stable_pixels: usize,
    no_data_pixels: usize,
}

impl Sentinel2NdviTemporalObservation {
    pub fn earlier_acquired_at(&self) -> i64 {
        self.earlier_acquired_at
    }
    pub fn later_acquired_at(&self) -> i64 {
        self.later_acquired_at
    }
    pub fn tiles(&self) -> &[Sentinel2NdviTemporalTileObservation] {
        &self.tiles
    }
    /// Connected components expressed as indices into the canonical, spatially sorted tile list.
    pub fn components(&self) -> &[Vec<usize>] {
        &self.components
    }
    pub fn improved_pixels(&self) -> usize {
        self.improved_pixels
    }
    pub fn degraded_pixels(&self) -> usize {
        self.degraded_pixels
    }
    pub fn stable_pixels(&self) -> usize {
        self.stable_pixels
    }
    pub fn no_data_pixels(&self) -> usize {
        self.no_data_pixels
    }
    pub fn total_pixels(&self) -> usize {
        self.improved_pixels + self.degraded_pixels + self.stable_pixels + self.no_data_pixels
    }
    pub fn classified_pixels(&self) -> usize {
        self.improved_pixels + self.degraded_pixels + self.stable_pixels
    }
    /// Degraded share among classifiable pixels; no-data is excluded.
    pub fn degraded_fraction(&self) -> f64 {
        let total = self.classified_pixels();
        if total == 0 {
            0.0
        } else {
            self.degraded_pixels as f64 / total as f64
        }
    }
    /// Share of all pixels for which no change class could be derived.
    pub fn no_data_fraction(&self) -> f64 {
        let total = self.total_pixels();
        if total == 0 {
            0.0
        } else {
            self.no_data_pixels as f64 / total as f64
        }
    }
}

/// Chronological scene-pair observations over one unchanged raster footprint.
/// Tiles are matched by CRS, dimensions and affine transform, never by list index.
/// This is a monitoring series, not a persistence detector or agronomic diagnosis.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2NdviTemporalSeries {
    observations: Vec<Sentinel2NdviTemporalObservation>,
}

fn compare_temporal_tile_footprints(
    left: &Sentinel2NdviChangeTileSummary,
    right: &Sentinel2NdviChangeTileSummary,
) -> std::cmp::Ordering {
    left.grid()
        .crs()
        .to_ascii_uppercase()
        .cmp(&right.grid().crs().to_ascii_uppercase())
        .then_with(|| left.width().cmp(&right.width()))
        .then_with(|| left.height().cmp(&right.height()))
        .then_with(|| {
            left.grid()
                .transform()
                .iter()
                .zip(right.grid().transform())
                .find_map(|(a, b)| {
                    let order = a.total_cmp(b);
                    if order == std::cmp::Ordering::Equal {
                        None
                    } else {
                        Some(order)
                    }
                })
                .unwrap_or(std::cmp::Ordering::Equal)
        })
}

fn same_temporal_tile_footprint(
    left: &Sentinel2NdviChangeTileSummary,
    right: &Sentinel2NdviChangeTileSummary,
) -> bool {
    left.width() == right.width()
        && left.height() == right.height()
        && left.grid().crs().eq_ignore_ascii_case(right.grid().crs())
        && left
            .grid()
            .transform()
            .iter()
            .zip(right.grid().transform())
            .all(|(a, b)| (a - b).abs() <= 1e-9)
}

impl Sentinel2NdviTemporalSeries {
    pub fn from_summaries(
        summaries: &[&Sentinel2NdviChangeSummary],
    ) -> Result<Self, crate::sentinel2_ndvi::Sentinel2TemporalChangeError> {
        use crate::sentinel2_ndvi::Sentinel2TemporalChangeError as Error;

        let Some(first) = summaries.first() else {
            return Err(Error::InvalidDimensions);
        };
        if first.tiles().is_empty() {
            return Err(Error::InvalidDimensions);
        }
        let mut reference_tiles: Vec<_> = first.tiles().iter().collect();
        reference_tiles.sort_by(|a, b| compare_temporal_tile_footprints(a, b));
        let mut observations = Vec::with_capacity(summaries.len());
        let mut previous_later: Option<i64> = None;

        for summary in summaries {
            if summary.tiles().len() != reference_tiles.len() {
                return Err(Error::MismatchedDimensions);
            }
            if summary.later_acquired_at() <= summary.earlier_acquired_at()
                || previous_later.is_some_and(|previous| summary.earlier_acquired_at() < previous)
            {
                return Err(Error::NonChronologicalAcquisitions);
            }
            let mut current_tiles: Vec<_> = summary.tiles().iter().collect();
            current_tiles.sort_by(|a, b| compare_temporal_tile_footprints(a, b));
            if !reference_tiles
                .iter()
                .zip(&current_tiles)
                .all(|(reference, current)| same_temporal_tile_footprint(reference, current))
            {
                return Err(Error::MismatchedGrid);
            }

            let mut observation = Sentinel2NdviTemporalObservation {
                earlier_acquired_at: summary.earlier_acquired_at(),
                later_acquired_at: summary.later_acquired_at(),
                tiles: Vec::with_capacity(current_tiles.len()),
                components: summary
                    .tile_connected_components()
                    .into_iter()
                    .map(|component| {
                        component
                            .into_iter()
                            .map(|original_index| {
                                current_tiles
                                    .iter()
                                    .position(|candidate| {
                                        same_temporal_tile_footprint(
                                            &summary.tiles()[original_index],
                                            candidate,
                                        )
                                    })
                                    .expect(
                                        "validated tile footprint must exist in canonical ordering",
                                    )
                            })
                            .collect()
                    })
                    .collect(),
                improved_pixels: 0,
                degraded_pixels: 0,
                stable_pixels: 0,
                no_data_pixels: 0,
            };
            for tile in current_tiles {
                observation.improved_pixels = observation
                    .improved_pixels
                    .checked_add(tile.improved_pixels())
                    .ok_or(Error::StatisticsOverflow)?;
                observation.degraded_pixels = observation
                    .degraded_pixels
                    .checked_add(tile.degraded_pixels())
                    .ok_or(Error::StatisticsOverflow)?;
                observation.stable_pixels = observation
                    .stable_pixels
                    .checked_add(tile.stable_pixels())
                    .ok_or(Error::StatisticsOverflow)?;
                observation.no_data_pixels = observation
                    .no_data_pixels
                    .checked_add(tile.no_data_pixels())
                    .ok_or(Error::StatisticsOverflow)?;
                observation
                    .tiles
                    .push(Sentinel2NdviTemporalTileObservation {
                        width: tile.width(),
                        height: tile.height(),
                        grid: tile.grid().clone(),
                        improved_pixels: tile.improved_pixels(),
                        degraded_pixels: tile.degraded_pixels(),
                        stable_pixels: tile.stable_pixels(),
                        no_data_pixels: tile.no_data_pixels(),
                    });
            }
            previous_later = Some(summary.later_acquired_at());
            observations.push(observation);
        }
        Ok(Self { observations })
    }

    pub fn observations(&self) -> &[Sentinel2NdviTemporalObservation] {
        &self.observations
    }
}

/// Topological relationship between a component in two consecutive scene summaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sentinel2TileComponentRelationship {
    Continuity,
    Split,
    Merge,
    SplitAndMerge,
}

/// Lifecycle signal for a component with no positive-area correspondence in the adjacent observation.
/// This is a footprint event, not proof of ecological appearance or extinction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sentinel2TileComponentLifecycleEvent {
    Appeared { current_component_index: usize },
    Disappeared { previous_component_index: usize },
}

/// One spatial lineage edge, based only on exact tile-footprint overlap.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2TileComponentLineageEdge {
    previous_component_index: usize,
    current_component_index: usize,
    shared_tile_count: usize,
    overlapping_tile_pair_count: usize,
    previous_component_tile_count: usize,
    current_component_tile_count: usize,
    previous_overlap_fraction: f64,
    current_overlap_fraction: f64,
    relationship: Sentinel2TileComponentRelationship,
}

impl Sentinel2TileComponentLineageEdge {
    pub fn previous_component_index(&self) -> usize {
        self.previous_component_index
    }
    pub fn current_component_index(&self) -> usize {
        self.current_component_index
    }
    pub fn shared_tile_count(&self) -> usize {
        self.shared_tile_count
    }
    /// Number of tile pairs with a positive-area intersection.
    pub fn overlapping_tile_pair_count(&self) -> usize {
        self.overlapping_tile_pair_count
    }
    pub fn previous_component_tile_count(&self) -> usize {
        self.previous_component_tile_count
    }
    pub fn current_component_tile_count(&self) -> usize {
        self.current_component_tile_count
    }
    /// Fraction of the previous component's footprint covered by the current component.
    pub fn previous_overlap_fraction(&self) -> f64 {
        self.previous_overlap_fraction
    }
    /// Fraction of the current component's footprint covered by the previous component.
    pub fn current_overlap_fraction(&self) -> f64 {
        self.current_overlap_fraction
    }
    /// Fraction of the previous component's tiles represented in this current component.
    pub fn previous_coverage_fraction(&self) -> f64 {
        self.shared_tile_count as f64 / self.previous_component_tile_count as f64
    }
    /// Fraction of the current component's tiles represented in this previous component.
    pub fn current_coverage_fraction(&self) -> f64 {
        self.shared_tile_count as f64 / self.current_component_tile_count as f64
    }
    pub fn relationship(&self) -> Sentinel2TileComponentRelationship {
        self.relationship
    }
}

/// Component correspondence between two scene summaries. Components without any
/// exact shared tile footprint are reported separately as unmatched.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2TileComponentLineage {
    relationships: Vec<Sentinel2TileComponentLineageEdge>,
    unmatched_previous_components: Vec<usize>,
    unmatched_current_components: Vec<usize>,
}

impl Sentinel2TileComponentLineage {
    pub fn relationships(&self) -> &[Sentinel2TileComponentLineageEdge] {
        &self.relationships
    }
    pub fn unmatched_previous_components(&self) -> &[usize] {
        &self.unmatched_previous_components
    }
    pub fn unmatched_current_components(&self) -> &[usize] {
        &self.unmatched_current_components
    }

    /// Returns deterministic footprint lifecycle events: disappearances first, then appearances.
    /// These describe coverage changes only and do not imply biological presence or absence.
    pub fn lifecycle_events(&self) -> Vec<Sentinel2TileComponentLifecycleEvent> {
        self.unmatched_previous_components
            .iter()
            .copied()
            .map(|previous_component_index| {
                Sentinel2TileComponentLifecycleEvent::Disappeared {
                    previous_component_index,
                }
            })
            .chain(
                self.unmatched_current_components
                    .iter()
                    .copied()
                    .map(|current_component_index| {
                        Sentinel2TileComponentLifecycleEvent::Appeared {
                            current_component_index,
                        }
                    }),
            )
            .collect()
    }
}

/// Returns the four affine-transformed corners of a raster tile in source CRS.
fn tile_polygon(tile: &Sentinel2NdviChangeTileSummary) -> [[f64; 2]; 4] {
    let [a, b, c, d, e, f] = *tile.grid().transform();
    let width = tile.width() as f64;
    let height = tile.height() as f64;
    [
        [c, f],
        [a * width + c, d * width + f],
        [a * width + b * height + c, d * width + e * height + f],
        [b * height + c, e * height + f],
    ]
}

fn polygon_signed_area(polygon: &[[f64; 2]]) -> f64 {
    if polygon.len() < 3 {
        return 0.0;
    }
    // Translate to a local origin before the shoelace sum. Raster coordinates
    // are often millions of CRS units from zero while tile areas are small;
    // this avoids subtracting large, nearly equal products.
    let origin = polygon[0];
    let mut twice_area = 0.0;
    for index in 1..polygon.len() - 1 {
        let left = [polygon[index][0] - origin[0], polygon[index][1] - origin[1]];
        let right = [
            polygon[index + 1][0] - origin[0],
            polygon[index + 1][1] - origin[1],
        ];
        twice_area += left[0] * right[1] - right[0] * left[1];
    }
    twice_area * 0.5
}

fn cross_2d(origin: [f64; 2], end: [f64; 2], point: [f64; 2]) -> f64 {
    (end[0] - origin[0]) * (point[1] - origin[1]) - (end[1] - origin[1]) * (point[0] - origin[0])
}

/// Convex polygon clipping; affine raster footprints are parallelograms.
fn convex_polygon_intersection_area(subject: &[[f64; 2]], clip: &[[f64; 2]]) -> f64 {
    let orientation = polygon_signed_area(clip).signum();
    if orientation == 0.0 {
        return 0.0;
    }
    let mut output = subject.to_vec();
    for edge_index in 0..clip.len() {
        if output.is_empty() {
            return 0.0;
        }
        let edge_start = clip[edge_index];
        let edge_end = clip[(edge_index + 1) % clip.len()];
        let input = std::mem::take(&mut output);
        let mut previous = *input.last().expect("non-empty polygon checked");
        let mut previous_inside = orientation * cross_2d(edge_start, edge_end, previous) >= -1e-9;
        for current in input {
            let current_inside = orientation * cross_2d(edge_start, edge_end, current) >= -1e-9;
            if current_inside != previous_inside {
                let edge_x = edge_end[0] - edge_start[0];
                let edge_y = edge_end[1] - edge_start[1];
                let segment_x = current[0] - previous[0];
                let segment_y = current[1] - previous[1];
                let denominator = segment_x * edge_y - segment_y * edge_x;
                if denominator.abs() > f64::EPSILON {
                    let offset_x = edge_start[0] - previous[0];
                    let offset_y = edge_start[1] - previous[1];
                    let t = (offset_x * edge_y - offset_y * edge_x) / denominator;
                    output.push([previous[0] + t * segment_x, previous[1] + t * segment_y]);
                }
            }
            if current_inside {
                output.push(current);
            }
            previous = current;
            previous_inside = current_inside;
        }
    }
    polygon_signed_area(&output).abs()
}

fn tile_overlap_area(
    left: &Sentinel2NdviChangeTileSummary,
    right: &Sentinel2NdviChangeTileSummary,
) -> f64 {
    let left_polygon = tile_polygon(left);
    let right_polygon = tile_polygon(right);
    let left_area = polygon_signed_area(&left_polygon).abs();
    let right_area = polygon_signed_area(&right_polygon).abs();
    if !left_area.is_finite() || !right_area.is_finite() || left_area == 0.0 || right_area == 0.0 {
        return 0.0;
    }
    let bounds = |polygon: &[[f64; 2]; 4]| {
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for point in polygon {
            min_x = min_x.min(point[0]);
            min_y = min_y.min(point[1]);
            max_x = max_x.max(point[0]);
            max_y = max_y.max(point[1]);
        }
        [min_x, min_y, max_x, max_y]
    };
    let a = bounds(&left_polygon);
    let b = bounds(&right_polygon);
    if a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1] {
        return 0.0;
    }
    convex_polygon_intersection_area(&left_polygon, &right_polygon)
}

/// Matches connected components by positive-area tile-footprint intersections.
/// It detects changes in raster tiling, but does not infer biological persistence
/// or reproject between different CRSs.
pub fn compare_sentinel2_tile_component_lineage(
    previous: &Sentinel2NdviChangeSummary,
    current: &Sentinel2NdviChangeSummary,
) -> Result<Sentinel2TileComponentLineage, crate::sentinel2_ndvi::Sentinel2TemporalChangeError> {
    use crate::sentinel2_ndvi::Sentinel2TemporalChangeError as Error;

    if previous.tiles().is_empty() || current.tiles().is_empty() {
        return Err(Error::InvalidDimensions);
    }
    if previous.later_acquired_at() <= previous.earlier_acquired_at()
        || current.later_acquired_at() <= current.earlier_acquired_at()
        || current.earlier_acquired_at() < previous.later_acquired_at()
    {
        return Err(Error::NonChronologicalAcquisitions);
    }
    let reference_crs = previous.tiles()[0].grid().crs();
    if previous
        .tiles()
        .iter()
        .chain(current.tiles())
        .any(|tile| !tile.grid().crs().eq_ignore_ascii_case(reference_crs))
    {
        return Err(Error::MismatchedGrid);
    }

    let previous_components = previous.tile_connected_components();
    let current_components = current.tile_connected_components();
    let mut edges = Vec::new();
    let mut previous_degrees = vec![0usize; previous_components.len()];
    let mut current_degrees = vec![0usize; current_components.len()];

    for (previous_index, previous_component) in previous_components.iter().enumerate() {
        let previous_area: f64 = previous_component
            .iter()
            .map(|&index| polygon_signed_area(&tile_polygon(&previous.tiles()[index])).abs())
            .sum();
        for (current_index, current_component) in current_components.iter().enumerate() {
            let current_area: f64 = current_component
                .iter()
                .map(|&index| polygon_signed_area(&tile_polygon(&current.tiles()[index])).abs())
                .sum();
            let mut overlap_area = 0.0;
            let mut overlapping_tile_pair_count = 0usize;
            let mut shared_tile_count = 0usize;
            for &previous_tile_index in previous_component {
                for &current_tile_index in current_component {
                    let previous_tile = &previous.tiles()[previous_tile_index];
                    let current_tile = &current.tiles()[current_tile_index];
                    if same_temporal_tile_footprint(previous_tile, current_tile) {
                        shared_tile_count += 1;
                    }
                    let intersection = tile_overlap_area(previous_tile, current_tile);
                    if intersection > 0.0 {
                        overlapping_tile_pair_count += 1;
                        overlap_area += intersection;
                    }
                }
            }
            if overlap_area > 0.0 {
                previous_degrees[previous_index] += 1;
                current_degrees[current_index] += 1;
                edges.push((
                    previous_index,
                    current_index,
                    shared_tile_count,
                    overlapping_tile_pair_count,
                    if previous_area > 0.0 {
                        (overlap_area / previous_area).clamp(0.0, 1.0)
                    } else {
                        0.0
                    },
                    if current_area > 0.0 {
                        (overlap_area / current_area).clamp(0.0, 1.0)
                    } else {
                        0.0
                    },
                ));
            }
        }
    }

    let relationships = edges
        .into_iter()
        .map(
            |(
                previous_component_index,
                current_component_index,
                shared_tile_count,
                overlapping_tile_pair_count,
                previous_overlap_fraction,
                current_overlap_fraction,
            )| {
                let splits = previous_degrees[previous_component_index] > 1;
                let merges = current_degrees[current_component_index] > 1;
                let relationship = match (splits, merges) {
                    (true, true) => Sentinel2TileComponentRelationship::SplitAndMerge,
                    (true, false) => Sentinel2TileComponentRelationship::Split,
                    (false, true) => Sentinel2TileComponentRelationship::Merge,
                    (false, false) => Sentinel2TileComponentRelationship::Continuity,
                };
                Sentinel2TileComponentLineageEdge {
                    previous_component_index,
                    current_component_index,
                    shared_tile_count,
                    overlapping_tile_pair_count,
                    previous_component_tile_count: previous_components[previous_component_index]
                        .len(),
                    current_component_tile_count: current_components[current_component_index].len(),
                    previous_overlap_fraction,
                    current_overlap_fraction,
                    relationship,
                }
            },
        )
        .collect();

    Ok(Sentinel2TileComponentLineage {
        relationships,
        unmatched_previous_components: previous_degrees
            .iter()
            .enumerate()
            .filter_map(|(index, degree)| (*degree == 0).then_some(index))
            .collect(),
        unmatched_current_components: current_degrees
            .iter()
            .enumerate()
            .filter_map(|(index, degree)| (*degree == 0).then_some(index))
            .collect(),
    })
}

impl Sentinel2NdviTileTopology for Sentinel2NdviChangeSummary {
    fn tile_connected_components(&self) -> Vec<Vec<usize>> {
        let tile_count = self.tiles().len();
        let mut parents: Vec<usize> = (0..tile_count).collect();

        fn root(parents: &mut [usize], mut index: usize) -> usize {
            while parents[index] != index {
                let grandparent = parents[parents[index]];
                parents[index] = grandparent;
                index = grandparent;
            }
            index
        }

        for adjacency in self.tile_adjacencies() {
            let first = root(&mut parents, adjacency.first_tile_index());
            let second = root(&mut parents, adjacency.second_tile_index());
            if first != second {
                let (parent, child) = if first < second {
                    (first, second)
                } else {
                    (second, first)
                };
                parents[child] = parent;
            }
        }

        let mut components: Vec<Vec<usize>> = Vec::new();
        for index in 0..tile_count {
            let representative = root(&mut parents, index);
            if let Some(component) = components.iter_mut().find(|component| {
                component
                    .first()
                    .is_some_and(|first| root(&mut parents, *first) == representative)
            }) {
                component.push(index);
            } else {
                components.push(vec![index]);
            }
        }
        components
    }

    fn tile_component_summaries(&self) -> Vec<Sentinel2NdviTileComponentSummary> {
        self.tile_connected_components()
            .into_iter()
            .map(|tile_indices| {
                let mut summary = Sentinel2NdviTileComponentSummary {
                    tile_indices,
                    improved_pixels: 0,
                    degraded_pixels: 0,
                    stable_pixels: 0,
                    no_data_pixels: 0,
                };
                for &index in &summary.tile_indices {
                    let tile = &self.tiles()[index];
                    summary.improved_pixels += tile.improved_pixels();
                    summary.degraded_pixels += tile.degraded_pixels();
                    summary.stable_pixels += tile.stable_pixels();
                    summary.no_data_pixels += tile.no_data_pixels();
                }
                summary
            })
            .collect()
    }

    fn rank_tile_components_for_review(
        &self,
    ) -> Result<Vec<Sentinel2TileComponentPriority>, Sentinel2TileSurfaceError> {
        let mut ranked: Vec<Sentinel2TileComponentPriority> = self
            .tile_component_surface_summaries()?
            .into_iter()
            .enumerate()
            .map(|(component_index, surface)| {
                let degraded_fraction = surface.degraded_fraction();
                let no_data_fraction = surface.no_data_fraction();
                Sentinel2TileComponentPriority {
                    component_index,
                    review_rank: 0,
                    tile_indices: surface.tile_indices,
                    improved_area_m2: surface.improved_area_m2,
                    degraded_area_m2: surface.degraded_area_m2,
                    stable_area_m2: surface.stable_area_m2,
                    no_data_area_m2: surface.no_data_area_m2,
                    degraded_fraction,
                    no_data_fraction,
                }
            })
            .collect();

        ranked.sort_by(|left, right| {
            right
                .degraded_area_m2
                .total_cmp(&left.degraded_area_m2)
                .then_with(|| right.degraded_fraction.total_cmp(&left.degraded_fraction))
                .then_with(|| left.component_index.cmp(&right.component_index))
        });
        for (index, component) in ranked.iter_mut().enumerate() {
            component.review_rank = index + 1;
        }
        Ok(ranked)
    }

    fn tile_component_feature_collection(
        &self,
    ) -> Result<serde_json::Value, crate::sentinel2_ndvi::Sentinel2TemporalChangeError> {
        use crate::sentinel2_ndvi::Sentinel2TemporalChangeError;

        let tile_layer = self.to_wgs84_feature_collection()?;
        let tile_features = tile_layer["features"]
            .as_array()
            .ok_or(Sentinel2TemporalChangeError::InvalidGrid)?;
        let surfaces = self
            .tile_component_surface_summaries()
            .map_err(|error| match error {
                Sentinel2TileSurfaceError::UnsupportedCrs => {
                    Sentinel2TemporalChangeError::UnsupportedCrs
                }
                Sentinel2TileSurfaceError::InvalidPixelArea => {
                    Sentinel2TemporalChangeError::InvalidGrid
                }
            })?;
        let ranking = self
            .rank_tile_components_for_review()
            .map_err(|error| match error {
                Sentinel2TileSurfaceError::UnsupportedCrs => {
                    Sentinel2TemporalChangeError::UnsupportedCrs
                }
                Sentinel2TileSurfaceError::InvalidPixelArea => {
                    Sentinel2TemporalChangeError::InvalidGrid
                }
            })?;

        let mut features = Vec::with_capacity(surfaces.len());
        for (component_index, surface) in surfaces.iter().enumerate() {
            let review_rank = ranking
                .iter()
                .find(|entry| entry.component_index() == component_index)
                .map(Sentinel2TileComponentPriority::review_rank)
                .ok_or(Sentinel2TemporalChangeError::InvalidGrid)?;
            let mut polygons = Vec::with_capacity(surface.tile_indices().len());
            let mut bbox: Option<[f64; 4]> = None;
            for &tile_index in surface.tile_indices() {
                let tile = tile_features
                    .get(tile_index)
                    .ok_or(Sentinel2TemporalChangeError::InvalidGrid)?;
                let rings = tile["geometry"]["coordinates"].clone();
                if !rings.is_array() {
                    return Err(Sentinel2TemporalChangeError::InvalidGrid);
                }
                polygons.push(rings);
                let tile_bbox: [f64; 4] = serde_json::from_value(tile["bbox"].clone())
                    .map_err(|_| Sentinel2TemporalChangeError::InvalidGrid)?;
                match &mut bbox {
                    Some(bounds) => {
                        bounds[0] = bounds[0].min(tile_bbox[0]);
                        bounds[1] = bounds[1].min(tile_bbox[1]);
                        bounds[2] = bounds[2].max(tile_bbox[2]);
                        bounds[3] = bounds[3].max(tile_bbox[3]);
                    }
                    None => bbox = Some(tile_bbox),
                }
            }
            let mut properties = serde_json::json!({
                "component_index": component_index,
                "review_rank": review_rank,
                "tile_indices": surface.tile_indices(),
                "tile_count": surface.tile_indices().len(),
                "earlier_acquired_at": self.earlier_acquired_at(),
                "later_acquired_at": self.later_acquired_at(),
                "improved_area_m2": surface.improved_area_m2(),
                "degraded_area_m2": surface.degraded_area_m2(),
                "stable_area_m2": surface.stable_area_m2(),
                "no_data_area_m2": surface.no_data_area_m2(),
                "classified_area_m2": surface.classified_area_m2(),
                "classified_coverage_fraction": fraction(surface.classified_area_m2(), surface.total_area_m2()),
                "total_area_m2": surface.total_area_m2(),
                "improved_fraction": surface.improved_fraction(),
                "degraded_fraction": surface.degraded_fraction(),
                "stable_fraction": surface.stable_fraction(),
                "no_data_fraction": surface.no_data_fraction()
            });
            let first_tile = tile_features
                .get(surface.tile_indices()[0])
                .ok_or(Sentinel2TemporalChangeError::InvalidGrid)?;
            properties["source_crs"] = first_tile["properties"]["source_crs"].clone();
            features.push(serde_json::json!({
                "type": "Feature",
                "bbox": bbox,
                "geometry": { "type": "MultiPolygon", "coordinates": polygons },
                "properties": properties
            }));
        }
        let mut collection = serde_json::json!({
            "type": "FeatureCollection",
            "coordinate_reference_system": "EPSG:4326",
            "features": features
        });
        if let Some(features) = collection["features"].as_array() {
            let mut collection_bbox: Option<[f64; 4]> = None;
            for feature in features {
                if let Ok(bounds) = serde_json::from_value::<[f64; 4]>(feature["bbox"].clone()) {
                    match &mut collection_bbox {
                        Some(current) => {
                            current[0] = current[0].min(bounds[0]);
                            current[1] = current[1].min(bounds[1]);
                            current[2] = current[2].max(bounds[2]);
                            current[3] = current[3].max(bounds[3]);
                        }
                        None => collection_bbox = Some(bounds),
                    }
                }
            }
            if let Some(bounds) = collection_bbox {
                collection["bbox"] = serde_json::json!(bounds);
            }
        }
        Ok(collection)
    }

    fn tile_component_surface_summaries(
        &self,
    ) -> Result<Vec<Sentinel2TileSurfaceSummary>, Sentinel2TileSurfaceError> {
        self.tile_connected_components()
            .into_iter()
            .map(|tile_indices| {
                let mut surface = Sentinel2TileSurfaceSummary {
                    tile_indices: tile_indices.clone(),
                    improved_area_m2: 0.0,
                    degraded_area_m2: 0.0,
                    stable_area_m2: 0.0,
                    no_data_area_m2: 0.0,
                };
                for index in tile_indices {
                    let tile = &self.tiles()[index];
                    let pixel_area = utm_pixel_area_m2(tile)?;
                    surface.improved_area_m2 += pixel_area * tile.improved_pixels() as f64;
                    surface.degraded_area_m2 += pixel_area * tile.degraded_pixels() as f64;
                    surface.stable_area_m2 += pixel_area * tile.stable_pixels() as f64;
                    surface.no_data_area_m2 += pixel_area * tile.no_data_pixels() as f64;
                }
                Ok(surface)
            })
            .collect()
    }
}

/// Physical area metrics for one connected component, in square metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2TileSurfaceSummary {
    tile_indices: Vec<usize>,
    improved_area_m2: f64,
    degraded_area_m2: f64,
    stable_area_m2: f64,
    no_data_area_m2: f64,
}

impl Sentinel2TileSurfaceSummary {
    pub fn tile_indices(&self) -> &[usize] {
        &self.tile_indices
    }
    pub fn improved_area_m2(&self) -> f64 {
        self.improved_area_m2
    }
    pub fn degraded_area_m2(&self) -> f64 {
        self.degraded_area_m2
    }
    pub fn stable_area_m2(&self) -> f64 {
        self.stable_area_m2
    }
    pub fn no_data_area_m2(&self) -> f64 {
        self.no_data_area_m2
    }
    pub fn total_area_m2(&self) -> f64 {
        self.improved_area_m2 + self.degraded_area_m2 + self.stable_area_m2 + self.no_data_area_m2
    }
    /// Surface with a usable NDVI-change classification, excluding no-data.
    pub fn classified_area_m2(&self) -> f64 {
        self.improved_area_m2 + self.degraded_area_m2 + self.stable_area_m2
    }
    /// Share of classified surface that improved; zero when none is classified.
    pub fn improved_fraction(&self) -> f64 {
        fraction(self.improved_area_m2, self.classified_area_m2())
    }
    /// Share of classified surface that degraded; zero when none is classified.
    pub fn degraded_fraction(&self) -> f64 {
        fraction(self.degraded_area_m2, self.classified_area_m2())
    }
    /// Share of classified surface that remained stable; zero when none is classified.
    pub fn stable_fraction(&self) -> f64 {
        fraction(self.stable_area_m2, self.classified_area_m2())
    }
    /// Share of the total surface that has no usable NDVI-change data.
    pub fn no_data_fraction(&self) -> f64 {
        fraction(self.no_data_area_m2, self.total_area_m2())
    }
}

fn fraction(part: f64, total: f64) -> f64 {
    if total <= 0.0 || !total.is_finite() || !part.is_finite() {
        0.0
    } else {
        part / total
    }
}

/// Why a tile's physical area cannot safely be expressed in square metres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sentinel2TileSurfaceError {
    UnsupportedCrs,
    InvalidPixelArea,
}

fn utm_pixel_area_m2(
    tile: &Sentinel2NdviChangeTileSummary,
) -> Result<f64, Sentinel2TileSurfaceError> {
    let crs = tile.grid().crs().trim().to_ascii_uppercase();
    let Some(code) = crs
        .strip_prefix("EPSG:")
        .and_then(|value| value.parse::<u32>().ok())
    else {
        return Err(Sentinel2TileSurfaceError::UnsupportedCrs);
    };
    if !((32601..=32660).contains(&code) || (32701..=32760).contains(&code)) {
        return Err(Sentinel2TileSurfaceError::UnsupportedCrs);
    }
    let transform = tile.grid().transform();
    let determinant = transform[0] * transform[4] - transform[1] * transform[3];
    let pixel_area = determinant.abs();
    if !pixel_area.is_finite() || pixel_area <= 0.0 {
        return Err(Sentinel2TileSurfaceError::InvalidPixelArea);
    }
    Ok(pixel_area)
}

/// Transparent review ordering for a connected component; this is not an agronomic diagnosis.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2TileComponentPriority {
    component_index: usize,
    review_rank: usize,
    tile_indices: Vec<usize>,
    improved_area_m2: f64,
    degraded_area_m2: f64,
    stable_area_m2: f64,
    no_data_area_m2: f64,
    degraded_fraction: f64,
    no_data_fraction: f64,
}

impl Sentinel2TileComponentPriority {
    pub fn component_index(&self) -> usize {
        self.component_index
    }
    pub fn review_rank(&self) -> usize {
        self.review_rank
    }
    pub fn tile_indices(&self) -> &[usize] {
        &self.tile_indices
    }
    pub fn improved_area_m2(&self) -> f64 {
        self.improved_area_m2
    }
    pub fn degraded_area_m2(&self) -> f64 {
        self.degraded_area_m2
    }
    pub fn stable_area_m2(&self) -> f64 {
        self.stable_area_m2
    }
    pub fn no_data_area_m2(&self) -> f64 {
        self.no_data_area_m2
    }
    /// Area with a valid NDVI-change class, excluding no-data.
    pub fn classified_area_m2(&self) -> f64 {
        self.improved_area_m2 + self.degraded_area_m2 + self.stable_area_m2
    }
    /// Total component area, including no-data.
    pub fn total_area_m2(&self) -> f64 {
        self.classified_area_m2() + self.no_data_area_m2
    }
    /// Share of the component area with a valid NDVI-change class.
    pub fn classified_coverage_fraction(&self) -> f64 {
        fraction(self.classified_area_m2(), self.total_area_m2())
    }
    pub fn degraded_fraction(&self) -> f64 {
        self.degraded_fraction
    }
    /// Share of the component area without a usable NDVI-change class.
    pub fn no_data_fraction(&self) -> f64 {
        self.no_data_fraction
    }
}

/// Bounded aggregate statistics for one connected spatial component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sentinel2NdviTileComponentSummary {
    tile_indices: Vec<usize>,
    improved_pixels: usize,
    degraded_pixels: usize,
    stable_pixels: usize,
    no_data_pixels: usize,
}

impl Sentinel2NdviTileComponentSummary {
    pub fn tile_indices(&self) -> &[usize] {
        &self.tile_indices
    }
    pub fn tile_count(&self) -> usize {
        self.tile_indices.len()
    }
    pub fn improved_pixels(&self) -> usize {
        self.improved_pixels
    }
    pub fn degraded_pixels(&self) -> usize {
        self.degraded_pixels
    }
    pub fn stable_pixels(&self) -> usize {
        self.stable_pixels
    }
    pub fn no_data_pixels(&self) -> usize {
        self.no_data_pixels
    }
    pub fn total_pixels(&self) -> usize {
        self.improved_pixels + self.degraded_pixels + self.stable_pixels + self.no_data_pixels
    }

    /// Number of pixels with a classifiable NDVI change (excluding no-data).
    pub fn classified_pixels(&self) -> usize {
        self.improved_pixels + self.degraded_pixels + self.stable_pixels
    }

    /// Share of classified pixels that improved; zero when no pixels are classifiable.
    pub fn improved_fraction(&self) -> f64 {
        let total = self.classified_pixels();
        if total == 0 {
            0.0
        } else {
            self.improved_pixels as f64 / total as f64
        }
    }

    /// Share of classified pixels that degraded; zero when no pixels are classifiable.
    pub fn degraded_fraction(&self) -> f64 {
        let total = self.classified_pixels();
        if total == 0 {
            0.0
        } else {
            self.degraded_pixels as f64 / total as f64
        }
    }

    /// Share of classified pixels that remained stable; zero when none are classifiable.
    pub fn stable_fraction(&self) -> f64 {
        let total = self.classified_pixels();
        if total == 0 {
            0.0
        } else {
            self.stable_pixels as f64 / total as f64
        }
    }

    /// Share of all pixels that have no usable NDVI change data.
    pub fn no_data_fraction(&self) -> f64 {
        let total = self.total_pixels();
        if total == 0 {
            0.0
        } else {
            self.no_data_pixels as f64 / total as f64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Sentinel2NdviTileComponentSummary, Sentinel2NdviTileTopology, Sentinel2TileSurfaceError,
    };
    use crate::sentinel2_ndvi::{
        Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid,
    };

    fn summary_with_tiles(
        origins: &[(f64, f64)],
    ) -> crate::sentinel2_ndvi::Sentinel2NdviChangeSummary {
        summary_with_tiles_at(1_700_000_000, 1_800_000_000, origins)
    }

    fn summary_with_tiles_at(
        earlier: i64,
        later: i64,
        origins: &[(f64, f64)],
    ) -> crate::sentinel2_ndvi::Sentinel2NdviChangeSummary {
        let mut accumulator = Sentinel2NdviChangeAccumulator::new(earlier, later, 0.01).unwrap();
        for (x, y) in origins {
            let grid = Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, *x, 0.0, -10.0, *y]);
            let before =
                Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.2)], grid.clone());
            let after = Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], grid);
            accumulator.push_window(&before, &after).unwrap();
        }
        accumulator.finish().unwrap()
    }

    #[test]
    fn projected_utm_component_surface_uses_affine_pixel_area() {
        let summary = summary_with_tiles(&[(500_000.0, 4_100_000.0), (500_010.0, 4_100_000.0)]);
        let surfaces = summary.tile_component_surface_summaries().unwrap();
        assert_eq!(surfaces.len(), 1);
        assert!((surfaces[0].total_area_m2() - 200.0).abs() < 1e-9);
        assert!((surfaces[0].improved_area_m2() - 200.0).abs() < 1e-9);
        assert_eq!(surfaces[0].no_data_area_m2(), 0.0);
    }

    #[test]
    fn geographic_crs_is_rejected_for_square_metre_area() {
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        let grid = Sentinel2RasterGrid::new("EPSG:4326", [0.0001, 0.0, 3.0, 0.0, -0.0001, 36.0]);
        let before =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.2)], grid.clone());
        let after = Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], grid);
        accumulator.push_window(&before, &after).unwrap();
        let summary = accumulator.finish().unwrap();
        assert_eq!(
            summary.tile_component_surface_summaries(),
            Err(Sentinel2TileSurfaceError::UnsupportedCrs)
        );
    }

    #[test]
    fn component_feature_collection_exports_wgs84_multipolygons_and_surface_metrics() {
        let summary = summary_with_tiles(&[(500_000.0, 4_100_000.0), (500_010.0, 4_100_000.0)]);
        let layer = summary.tile_component_feature_collection().unwrap();
        assert_eq!(layer["type"], "FeatureCollection");
        assert_eq!(layer["coordinate_reference_system"], "EPSG:4326");
        assert_eq!(layer["features"].as_array().unwrap().len(), 1);
        let feature = &layer["features"][0];
        assert_eq!(feature["geometry"]["type"], "MultiPolygon");
        assert_eq!(
            feature["geometry"]["coordinates"].as_array().unwrap().len(),
            2
        );
        assert_eq!(feature["properties"]["tile_count"], 2);
        assert_eq!(feature["properties"]["review_rank"], 1);
        assert_eq!(feature["properties"]["classified_coverage_fraction"], 1.0);
        assert_eq!(feature["properties"]["source_crs"], "EPSG:32631");
        assert_eq!(feature["properties"]["improved_area_m2"], 200.0);
        assert_eq!(feature["properties"]["classified_area_m2"], 200.0);
        assert_eq!(feature["properties"]["improved_fraction"], 1.0);
        assert_eq!(feature["properties"]["no_data_fraction"], 0.0);
        assert_eq!(feature["properties"]["earlier_acquired_at"], 1_700_000_000);
        assert_eq!(feature["properties"]["later_acquired_at"], 1_800_000_000);
    }

    #[test]
    fn physical_surface_fractions_exclude_no_data_from_classified_denominator() {
        let surface = super::Sentinel2TileSurfaceSummary {
            tile_indices: vec![0],
            improved_area_m2: 20.0,
            degraded_area_m2: 10.0,
            stable_area_m2: 30.0,
            no_data_area_m2: 40.0,
        };
        assert_eq!(surface.classified_area_m2(), 60.0);
        assert!((surface.improved_fraction() - 1.0 / 3.0).abs() < 1e-12);
        assert!((surface.degraded_fraction() - 1.0 / 6.0).abs() < 1e-12);
        assert!((surface.stable_fraction() - 0.5).abs() < 1e-12);
        assert!((surface.no_data_fraction() - 0.4).abs() < 1e-12);
    }

    #[test]
    fn physical_surface_fractions_are_zero_for_empty_area() {
        let surface = super::Sentinel2TileSurfaceSummary {
            tile_indices: vec![],
            improved_area_m2: 0.0,
            degraded_area_m2: 0.0,
            stable_area_m2: 0.0,
            no_data_area_m2: 0.0,
        };
        assert_eq!(surface.classified_area_m2(), 0.0);
        assert_eq!(surface.improved_fraction(), 0.0);
        assert_eq!(surface.degraded_fraction(), 0.0);
        assert_eq!(surface.stable_fraction(), 0.0);
        assert_eq!(surface.no_data_fraction(), 0.0);
    }

    #[test]
    fn no_data_share_uses_all_pixels_and_zero_classified_pixels_are_safe() {
        let summary = Sentinel2NdviTileComponentSummary {
            tile_indices: vec![0],
            improved_pixels: 0,
            degraded_pixels: 0,
            stable_pixels: 0,
            no_data_pixels: 3,
        };
        assert_eq!(summary.classified_pixels(), 0);
        assert_eq!(summary.improved_fraction(), 0.0);
        assert_eq!(summary.degraded_fraction(), 0.0);
        assert_eq!(summary.stable_fraction(), 0.0);
        assert_eq!(summary.no_data_fraction(), 1.0);
    }

    #[test]
    fn corner_only_contact_does_not_connect_tiles() {
        let summary = summary_with_tiles(&[(500_000.0, 4_100_000.0), (500_010.0, 4_100_010.0)]);
        assert!(summary.tile_adjacencies().is_empty());
        assert_eq!(summary.tile_connected_components(), vec![vec![0], vec![1]]);
    }

    #[test]
    fn connected_components_group_chains_and_keep_isolated_tiles() {
        let summary = summary_with_tiles(&[
            (500_000.0, 4_100_000.0),
            (500_010.0, 4_100_000.0),
            (500_020.0, 4_100_000.0),
            (500_100.0, 4_100_000.0),
        ]);
        assert_eq!(
            summary.tile_connected_components(),
            vec![vec![0, 1, 2], vec![3]]
        );
        let components = summary.tile_component_summaries();
        assert_eq!(components.len(), 2);
        assert_eq!(components[0].tile_indices(), &[0, 1, 2]);
        assert_eq!(components[0].tile_count(), 3);
        assert_eq!(components[0].improved_pixels(), 3);
        assert_eq!(components[0].total_pixels(), 3);
        assert_eq!(components[0].classified_pixels(), 3);
        assert_eq!(components[0].improved_fraction(), 1.0);
        assert_eq!(components[0].degraded_fraction(), 0.0);
        assert_eq!(components[1].tile_indices(), &[3]);
        assert_eq!(components[1].total_pixels(), 1);
        assert_eq!(components[1].improved_fraction(), 1.0);
        let _: Option<Sentinel2NdviTileComponentSummary> = components.first().cloned();
    }
    #[test]
    fn component_review_ranking_orders_degradation_without_treating_no_data_as_damage() {
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();

        let wide_grid = Sentinel2RasterGrid::new(
            "EPSG:32631",
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
        );
        let wide_before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            2,
            1,
            vec![Some(0.4), Some(0.2)],
            wide_grid.clone(),
        );
        let wide_after = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            2,
            1,
            vec![Some(0.2), Some(0.2)],
            wide_grid,
        );
        accumulator.push_window(&wide_before, &wide_after).unwrap();

        let narrow_grid = Sentinel2RasterGrid::new(
            "EPSG:32631",
            [10.0, 0.0, 500_100.0, 0.0, -10.0, 4_100_000.0],
        );
        let narrow_before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            1,
            1,
            vec![Some(0.4)],
            narrow_grid.clone(),
        );
        let narrow_after =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.2)], narrow_grid);
        accumulator
            .push_window(&narrow_before, &narrow_after)
            .unwrap();

        let missing_grid = Sentinel2RasterGrid::new(
            "EPSG:32631",
            [10.0, 0.0, 500_200.0, 0.0, -10.0, 4_100_000.0],
        );
        let missing_before =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![None], missing_grid.clone());
        let missing_after =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![None], missing_grid);
        accumulator
            .push_window(&missing_before, &missing_after)
            .unwrap();

        let summary = accumulator.finish().unwrap();
        let ranking = summary.rank_tile_components_for_review().unwrap();

        assert_eq!(
            ranking
                .iter()
                .map(|entry| entry.component_index())
                .collect::<Vec<_>>(),
            vec![1, 0, 2]
        );
        assert_eq!(
            ranking
                .iter()
                .map(|entry| entry.review_rank())
                .collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert!((ranking[0].degraded_area_m2() - 100.0).abs() < 1e-9);
        assert!((ranking[0].degraded_fraction() - 1.0).abs() < 1e-12);
        assert!((ranking[1].degraded_area_m2() - 100.0).abs() < 1e-9);
        assert!((ranking[1].degraded_fraction() - 0.5).abs() < 1e-12);
        assert_eq!(ranking[2].degraded_area_m2(), 0.0);
        assert_eq!(ranking[2].no_data_area_m2(), 100.0);
        assert_eq!(ranking[2].no_data_fraction(), 1.0);
        assert_eq!(ranking[2].classified_area_m2(), 0.0);
        assert_eq!(ranking[2].total_area_m2(), 100.0);
        assert_eq!(ranking[2].classified_coverage_fraction(), 0.0);
        assert_eq!(ranking[0].classified_area_m2(), 100.0);
        assert_eq!(ranking[0].total_area_m2(), 100.0);
        assert_eq!(ranking[0].classified_coverage_fraction(), 1.0);
    }

    #[test]
    fn temporal_series_requires_matching_tile_grids_and_orders_observations() {
        use super::Sentinel2NdviTemporalSeries;
        use crate::sentinel2_ndvi::{
            Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid,
            Sentinel2TemporalChangeError,
        };

        fn observation(
            earlier: i64,
            later: i64,
            before_value: f64,
            after_value: f64,
        ) -> crate::sentinel2_ndvi::Sentinel2NdviChangeSummary {
            let grid = Sentinel2RasterGrid::new(
                "EPSG:32631",
                [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0],
            );
            let before = Sentinel2RasterBand::new_georeferenced(
                "NDVI",
                2,
                1,
                vec![Some(before_value), Some(before_value)],
                grid.clone(),
            );
            let after = Sentinel2RasterBand::new_georeferenced(
                "NDVI",
                2,
                1,
                vec![Some(after_value), Some(after_value)],
                grid,
            );
            let mut accumulator =
                Sentinel2NdviChangeAccumulator::new(earlier, later, 0.01).unwrap();
            accumulator.push_window(&before, &after).unwrap();
            accumulator.finish().unwrap()
        }

        let first = observation(1_700_000_000, 1_710_000_000, 0.5, 0.2);
        let second = observation(1_710_000_000, 1_720_000_000, 0.5, 0.3);
        let series = Sentinel2NdviTemporalSeries::from_summaries(&[&first, &second]).unwrap();
        assert_eq!(series.observations().len(), 2);
        assert_eq!(series.observations()[0].later_acquired_at(), 1_710_000_000);
        assert_eq!(series.observations()[1].later_acquired_at(), 1_720_000_000);
        assert_eq!(series.observations()[0].degraded_pixels(), 2);
        assert_eq!(series.observations()[1].degraded_pixels(), 2);

        let shifted = observation(1_720_000_000, 1_730_000_000, 0.5, 0.3);
        let shifted_grid = {
            let grid = Sentinel2RasterGrid::new(
                "EPSG:32631",
                [10.0, 0.0, 500010.0, 0.0, -10.0, 4100000.0],
            );
            let before = Sentinel2RasterBand::new_georeferenced(
                "NDVI",
                2,
                1,
                vec![Some(0.5), Some(0.5)],
                grid.clone(),
            );
            let after = Sentinel2RasterBand::new_georeferenced(
                "NDVI",
                2,
                1,
                vec![Some(0.3), Some(0.3)],
                grid,
            );
            let mut accumulator =
                Sentinel2NdviChangeAccumulator::new(1_720_000_000, 1_730_000_000, 0.01).unwrap();
            accumulator.push_window(&before, &after).unwrap();
            accumulator.finish().unwrap()
        };
        let _ = shifted;
        assert_eq!(
            Sentinel2NdviTemporalSeries::from_summaries(&[&first, &shifted_grid]),
            Err(Sentinel2TemporalChangeError::MismatchedGrid)
        );
    }

    #[test]
    fn component_lineage_detects_a_split_when_a_bridge_tile_disappears() {
        let previous = summary_with_tiles_at(
            1_700_000_000,
            1_710_000_000,
            &[
                (500_000.0, 4_100_000.0),
                (500_010.0, 4_100_000.0),
                (500_020.0, 4_100_000.0),
            ],
        );
        let current = summary_with_tiles_at(
            1_710_000_000,
            1_720_000_000,
            &[(500_000.0, 4_100_000.0), (500_020.0, 4_100_000.0)],
        );
        let lineage = super::compare_sentinel2_tile_component_lineage(&previous, &current).unwrap();
        assert_eq!(lineage.relationships().len(), 2);
        assert!(lineage.relationships().iter().all(|edge| {
            edge.previous_component_index() == 0
                && edge.relationship() == super::Sentinel2TileComponentRelationship::Split
                && edge.shared_tile_count() == 1
        }));
        assert!(lineage.unmatched_previous_components().is_empty());
        assert!(lineage.unmatched_current_components().is_empty());
    }

    #[test]
    fn component_lineage_detects_a_merge_when_a_bridge_tile_appears() {
        let previous = summary_with_tiles_at(
            1_700_000_000,
            1_710_000_000,
            &[(500_000.0, 4_100_000.0), (500_020.0, 4_100_000.0)],
        );
        let current = summary_with_tiles_at(
            1_710_000_000,
            1_720_000_000,
            &[
                (500_000.0, 4_100_000.0),
                (500_010.0, 4_100_000.0),
                (500_020.0, 4_100_000.0),
            ],
        );
        let lineage = super::compare_sentinel2_tile_component_lineage(&previous, &current).unwrap();
        assert_eq!(lineage.relationships().len(), 2);
        assert!(lineage.relationships().iter().all(|edge| {
            edge.current_component_index() == 0
                && edge.relationship() == super::Sentinel2TileComponentRelationship::Merge
                && edge.shared_tile_count() == 1
        }));
        assert!(lineage.unmatched_previous_components().is_empty());
        assert!(lineage.unmatched_current_components().is_empty());
    }

    #[test]
    fn component_lineage_reports_overlap_share_on_both_sides() {
        let previous = summary_with_tiles_at(
            1_700_000_000,
            1_710_000_000,
            &[
                (500_000.0, 4_100_000.0),
                (500_010.0, 4_100_000.0),
                (500_020.0, 4_100_000.0),
            ],
        );
        let current = summary_with_tiles_at(
            1_710_000_000,
            1_720_000_000,
            &[(500_000.0, 4_100_000.0), (500_020.0, 4_100_000.0)],
        );
        let lineage = super::compare_sentinel2_tile_component_lineage(&previous, &current).unwrap();
        let edge = &lineage.relationships()[0];
        assert!((edge.previous_coverage_fraction() - 1.0 / 3.0).abs() < 1e-12);
        assert_eq!(edge.current_coverage_fraction(), 1.0);
    }

    #[test]
    fn temporal_series_matches_tiles_by_spatial_footprint_not_input_order() {
        use super::Sentinel2NdviTemporalSeries;

        fn make_summary(
            earlier: i64,
            later: i64,
            tiles: &[(f64, bool)],
        ) -> crate::sentinel2_ndvi::Sentinel2NdviChangeSummary {
            let mut accumulator =
                Sentinel2NdviChangeAccumulator::new(earlier, later, 0.01).unwrap();
            for (x, degraded) in tiles {
                let grid = Sentinel2RasterGrid::new(
                    "EPSG:32631",
                    [10.0, 0.0, *x, 0.0, -10.0, 4_100_000.0],
                );
                let before_value = if *degraded { 0.5 } else { 0.2 };
                let after_value = if *degraded { 0.2 } else { 0.4 };
                let before = Sentinel2RasterBand::new_georeferenced(
                    "NDVI",
                    1,
                    1,
                    vec![Some(before_value)],
                    grid.clone(),
                );
                let after = Sentinel2RasterBand::new_georeferenced(
                    "NDVI",
                    1,
                    1,
                    vec![Some(after_value)],
                    grid,
                );
                accumulator.push_window(&before, &after).unwrap();
            }
            accumulator.finish().unwrap()
        }

        let first = make_summary(
            1_700_000_000,
            1_710_000_000,
            &[(500_000.0, true), (500_100.0, false)],
        );
        let second = make_summary(
            1_710_000_000,
            1_720_000_000,
            &[(500_100.0, true), (500_000.0, false)],
        );
        let series = Sentinel2NdviTemporalSeries::from_summaries(&[&first, &second]).unwrap();
        let first_tiles = series.observations()[0].tiles();
        let second_tiles = series.observations()[1].tiles();
        assert_eq!(first_tiles.len(), 2);
        assert_eq!(second_tiles.len(), 2);
        assert_eq!(first_tiles[0].grid().transform()[2], 500_000.0);
        assert_eq!(second_tiles[0].grid().transform()[2], 500_000.0);
        assert_eq!(first_tiles[0].degraded_pixels(), 1);
        assert_eq!(second_tiles[0].degraded_pixels(), 0);
        assert_eq!(first_tiles[1].grid().transform()[2], 500_100.0);
        assert_eq!(second_tiles[1].grid().transform()[2], 500_100.0);
        assert_eq!(first_tiles[1].degraded_pixels(), 0);
        assert_eq!(second_tiles[1].degraded_pixels(), 1);
    }

    #[test]
    fn temporal_series_exposes_spatial_components_in_canonical_tile_order() {
        use super::Sentinel2NdviTemporalSeries;

        let summary = summary_with_tiles(&[
            (500_000.0, 4_100_000.0),
            (500_010.0, 4_100_000.0),
            (500_020.0, 4_100_000.0),
            (500_100.0, 4_100_000.0),
        ]);
        let series = Sentinel2NdviTemporalSeries::from_summaries(&[&summary]).unwrap();
        assert_eq!(
            series.observations()[0].components(),
            &[vec![0, 1, 2], vec![3]]
        );
    }

    #[test]
    fn component_lineage_matches_partially_overlapping_tiles_after_grid_shift() {
        use crate::sentinel2_ndvi::{
            Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid,
        };

        fn make_summary(
            earlier: i64,
            later: i64,
            x: f64,
        ) -> crate::sentinel2_ndvi::Sentinel2NdviChangeSummary {
            let grid =
                Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, x, 0.0, -10.0, 4_100_000.0]);
            let before = Sentinel2RasterBand::new_georeferenced(
                "NDVI",
                2,
                1,
                vec![Some(0.2), Some(0.2)],
                grid.clone(),
            );
            let after = Sentinel2RasterBand::new_georeferenced(
                "NDVI",
                2,
                1,
                vec![Some(0.4), Some(0.4)],
                grid,
            );
            let mut accumulator =
                Sentinel2NdviChangeAccumulator::new(earlier, later, 0.01).unwrap();
            accumulator.push_window(&before, &after).unwrap();
            accumulator.finish().unwrap()
        }

        let previous = make_summary(1_700_000_000, 1_710_000_000, 500_000.0);
        let current = make_summary(1_710_000_000, 1_720_000_000, 500_010.0);
        let lineage = super::compare_sentinel2_tile_component_lineage(&previous, &current).unwrap();

        assert_eq!(lineage.relationships().len(), 1);
        let edge = &lineage.relationships()[0];
        assert_eq!(edge.overlapping_tile_pair_count(), 1);
        assert!((edge.previous_overlap_fraction() - 0.5).abs() < 1e-9);
        assert!((edge.current_overlap_fraction() - 0.5).abs() < 1e-9);
        assert_eq!(
            edge.relationship(),
            super::Sentinel2TileComponentRelationship::Continuity
        );
        assert!(lineage.unmatched_previous_components().is_empty());
        assert!(lineage.unmatched_current_components().is_empty());
    }

    #[test]
    fn component_lineage_handles_rotated_affine_tiles() {
        use crate::sentinel2_ndvi::{
            Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid,
        };

        fn make_summary(
            earlier: i64,
            later: i64,
            origin_x: f64,
            origin_y: f64,
        ) -> crate::sentinel2_ndvi::Sentinel2NdviChangeSummary {
            let grid =
                Sentinel2RasterGrid::new("EPSG:32631", [6.0, 8.0, origin_x, -8.0, 6.0, origin_y]);
            let before =
                Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.2)], grid.clone());
            let after = Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], grid);
            let mut accumulator =
                Sentinel2NdviChangeAccumulator::new(earlier, later, 0.01).unwrap();
            accumulator.push_window(&before, &after).unwrap();
            accumulator.finish().unwrap()
        }

        let previous = make_summary(1_700_000_000, 1_710_000_000, 500_000.0, 4_100_000.0);
        let current = make_summary(1_710_000_000, 1_720_000_000, 500_003.0, 4_099_996.0);
        let lineage = super::compare_sentinel2_tile_component_lineage(&previous, &current).unwrap();

        assert_eq!(lineage.relationships().len(), 1);
        assert!((lineage.relationships()[0].previous_overlap_fraction() - 0.5).abs() < 1e-8);
        assert!((lineage.relationships()[0].current_overlap_fraction() - 0.5).abs() < 1e-8);
    }

    #[test]
    fn component_lineage_does_not_match_tiles_that_only_touch_at_an_edge() {
        use crate::sentinel2_ndvi::{
            Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid,
        };

        fn make_summary(
            earlier: i64,
            later: i64,
            x: f64,
        ) -> crate::sentinel2_ndvi::Sentinel2NdviChangeSummary {
            let grid =
                Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, x, 0.0, -10.0, 4_100_000.0]);
            let before =
                Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.2)], grid.clone());
            let after = Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], grid);
            let mut accumulator =
                Sentinel2NdviChangeAccumulator::new(earlier, later, 0.01).unwrap();
            accumulator.push_window(&before, &after).unwrap();
            accumulator.finish().unwrap()
        }

        let previous = make_summary(1_700_000_000, 1_710_000_000, 500_000.0);
        let current = make_summary(1_710_000_000, 1_720_000_000, 500_010.0);
        let lineage = super::compare_sentinel2_tile_component_lineage(&previous, &current).unwrap();

        assert!(lineage.relationships().is_empty());
        assert_eq!(lineage.unmatched_previous_components(), &[0]);
        assert_eq!(lineage.unmatched_current_components(), &[0]);
    }

    #[test]
    fn component_lineage_classifies_new_and_lost_footprints_as_lifecycle_events() {
        let previous = summary_with_tiles_at(
            1_700_000_000,
            1_710_000_000,
            &[(500_000.0, 4_100_000.0), (500_100.0, 4_100_000.0)],
        );
        let current = summary_with_tiles_at(
            1_710_000_000,
            1_720_000_000,
            &[(500_000.0, 4_100_000.0), (500_200.0, 4_100_000.0)],
        );
        let lineage = super::compare_sentinel2_tile_component_lineage(&previous, &current).unwrap();

        assert_eq!(
            lineage.lifecycle_events(),
            &[
                super::Sentinel2TileComponentLifecycleEvent::Disappeared {
                    previous_component_index: 1
                },
                super::Sentinel2TileComponentLifecycleEvent::Appeared {
                    current_component_index: 1
                }
            ]
        );
    }
}\n