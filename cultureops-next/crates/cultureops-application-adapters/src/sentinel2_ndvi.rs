//! Sentinel-2 NDVI calculation from aligned red and near-infrared reflectance samples.
/// Failure modes when deriving NDVI from a raster window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sentinel2NdviError {
    /// Reflectance must be finite and non-negative.
    InvalidReflectance,
    /// No pixel in the input window can produce an NDVI value.
    NoValidPixels,
    /// The supplied red and near-infrared bands are not B04 and B08.
    UnexpectedBandIdentity,
    /// The two raster bands do not describe the same pixel grid.
    MismatchedBandDimensions,
    /// The two bands have incompatible CRS or affine georeferencing.
    MismatchedBandGrid,
    /// A raster grid has an empty CRS or invalid affine transform.
    InvalidSpatialGrid,
    /// A raster window has zero dimensions or an inconsistent sample count.
    InvalidRasterWindow,
    /// Pixel counters overflowed while combining independent raster windows.
    StatisticsOverflow,
}

/// Errors while validating or comparing already-derived NDVI rasters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sentinel2TemporalChangeError {
    InvalidDimensions,
    InvalidNdviSample,
    InvalidThreshold,
    InvalidGrid,
    TileLimitExceeded,
    DuplicateTile,
    OverlappingTiles,
    IncompleteCoverage,
    NonChronologicalAcquisitions,
    MismatchedDimensions,
    MismatchedGrid,
    UnsupportedCrs,
    StatisticsOverflow,
}

/// A row-major NDVI raster with explicit spatial identity.
/// Missing samples remain missing and are never interpreted as zero.
#[derive(Debug, Clone, PartialEq)]
pub struct Sentinel2NdviRaster {
    acquired_at: i64,
    width: usize,
    height: usize,
    samples: Vec<Option<f64>>,
    grid: Sentinel2RasterGrid,
}

impl Sentinel2NdviRaster {
    pub fn new(
        acquired_at: i64,
        width: usize,
        height: usize,
        samples: Vec<Option<f64>>,
        grid: Sentinel2RasterGrid,
    ) -> Result<Self, Sentinel2TemporalChangeError> {
        let count = width
            .checked_mul(height)
            .ok_or(Sentinel2TemporalChangeError::InvalidDimensions)?;
        if width == 0
            || height == 0
            || samples.len() != count
            || !is_valid_spatial_grid(&grid, width, height)
        {
            return Err(Sentinel2TemporalChangeError::InvalidDimensions);
        }
        if samples
            .iter()
            .flatten()
            .any(|value| !value.is_finite() || !(-1.0..=1.0).contains(value))
        {
            return Err(Sentinel2TemporalChangeError::InvalidNdviSample);
        }
        Ok(Self {
            acquired_at,
            width,
            height,
            samples,
            grid,
        })
    }
}

/// Bounded-memory aggregate of pixel changes across paired NDVI windows.
/// It stores counters only; decoded samples are released after each window.
/// Per-window change statistics with the affine grid needed to place the
/// tile in the source CRS. Pixel deltas are deliberately not retained.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2NdviChangeTileSummary {
    width: usize,
    height: usize,
    grid: Sentinel2RasterGrid,
    improved_pixels: usize,
    degraded_pixels: usize,
    stable_pixels: usize,
    no_data_pixels: usize,
}

impl Sentinel2NdviChangeTileSummary {
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn grid(&self) -> &Sentinel2RasterGrid {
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
}

/// Aggregate change statistics plus georeferenced tile summaries. The tile
/// list is capped to prevent metadata growth from becoming unbounded.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2NdviChangeSummary {
    earlier_acquired_at: i64,
    later_acquired_at: i64,
    improved_pixels: usize,
    degraded_pixels: usize,
    stable_pixels: usize,
    no_data_pixels: usize,
    tiles: Vec<Sentinel2NdviChangeTileSummary>,
}

impl Sentinel2NdviChangeSummary {
    pub fn earlier_acquired_at(&self) -> i64 {
        self.earlier_acquired_at
    }
    pub fn later_acquired_at(&self) -> i64 {
        self.later_acquired_at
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
    pub fn tiles(&self) -> &[Sentinel2NdviChangeTileSummary] {
        &self.tiles
    }
    pub fn total_pixels(&self) -> usize {
        self.improved_pixels + self.degraded_pixels + self.stable_pixels + self.no_data_pixels
    }

    /// Builds a GeoJSON-shaped feature collection whose coordinates remain in the
    /// source CRS. This is intentionally not RFC 7946 GeoJSON until reprojected
    /// to WGS84 by a dedicated projection adapter.
    pub fn to_source_crs_feature_collection(&self) -> serde_json::Value {
        let crs = self.tiles.first().map(|tile| tile.grid.crs().to_owned());
        let features: Vec<serde_json::Value> = self
            .tile_footprints()
            .into_iter()
            .map(|footprint| {
                let corners = footprint.corners();
                let ring = vec![corners[0], corners[1], corners[2], corners[3], corners[0]];
                serde_json::json!({
                    "type": "Feature",
                    "geometry": {
                        "type": "Polygon",
                        "coordinates": [ring]
                    },
                    "properties": {
                        "width": footprint.width(),
                        "height": footprint.height(),
                        "crs": footprint.crs(),
                        "earlier_acquired_at": self.earlier_acquired_at,
                        "later_acquired_at": self.later_acquired_at,
                        "improved_pixels": footprint.improved_pixels(),
                        "degraded_pixels": footprint.degraded_pixels(),
                        "stable_pixels": footprint.stable_pixels(),
                        "no_data_pixels": footprint.no_data_pixels()
                    }
                })
            })
            .collect();
        serde_json::json!({
            "type": "FeatureCollection",
            "source_crs": crs,
            "coordinate_convention": "source_crs_not_wgs84",
            "features": features
        })
    }

    /// Reprojects the tile layer to WGS84 longitude/latitude for RFC 7946
    /// consumers. Supports geographic EPSG:4326 and WGS84 UTM zones (32601-32660,
    /// 32701-32760); unsupported datums/projections are rejected explicitly.
    pub fn to_wgs84_feature_collection(
        &self,
    ) -> Result<serde_json::Value, Sentinel2TemporalChangeError> {
        let mut features = Vec::with_capacity(self.tiles.len());
        let mut collection_bbox: Option<[f64; 4]> = None;
        for footprint in self.tile_footprints() {
            let code = parse_epsg_code(footprint.crs())
                .ok_or(Sentinel2TemporalChangeError::UnsupportedCrs)?;
            let mut ring = Vec::with_capacity(5);
            for corner in footprint.corners() {
                let [longitude, latitude] = reproject_coordinate_to_wgs84(*corner, code)?;
                ring.push([longitude, latitude]);
            }
            ring.push(ring[0]);

            let mut feature_bbox = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            for [longitude, latitude] in ring.iter().take(4) {
                feature_bbox[0] = feature_bbox[0].min(*longitude);
                feature_bbox[1] = feature_bbox[1].min(*latitude);
                feature_bbox[2] = feature_bbox[2].max(*longitude);
                feature_bbox[3] = feature_bbox[3].max(*latitude);
            }
            let centroid = [
                ring.iter().take(4).map(|point| point[0]).sum::<f64>() / 4.0,
                ring.iter().take(4).map(|point| point[1]).sum::<f64>() / 4.0,
            ];
            match &mut collection_bbox {
                Some(bounds) => {
                    bounds[0] = bounds[0].min(feature_bbox[0]);
                    bounds[1] = bounds[1].min(feature_bbox[1]);
                    bounds[2] = bounds[2].max(feature_bbox[2]);
                    bounds[3] = bounds[3].max(feature_bbox[3]);
                }
                None => collection_bbox = Some(feature_bbox),
            }

            features.push(serde_json::json!({
                "type": "Feature",
                "bbox": feature_bbox,
                "geometry": { "type": "Polygon", "coordinates": [ring] },
                "properties": {
                    "width": footprint.width(),
                    "height": footprint.height(),
                    "source_crs": footprint.crs(),
                    "centroid": centroid,
                    "earlier_acquired_at": self.earlier_acquired_at,
                    "later_acquired_at": self.later_acquired_at,
                    "improved_pixels": footprint.improved_pixels(),
                    "degraded_pixels": footprint.degraded_pixels(),
                    "stable_pixels": footprint.stable_pixels(),
                    "no_data_pixels": footprint.no_data_pixels()
                }
            }));
        }
        let mut collection = serde_json::json!({
            "type": "FeatureCollection",
            "coordinate_reference_system": "EPSG:4326",
            "features": features
        });
        if let Some(bounds) = collection_bbox {
            collection["bbox"] = serde_json::json!(bounds);
        }
        Ok(collection)
    }

    /// Finds tile pairs that share a non-zero boundary segment in the same CRS.
    /// Corner-only contact is not considered adjacency.
    pub fn tile_adjacencies(&self) -> Vec<Sentinel2NdviTileAdjacency> {
        let footprints = self.tile_footprints();
        let mut adjacencies = Vec::new();
        for first in 0..footprints.len() {
            for second in (first + 1)..footprints.len() {
                if !same_coordinate_reference_system(
                    footprints[first].crs(),
                    footprints[second].crs(),
                ) {
                    continue;
                }
                let mut shared_length: f64 = 0.0;
                for first_edge in 0..4 {
                    let a = footprints[first].corners()[first_edge];
                    let b = footprints[first].corners()[(first_edge + 1) % 4];
                    for second_edge in 0..4 {
                        let c = footprints[second].corners()[second_edge];
                        let d = footprints[second].corners()[(second_edge + 1) % 4];
                        shared_length =
                            shared_length.max(shared_collinear_segment_length(a, b, c, d));
                    }
                }
                if shared_length > 1e-8 {
                    adjacencies.push(Sentinel2NdviTileAdjacency {
                        first_tile_index: first,
                        second_tile_index: second,
                        shared_edge_length: shared_length,
                    });
                }
            }
        }
        adjacencies
    }

    /// Returns tile footprints in their native source CRS. Coordinates are
    /// intentionally not labelled WGS84; callers must reproject before using
    /// an RFC 7946 GeoJSON or web-map layer.
    pub fn tile_footprints(&self) -> Vec<Sentinel2NdviChangeTileFootprint> {
        self.tiles
            .iter()
            .map(|tile| {
                let transform = tile.grid.transform();
                let point = |column: f64, row: f64| {
                    [
                        transform[0] * column + transform[1] * row + transform[2],
                        transform[3] * column + transform[4] * row + transform[5],
                    ]
                };
                Sentinel2NdviChangeTileFootprint {
                    width: tile.width,
                    height: tile.height,
                    crs: tile.grid.crs().to_owned(),
                    corners: [
                        point(0.0, 0.0),
                        point(tile.width as f64, 0.0),
                        point(tile.width as f64, tile.height as f64),
                        point(0.0, tile.height as f64),
                    ],
                    improved_pixels: tile.improved_pixels,
                    degraded_pixels: tile.degraded_pixels,
                    stable_pixels: tile.stable_pixels,
                    no_data_pixels: tile.no_data_pixels,
                }
            })
            .collect()
    }
}

/// Pair of NDVI tiles sharing a boundary segment (indices refer to summary.tiles()).
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2NdviTileAdjacency {
    first_tile_index: usize,
    second_tile_index: usize,
    shared_edge_length: f64,
}

impl Sentinel2NdviTileAdjacency {
    pub fn first_tile_index(&self) -> usize {
        self.first_tile_index
    }
    pub fn second_tile_index(&self) -> usize {
        self.second_tile_index
    }
    pub fn shared_edge_length(&self) -> f64 {
        self.shared_edge_length
    }
}

fn shared_collinear_segment_length(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> f64 {
    const TOLERANCE: f64 = 1e-7;
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let length = dx.hypot(dy);
    if !length.is_finite() || length <= TOLERANCE {
        return 0.0;
    }
    let distance_from_line =
        |point: [f64; 2]| ((point[0] - a[0]) * dy - (point[1] - a[1]) * dx).abs() / length;
    if distance_from_line(c) > TOLERANCE || distance_from_line(d) > TOLERANCE {
        return 0.0;
    }
    let ux = dx / length;
    let uy = dy / length;
    let project = |point: [f64; 2]| (point[0] - a[0]) * ux + (point[1] - a[1]) * uy;
    let c_projection = project(c);
    let d_projection = project(d);
    let overlap_start = 0.0_f64.max(c_projection.min(d_projection));
    let overlap_end = length.min(c_projection.max(d_projection));
    (overlap_end - overlap_start).max(0.0)
}

/// Polygon footprint of one change tile, expressed in the tile's native CRS.
/// Corner order is top-left, top-right, bottom-right, bottom-left.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2NdviChangeTileFootprint {
    width: usize,
    height: usize,
    crs: String,
    corners: [[f64; 2]; 4],
    improved_pixels: usize,
    degraded_pixels: usize,
    stable_pixels: usize,
    no_data_pixels: usize,
}

impl Sentinel2NdviChangeTileFootprint {
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn crs(&self) -> &str {
        &self.crs
    }
    pub fn corners(&self) -> &[[f64; 2]; 4] {
        &self.corners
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
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2NdviChangeAccumulator {
    stable_threshold: f64,
    summary: Sentinel2NdviChangeSummary,
}

impl Sentinel2NdviChangeAccumulator {
    pub fn new(
        earlier_acquired_at: i64,
        later_acquired_at: i64,
        stable_threshold: f64,
    ) -> Result<Self, Sentinel2TemporalChangeError> {
        if later_acquired_at <= earlier_acquired_at {
            return Err(Sentinel2TemporalChangeError::NonChronologicalAcquisitions);
        }
        if !stable_threshold.is_finite() || !(0.0..=2.0).contains(&stable_threshold) {
            return Err(Sentinel2TemporalChangeError::InvalidThreshold);
        }
        Ok(Self {
            stable_threshold,
            summary: Sentinel2NdviChangeSummary {
                earlier_acquired_at,
                later_acquired_at,
                improved_pixels: 0,
                degraded_pixels: 0,
                stable_pixels: 0,
                no_data_pixels: 0,
                tiles: Vec::new(),
            },
        })
    }

    /// Consumes one pair of spatially aligned NDVI windows. Only aggregate
    /// counters survive this call; no per-pixel delta buffer is retained.
    pub fn push_window(
        &mut self,
        earlier: &Sentinel2RasterBand,
        later: &Sentinel2RasterBand,
    ) -> Result<(), Sentinel2TemporalChangeError> {
        let valid_dimensions = |band: &Sentinel2RasterBand| {
            band.width > 0
                && band.height > 0
                && band.width.checked_mul(band.height) == Some(band.samples.len())
        };
        if !valid_dimensions(earlier) || !valid_dimensions(later) {
            return Err(Sentinel2TemporalChangeError::InvalidDimensions);
        }
        for band in [earlier, later] {
            let Some(grid) = band.grid.as_ref() else {
                return Err(Sentinel2TemporalChangeError::InvalidGrid);
            };
            if !is_valid_spatial_grid(grid, band.width, band.height) {
                return Err(Sentinel2TemporalChangeError::InvalidGrid);
            }
            if band
                .samples
                .iter()
                .flatten()
                .any(|value| !value.is_finite() || !(-1.0..=1.0).contains(value))
            {
                return Err(Sentinel2TemporalChangeError::InvalidNdviSample);
            }
        }
        if earlier.width != later.width || earlier.height != later.height {
            return Err(Sentinel2TemporalChangeError::MismatchedDimensions);
        }
        let earlier_grid = earlier.grid.as_ref().expect("validated grid");
        let later_grid = later.grid.as_ref().expect("validated grid");
        let same_transform = earlier_grid
            .transform
            .iter()
            .zip(later_grid.transform.iter())
            .all(|(left, right)| (left - right).abs() <= 1e-9);
        if !same_coordinate_reference_system(&earlier_grid.crs, &later_grid.crs) || !same_transform
        {
            return Err(Sentinel2TemporalChangeError::MismatchedGrid);
        }

        for tile in &self.summary.tiles {
            if tile.width == earlier.width
                && tile.height == earlier.height
                && same_coordinate_reference_system(tile.grid.crs(), earlier_grid.crs())
                && tile
                    .grid
                    .transform()
                    .iter()
                    .zip(earlier_grid.transform())
                    .all(|(left, right)| (left - right).abs() <= 1e-9)
            {
                return Err(Sentinel2TemporalChangeError::DuplicateTile);
            }
            if georeferenced_windows_overlap(
                &tile.grid,
                tile.width,
                tile.height,
                earlier_grid,
                earlier.width,
                earlier.height,
            )? {
                return Err(Sentinel2TemporalChangeError::OverlappingTiles);
            }
        }
        if self.summary.tiles.len() >= 4096 {
            return Err(Sentinel2TemporalChangeError::TileLimitExceeded);
        }
        let mut next = self.summary.clone();
        let mut tile = Sentinel2NdviChangeTileSummary {
            width: earlier.width,
            height: earlier.height,
            grid: earlier_grid.clone(),
            improved_pixels: 0,
            degraded_pixels: 0,
            stable_pixels: 0,
            no_data_pixels: 0,
        };
        for (before, after) in earlier.samples.iter().zip(&later.samples) {
            let (global, local) = match (*before, *after) {
                (Some(before), Some(after)) => {
                    let delta = after - before;
                    if delta > self.stable_threshold {
                        (&mut next.improved_pixels, &mut tile.improved_pixels)
                    } else if delta < -self.stable_threshold {
                        (&mut next.degraded_pixels, &mut tile.degraded_pixels)
                    } else {
                        (&mut next.stable_pixels, &mut tile.stable_pixels)
                    }
                }
                _ => (&mut next.no_data_pixels, &mut tile.no_data_pixels),
            };
            *global = global
                .checked_add(1)
                .ok_or(Sentinel2TemporalChangeError::InvalidDimensions)?;
            *local = local
                .checked_add(1)
                .ok_or(Sentinel2TemporalChangeError::InvalidDimensions)?;
        }
        next.tiles.push(tile);
        self.summary = next;
        Ok(())
    }

    /// Finalizes only when the accepted tiles cover the complete declared
    /// scene grid. Tiles must share the scene CRS, resolution and orientation.
    pub fn finish_with_scene_coverage(
        self,
        scene_width: usize,
        scene_height: usize,
        scene_grid: &Sentinel2RasterGrid,
    ) -> Result<Sentinel2NdviChangeSummary, Sentinel2TemporalChangeError> {
        if scene_width == 0
            || scene_height == 0
            || !is_valid_spatial_grid(scene_grid, scene_width, scene_height)
        {
            return Err(Sentinel2TemporalChangeError::InvalidGrid);
        }
        let expected = scene_grid.transform();
        let mut covered_pixels = 0usize;
        let mut rectangles: Vec<(usize, usize, usize, usize)> =
            Vec::with_capacity(self.summary.tiles.len());
        for tile in &self.summary.tiles {
            let grid = tile.grid();
            if !same_coordinate_reference_system(scene_grid.crs(), grid.crs()) {
                return Err(Sentinel2TemporalChangeError::MismatchedGrid);
            }
            let actual = grid.transform();
            for index in [0, 1, 3, 4] {
                if (expected[index] - actual[index]).abs() > 1e-9 {
                    return Err(Sentinel2TemporalChangeError::MismatchedGrid);
                }
            }
            let determinant = expected[0] * expected[4] - expected[1] * expected[3];
            if !determinant.is_finite() || determinant.abs() <= f64::EPSILON {
                return Err(Sentinel2TemporalChangeError::InvalidGrid);
            }
            let dx = actual[2] - expected[2];
            let dy = actual[5] - expected[5];
            let column = (dx * expected[4] - expected[1] * dy) / determinant;
            let row = (expected[0] * dy - dx * expected[3]) / determinant;
            if !column.is_finite() || !row.is_finite() {
                return Err(Sentinel2TemporalChangeError::InvalidGrid);
            }
            let rounded_column = column.round();
            let rounded_row = row.round();
            if (column - rounded_column).abs() > 1e-6
                || (row - rounded_row).abs() > 1e-6
                || rounded_column < 0.0
                || rounded_row < 0.0
            {
                return Err(Sentinel2TemporalChangeError::IncompleteCoverage);
            }
            let x = rounded_column as usize;
            let y = rounded_row as usize;
            let right = x
                .checked_add(tile.width())
                .ok_or(Sentinel2TemporalChangeError::InvalidDimensions)?;
            let bottom = y
                .checked_add(tile.height())
                .ok_or(Sentinel2TemporalChangeError::InvalidDimensions)?;
            if right > scene_width || bottom > scene_height {
                return Err(Sentinel2TemporalChangeError::IncompleteCoverage);
            }
            for &(other_x, other_y, other_right, other_bottom) in &rectangles {
                if x < other_right && right > other_x && y < other_bottom && bottom > other_y {
                    return Err(Sentinel2TemporalChangeError::OverlappingTiles);
                }
            }
            let area = tile
                .width()
                .checked_mul(tile.height())
                .ok_or(Sentinel2TemporalChangeError::InvalidDimensions)?;
            covered_pixels = covered_pixels
                .checked_add(area)
                .ok_or(Sentinel2TemporalChangeError::InvalidDimensions)?;
            rectangles.push((x, y, right, bottom));
        }
        let scene_pixels = scene_width
            .checked_mul(scene_height)
            .ok_or(Sentinel2TemporalChangeError::InvalidDimensions)?;
        if covered_pixels != scene_pixels {
            return Err(Sentinel2TemporalChangeError::IncompleteCoverage);
        }
        Ok(self.summary)
    }

    pub fn finish(self) -> Result<Sentinel2NdviChangeSummary, Sentinel2TemporalChangeError> {
        Ok(self.summary)
    }
}

/// Pixel-level changes between two acquisitions already reprojected onto
/// the same grid. Positive deltas mean higher NDVI in the later acquisition.
#[derive(Debug, Clone, PartialEq)]
pub struct Sentinel2NdviChangeMap {
    earlier_acquired_at: i64,
    later_acquired_at: i64,
    width: usize,
    height: usize,
    grid: Sentinel2RasterGrid,
    deltas: Vec<Option<f64>>,
    improved_pixels: usize,
    degraded_pixels: usize,
    stable_pixels: usize,
    no_data_pixels: usize,
}

impl Sentinel2NdviChangeMap {
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn grid(&self) -> &Sentinel2RasterGrid {
        &self.grid
    }
    pub fn earlier_acquired_at(&self) -> i64 {
        self.earlier_acquired_at
    }
    pub fn later_acquired_at(&self) -> i64 {
        self.later_acquired_at
    }
    pub fn deltas(&self) -> &[Option<f64>] {
        &self.deltas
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

    /// Reprojects the raster footprint to WGS84 for RFC 7946 web maps.
    /// Only explicitly supported EPSG projections are accepted.
    pub fn to_wgs84_feature_collection(
        &self,
    ) -> Result<serde_json::Value, Sentinel2TemporalChangeError> {
        let epsg =
            parse_epsg_code(self.grid.crs()).ok_or(Sentinel2TemporalChangeError::UnsupportedCrs)?;
        let transform = self.grid.transform;
        let coordinate = |column: f64, row: f64| {
            [
                transform[0] * column + transform[1] * row + transform[2],
                transform[3] * column + transform[4] * row + transform[5],
            ]
        };
        let width = self.width as f64;
        let height = self.height as f64;
        let source_corners = [
            coordinate(0.0, 0.0),
            coordinate(width, 0.0),
            coordinate(width, height),
            coordinate(0.0, height),
        ];
        let mut ring = Vec::with_capacity(5);
        for corner in source_corners {
            ring.push(reproject_coordinate_to_wgs84(corner, epsg)?);
        }
        ring.push(ring[0]);

        let mut bbox = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for [longitude, latitude] in ring.iter().take(4) {
            bbox[0] = bbox[0].min(*longitude);
            bbox[1] = bbox[1].min(*latitude);
            bbox[2] = bbox[2].max(*longitude);
            bbox[3] = bbox[3].max(*latitude);
        }
        Ok(serde_json::json!({
            "type": "FeatureCollection",
            "coordinate_reference_system": "EPSG:4326",
            "bbox": bbox,
            "features": [{
                "type": "Feature",
                "bbox": bbox,
                "geometry": { "type": "Polygon", "coordinates": [ring] },
                "properties": {
                    "width": self.width,
                    "height": self.height,
                    "earlier_acquired_at": self.earlier_acquired_at,
                    "later_acquired_at": self.later_acquired_at,
                    "improved_pixels": self.improved_pixels,
                    "degraded_pixels": self.degraded_pixels,
                    "stable_pixels": self.stable_pixels,
                    "no_data_pixels": self.no_data_pixels,
                    "total_pixels": self.deltas.len()
                }
            }]
        }))
    }

    /// Exports the raster footprint and aggregate change metrics in the source CRS.
    /// Coordinates are not WGS84 and must not be presented as longitude/latitude.
    pub fn to_source_crs_feature_collection(&self) -> serde_json::Value {
        let transform = self.grid.transform;
        let coordinate = |column: f64, row: f64| {
            [
                transform[0] * column + transform[1] * row + transform[2],
                transform[3] * column + transform[4] * row + transform[5],
            ]
        };
        let width = self.width as f64;
        let height = self.height as f64;
        let mut ring = vec![
            coordinate(0.0, 0.0),
            coordinate(width, 0.0),
            coordinate(width, height),
            coordinate(0.0, height),
        ];
        ring.push(ring[0]);
        serde_json::json!({
            "type": "FeatureCollection",
            "source_crs": self.grid.crs,
            "coordinate_convention": "source_crs_not_wgs84",
            "features": [{
                "type": "Feature",
                "geometry": { "type": "Polygon", "coordinates": [ring] },
                "properties": {
                    "width": self.width,
                    "height": self.height,
                    "earlier_acquired_at": self.earlier_acquired_at,
                    "later_acquired_at": self.later_acquired_at,
                    "improved_pixels": self.improved_pixels,
                    "degraded_pixels": self.degraded_pixels,
                    "stable_pixels": self.stable_pixels,
                    "no_data_pixels": self.no_data_pixels,
                    "total_pixels": self.deltas.len()
                }
            }]
        })
    }
}

/// Compares two NDVI rasters only when dimensions, CRS and affine transform
/// match. stable_threshold is an absolute NDVI delta, not a percentage.
pub fn compare_sentinel2_ndvi_rasters(
    earlier: &Sentinel2NdviRaster,
    later: &Sentinel2NdviRaster,
    stable_threshold: f64,
) -> Result<Sentinel2NdviChangeMap, Sentinel2TemporalChangeError> {
    if !stable_threshold.is_finite() || !(0.0..=2.0).contains(&stable_threshold) {
        return Err(Sentinel2TemporalChangeError::InvalidThreshold);
    }
    if later.acquired_at <= earlier.acquired_at {
        return Err(Sentinel2TemporalChangeError::NonChronologicalAcquisitions);
    }
    if earlier.width != later.width || earlier.height != later.height {
        return Err(Sentinel2TemporalChangeError::MismatchedDimensions);
    }
    let same_transform = earlier
        .grid
        .transform
        .iter()
        .zip(later.grid.transform.iter())
        .all(|(left, right)| (left - right).abs() <= 1e-9);
    if !same_coordinate_reference_system(&earlier.grid.crs, &later.grid.crs) || !same_transform {
        return Err(Sentinel2TemporalChangeError::MismatchedGrid);
    }
    let mut result = Sentinel2NdviChangeMap {
        earlier_acquired_at: earlier.acquired_at,
        later_acquired_at: later.acquired_at,
        width: earlier.width,
        height: earlier.height,
        grid: earlier.grid.clone(),
        deltas: Vec::with_capacity(earlier.samples.len()),
        improved_pixels: 0,
        degraded_pixels: 0,
        stable_pixels: 0,
        no_data_pixels: 0,
    };
    for (before, after) in earlier.samples.iter().zip(&later.samples) {
        let Some((before, after)) = before.zip(*after) else {
            result.deltas.push(None);
            result.no_data_pixels += 1;
            continue;
        };
        let delta = after - before;
        result.deltas.push(Some(delta));
        if delta > stable_threshold {
            result.improved_pixels += 1;
        } else if delta < -stable_threshold {
            result.degraded_pixels += 1;
        } else {
            result.stable_pixels += 1;
        }
    }
    Ok(result)
}

/// A decoded, row-major raster window for one Sentinel-2 spectral band.
///
/// Samples are surface-reflectance values after scale/offset conversion and
/// nodata masking by the platform-specific raster decoder. This portable
/// type deliberately does not claim to decode GeoTIFF/JP2 bytes itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Sentinel2RasterBand {
    asset_key: String,
    width: usize,
    height: usize,
    samples: Vec<Option<f64>>,
    grid: Option<Sentinel2RasterGrid>,
}

/// Spatial identity of a decoded raster window. The affine transform maps
/// pixel coordinates (column, row) to CRS coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Sentinel2RasterGrid {
    crs: String,
    transform: [f64; 6],
}

impl Sentinel2RasterGrid {
    pub fn new(crs: impl Into<String>, transform: [f64; 6]) -> Self {
        Self {
            crs: crs.into(),
            transform,
        }
    }

    pub fn crs(&self) -> &str {
        &self.crs
    }
    pub fn transform(&self) -> &[f64; 6] {
        &self.transform
    }
}

impl Sentinel2RasterBand {
    pub fn new(
        asset_key: impl Into<String>,
        width: usize,
        height: usize,
        samples: Vec<Option<f64>>,
    ) -> Self {
        Self {
            asset_key: asset_key.into(),
            width,
            height,
            samples,
            grid: None,
        }
    }

    /// Constructs a raster window with explicit CRS and affine georeferencing.
    pub fn new_georeferenced(
        asset_key: impl Into<String>,
        width: usize,
        height: usize,
        samples: Vec<Option<f64>>,
        grid: Sentinel2RasterGrid,
    ) -> Self {
        Self {
            asset_key: asset_key.into(),
            width,
            height,
            samples,
            grid: Some(grid),
        }
    }

    pub fn grid(&self) -> Option<&Sentinel2RasterGrid> {
        self.grid.as_ref()
    }

    pub fn asset_key(&self) -> &str {
        &self.asset_key
    }
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn samples(&self) -> &[Option<f64>] {
        &self.samples
    }
}

/// Checks two windows in a shared pixel basis. Different CRS/resolution/rotation
/// is rejected rather than guessing whether their footprints intersect.
fn georeferenced_windows_overlap(
    reference: &Sentinel2RasterGrid,
    reference_width: usize,
    reference_height: usize,
    candidate: &Sentinel2RasterGrid,
    candidate_width: usize,
    candidate_height: usize,
) -> Result<bool, Sentinel2TemporalChangeError> {
    if !same_coordinate_reference_system(reference.crs(), candidate.crs()) {
        return Err(Sentinel2TemporalChangeError::MismatchedGrid);
    }
    let left = reference.transform();
    let right = candidate.transform();
    for index in [0, 1, 3, 4] {
        if (left[index] - right[index]).abs() > 1e-9 {
            return Err(Sentinel2TemporalChangeError::MismatchedGrid);
        }
    }

    let determinant = left[0] * left[4] - left[1] * left[3];
    if !determinant.is_finite() || determinant.abs() <= f64::EPSILON {
        return Err(Sentinel2TemporalChangeError::InvalidGrid);
    }
    let dx = right[2] - left[2];
    let dy = right[5] - left[5];
    let column = (dx * left[4] - left[1] * dy) / determinant;
    let row = (left[0] * dy - dx * left[3]) / determinant;
    if !column.is_finite() || !row.is_finite() {
        return Err(Sentinel2TemporalChangeError::InvalidGrid);
    }
    let rounded_column = column.round();
    let rounded_row = row.round();
    if (column - rounded_column).abs() > 1e-6 || (row - rounded_row).abs() > 1e-6 {
        return Err(Sentinel2TemporalChangeError::MismatchedGrid);
    }

    let candidate_left = rounded_column;
    let candidate_top = rounded_row;
    let candidate_right = candidate_left + candidate_width as f64;
    let candidate_bottom = candidate_top + candidate_height as f64;
    let reference_right = reference_width as f64;
    let reference_bottom = reference_height as f64;

    Ok(candidate_left < reference_right
        && candidate_right > 0.0
        && candidate_top < reference_bottom
        && candidate_bottom > 0.0)
}

/// Converts WGS84 UTM (north or south) coordinates to longitude/latitude.
/// The implementation follows the standard Transverse Mercator inverse series.
fn reproject_coordinate_to_wgs84(
    coordinate: [f64; 2],
    epsg: u32,
) -> Result<[f64; 2], Sentinel2TemporalChangeError> {
    if epsg == 4326 {
        let [longitude, latitude] = coordinate;
        if !longitude.is_finite()
            || !latitude.is_finite()
            || !(-180.0..=180.0).contains(&longitude)
            || !(-90.0..=90.0).contains(&latitude)
        {
            return Err(Sentinel2TemporalChangeError::InvalidGrid);
        }
        return Ok(coordinate);
    }
    let (zone, southern) = if (32601..=32660).contains(&epsg) {
        (epsg - 32600, false)
    } else if (32701..=32760).contains(&epsg) {
        (epsg - 32700, true)
    } else {
        return Err(Sentinel2TemporalChangeError::UnsupportedCrs);
    };
    let [easting, northing] = coordinate;
    if !easting.is_finite()
        || !northing.is_finite()
        || !(100_000.0..=900_000.0).contains(&easting)
        || !(0.0..=10_000_000.0).contains(&northing)
    {
        return Err(Sentinel2TemporalChangeError::InvalidGrid);
    }

    const A: f64 = 6_378_137.0;
    const ECC_SQUARED: f64 = 0.006_694_379_990_141_316_5;
    const K0: f64 = 0.9996;
    let eccentricity_prime_squared = ECC_SQUARED / (1.0 - ECC_SQUARED);
    let x = easting - 500_000.0;
    let y = if southern {
        northing - 10_000_000.0
    } else {
        northing
    };
    let meridional_arc = y / K0;
    let mu = meridional_arc
        / (A * (1.0
            - ECC_SQUARED / 4.0
            - 3.0 * ECC_SQUARED.powi(2) / 64.0
            - 5.0 * ECC_SQUARED.powi(3) / 256.0));
    let e1 = (1.0 - (1.0 - ECC_SQUARED).sqrt()) / (1.0 + (1.0 - ECC_SQUARED).sqrt());
    let phi1 = mu
        + (3.0 * e1 / 2.0 - 27.0 * e1.powi(3) / 32.0) * (2.0 * mu).sin()
        + (21.0 * e1.powi(2) / 16.0 - 55.0 * e1.powi(4) / 32.0) * (4.0 * mu).sin()
        + (151.0 * e1.powi(3) / 96.0) * (6.0 * mu).sin()
        + (1097.0 * e1.powi(4) / 512.0) * (8.0 * mu).sin();
    let sin_phi1 = phi1.sin();
    let cos_phi1 = phi1.cos();
    let tan_phi1 = phi1.tan();
    let n1 = A / (1.0 - ECC_SQUARED * sin_phi1.powi(2)).sqrt();
    let t1 = tan_phi1.powi(2);
    let c1 = eccentricity_prime_squared * cos_phi1.powi(2);
    let r1 = A * (1.0 - ECC_SQUARED) / (1.0 - ECC_SQUARED * sin_phi1.powi(2)).powf(1.5);
    let d = x / (n1 * K0);
    let latitude = phi1
        - (n1 * tan_phi1 / r1)
            * (d.powi(2) / 2.0
                - (5.0 + 3.0 * t1 + 10.0 * c1
                    - 4.0 * c1.powi(2)
                    - 9.0 * eccentricity_prime_squared)
                    * d.powi(4)
                    / 24.0
                + (61.0 + 90.0 * t1 + 298.0 * c1 + 45.0 * t1.powi(2)
                    - 252.0 * eccentricity_prime_squared
                    - 3.0 * c1.powi(2))
                    * d.powi(6)
                    / 720.0);
    let longitude = (d - (1.0 + 2.0 * t1 + c1) * d.powi(3) / 6.0
        + (5.0 - 2.0 * c1 + 28.0 * t1 - 3.0 * c1.powi(2)
            + 8.0 * eccentricity_prime_squared
            + 24.0 * t1.powi(2))
            * d.powi(5)
            / 120.0)
        / cos_phi1;
    let central_meridian = ((zone as f64 - 1.0) * 6.0 - 180.0 + 3.0).to_radians();
    let result = [
        (central_meridian + longitude).to_degrees(),
        latitude.to_degrees(),
    ];
    if result.iter().any(|value| !value.is_finite())
        || !(-180.0..=180.0).contains(&result[0])
        || !(-90.0..=90.0).contains(&result[1])
    {
        return Err(Sentinel2TemporalChangeError::InvalidGrid);
    }
    Ok(result)
}

/// Parses the EPSG forms commonly emitted by STAC and raster libraries.
fn parse_epsg_code(value: &str) -> Option<u32> {
    let value = value.trim();
    let lower = value.to_ascii_lowercase();

    if lower.starts_with("epsg:") {
        return value.get(5..)?.parse().ok();
    }
    if lower.starts_with("urn:ogc:def:crs:epsg:") {
        return value.rsplit(':').next()?.parse().ok();
    }
    for prefix in [
        "http://www.opengis.net/def/crs/epsg/0/",
        "https://www.opengis.net/def/crs/epsg/0/",
    ] {
        if lower.starts_with(prefix) {
            return value.get(prefix.len()..)?.parse().ok();
        }
    }
    None
}

/// Compares EPSG identifiers semantically when both forms are recognized;
/// otherwise it only accepts an exact, case-insensitive textual match.
fn same_coordinate_reference_system(left: &str, right: &str) -> bool {
    match (parse_epsg_code(left), parse_epsg_code(right)) {
        (Some(left), Some(right)) => left == right,
        _ => left.trim().eq_ignore_ascii_case(right.trim()),
    }
}

fn is_valid_spatial_grid(grid: &Sentinel2RasterGrid, width: usize, height: usize) -> bool {
    if grid.crs.trim().is_empty() || grid.transform.iter().any(|value| !value.is_finite()) {
        return false;
    }
    // The 2x2 linear part of the affine transform must be invertible.
    let determinant = grid.transform[0] * grid.transform[4] - grid.transform[1] * grid.transform[3];
    if !determinant.is_finite() || determinant.abs() <= f64::EPSILON {
        return false;
    }

    // Finite coefficients do not guarantee finite coordinates at the far
    // edge of a large raster window (multiplication can still overflow).
    let max_column = width as f64;
    let max_row = height as f64;
    [
        (0.0, 0.0),
        (max_column, 0.0),
        (0.0, max_row),
        (max_column, max_row),
    ]
    .iter()
    .all(|(column, row)| {
        let x = grid.transform[0] * column + grid.transform[1] * row + grid.transform[2];
        let y = grid.transform[3] * column + grid.transform[4] * row + grid.transform[5];
        x.is_finite() && y.is_finite()
    })
}

/// Validates the B04/B08 pixel grids before pairing samples by row-major index.
pub fn calculate_sentinel2_ndvi_from_bands(
    red: &Sentinel2RasterBand,
    nir: &Sentinel2RasterBand,
) -> Result<Sentinel2NdviStatistics, Sentinel2NdviError> {
    if red.asset_key != "B04" || nir.asset_key != "B08" {
        return Err(Sentinel2NdviError::UnexpectedBandIdentity);
    }
    if red.width == 0 || red.height == 0 || nir.width == 0 || nir.height == 0 {
        return Err(Sentinel2NdviError::InvalidRasterWindow);
    }
    let Some(red_count) = red.width.checked_mul(red.height) else {
        return Err(Sentinel2NdviError::InvalidRasterWindow);
    };
    let Some(nir_count) = nir.width.checked_mul(nir.height) else {
        return Err(Sentinel2NdviError::InvalidRasterWindow);
    };
    if red.samples.len() != red_count || nir.samples.len() != nir_count {
        return Err(Sentinel2NdviError::InvalidRasterWindow);
    }
    if red.width != nir.width || red.height != nir.height {
        return Err(Sentinel2NdviError::MismatchedBandDimensions);
    }
    match (&red.grid, &nir.grid) {
        (Some(red_grid), Some(nir_grid)) => {
            if !is_valid_spatial_grid(red_grid, red.width, red.height)
                || !is_valid_spatial_grid(nir_grid, nir.width, nir.height)
            {
                return Err(Sentinel2NdviError::InvalidSpatialGrid);
            }
            let same_transform = red_grid
                .transform
                .iter()
                .zip(nir_grid.transform.iter())
                .all(|(left, right)| (left - right).abs() <= 1e-9);
            if !same_coordinate_reference_system(&red_grid.crs, &nir_grid.crs) || !same_transform {
                return Err(Sentinel2NdviError::MismatchedBandGrid);
            }
        }
        (None, None) => {}
        _ => return Err(Sentinel2NdviError::MismatchedBandGrid),
    }

    calculate_sentinel2_ndvi_from_pairs(
        red.samples.iter().copied().zip(nir.samples.iter().copied()),
    )
}

/// Errors while converting stored raster samples into surface reflectance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sentinel2RasterEncodingError {
    InvalidScaleOrOffset,
    InvalidNoDataValue,
    InvalidReflectance,
}

/// Per-band raster encoding metadata from the source product.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sentinel2RasterEncoding {
    nodata: Option<f64>,
    scale: f64,
    offset: f64,
}

impl Sentinel2RasterEncoding {
    pub fn new(
        nodata: Option<f64>,
        scale: f64,
        offset: f64,
    ) -> Result<Self, Sentinel2RasterEncodingError> {
        if !scale.is_finite() || scale <= 0.0 || !offset.is_finite() {
            return Err(Sentinel2RasterEncodingError::InvalidScaleOrOffset);
        }
        if nodata.is_some_and(|value| value.is_infinite()) {
            return Err(Sentinel2RasterEncodingError::InvalidNoDataValue);
        }
        Ok(Self {
            nodata,
            scale,
            offset,
        })
    }
}

/// Applies the raster band's scale/offset and masks nodata before NDVI.
/// Input and output preserve row-major order; missing and nodata samples stay
/// missing, while invalid or negative reflectance is rejected.
pub fn decode_sentinel2_reflectance_samples(
    raw_samples: &[Option<f64>],
    encoding: &Sentinel2RasterEncoding,
) -> Result<Vec<Option<f64>>, Sentinel2RasterEncodingError> {
    raw_samples
        .iter()
        .map(|sample| {
            let Some(raw) = sample else {
                return Ok(None);
            };
            if encoding.nodata.is_some_and(|nodata| {
                if nodata.is_nan() {
                    raw.is_nan()
                } else {
                    *raw == nodata
                }
            }) {
                return Ok(None);
            }
            let reflectance = raw * encoding.scale + encoding.offset;
            if !reflectance.is_finite() || reflectance < 0.0 {
                return Err(Sentinel2RasterEncodingError::InvalidReflectance);
            }
            Ok(Some(reflectance))
        })
        .collect()
}

/// Summary statistics and quality counts for one aligned raster window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sentinel2NdviStatistics {
    valid_pixels: usize,
    no_data_pixels: usize,
    zero_reflectance_pixels: usize,
    minimum: f64,
    maximum: f64,
    mean: f64,
}

impl Sentinel2NdviStatistics {
    pub fn valid_pixels(&self) -> usize {
        self.valid_pixels
    }
    pub fn no_data_pixels(&self) -> usize {
        self.no_data_pixels
    }
    pub fn zero_reflectance_pixels(&self) -> usize {
        self.zero_reflectance_pixels
    }
    pub fn minimum(&self) -> f64 {
        self.minimum
    }
    pub fn maximum(&self) -> f64 {
        self.maximum
    }
    pub fn mean(&self) -> f64 {
        self.mean
    }

    /// Combines the summary from another independently validated raster window.
    ///
    /// This lets a decoder process one tile at a time, discard its pixel buffer,
    /// and retain only aggregate statistics. Counts are checked before mutation
    /// so an overflow leaves the receiver unchanged.
    pub fn merge(&mut self, other: &Self) -> Result<(), Sentinel2NdviError> {
        let valid_pixels = self
            .valid_pixels
            .checked_add(other.valid_pixels)
            .ok_or(Sentinel2NdviError::StatisticsOverflow)?;
        let no_data_pixels = self
            .no_data_pixels
            .checked_add(other.no_data_pixels)
            .ok_or(Sentinel2NdviError::StatisticsOverflow)?;
        let zero_reflectance_pixels = self
            .zero_reflectance_pixels
            .checked_add(other.zero_reflectance_pixels)
            .ok_or(Sentinel2NdviError::StatisticsOverflow)?;
        let total_valid = valid_pixels as f64;
        if !total_valid.is_finite() || total_valid <= 0.0 {
            return Err(Sentinel2NdviError::StatisticsOverflow);
        }

        let merged_mean =
            self.mean + (other.mean - self.mean) * (other.valid_pixels as f64 / total_valid);
        if !merged_mean.is_finite() {
            return Err(Sentinel2NdviError::StatisticsOverflow);
        }

        self.valid_pixels = valid_pixels;
        self.no_data_pixels = no_data_pixels;
        self.zero_reflectance_pixels = zero_reflectance_pixels;
        self.minimum = self.minimum.min(other.minimum);
        self.maximum = self.maximum.max(other.maximum);
        self.mean = merged_mean;
        Ok(())
    }
}

/// Calculates NDVI = (NIR - red) / (NIR + red) for aligned pixels.
///
/// Missing band samples are counted as no-data. Pixels whose two bands sum to
/// zero are counted separately and excluded. Reflectance values are validated
/// before calculation; scaling both bands by their maximum avoids overflow in
/// the sum while preserving the NDVI ratio.
pub fn calculate_sentinel2_ndvi(
    samples: &[(Option<f64>, Option<f64>)],
) -> Result<Sentinel2NdviStatistics, Sentinel2NdviError> {
    calculate_sentinel2_ndvi_from_pairs(samples.iter().copied())
}

/// Aggregates aligned pixel pairs from successive raster windows.
///
/// Each inner iterator represents one already-aligned B04/B08 window. The
/// function consumes windows incrementally and retains only running summary
/// statistics, allowing callers to process a scene tile-by-tile instead of
/// building a full-scene paired-sample buffer. Window geometry and alignment
/// must be validated by the raster adapter before samples are passed here.
pub fn calculate_sentinel2_ndvi_from_windows<I, W>(
    windows: I,
) -> Result<Sentinel2NdviStatistics, Sentinel2NdviError>
where
    I: IntoIterator<Item = W>,
    W: IntoIterator<Item = (Option<f64>, Option<f64>)>,
{
    calculate_sentinel2_ndvi_from_pairs(windows.into_iter().flat_map(|window| window.into_iter()))
}

/// Accumulates aligned samples from any iterator without materializing a paired
/// pixel buffer. This keeps full-scene processing bounded to the decoded bands
/// and the running statistics.
/// Incremental NDVI statistics collector for raster decoders that emit pixels
/// or windows progressively. It retains counters and aggregate values only.
#[derive(Clone, Debug, PartialEq)]
pub struct Sentinel2NdviAccumulator {
    valid_pixels: usize,
    no_data_pixels: usize,
    zero_reflectance_pixels: usize,
    minimum: f64,
    maximum: f64,
    sum: f64,
}

impl Sentinel2NdviAccumulator {
    pub fn new() -> Self {
        Self {
            valid_pixels: 0,
            no_data_pixels: 0,
            zero_reflectance_pixels: 0,
            minimum: f64::INFINITY,
            maximum: f64::NEG_INFINITY,
            sum: 0.0,
        }
    }

    /// Adds one aligned B04/B08 sample pair without retaining the samples.
    pub fn push(&mut self, red: Option<f64>, nir: Option<f64>) -> Result<(), Sentinel2NdviError> {
        for value in [red, nir].into_iter().flatten() {
            if !value.is_finite() || value < 0.0 {
                return Err(Sentinel2NdviError::InvalidReflectance);
            }
        }

        let (Some(red), Some(nir)) = (red, nir) else {
            self.no_data_pixels = self
                .no_data_pixels
                .checked_add(1)
                .ok_or(Sentinel2NdviError::StatisticsOverflow)?;
            return Ok(());
        };

        let scale = red.max(nir);
        if scale == 0.0 {
            self.zero_reflectance_pixels = self
                .zero_reflectance_pixels
                .checked_add(1)
                .ok_or(Sentinel2NdviError::StatisticsOverflow)?;
            return Ok(());
        }

        let scaled_red = red / scale;
        let scaled_nir = nir / scale;
        let ndvi = (scaled_nir - scaled_red) / (scaled_nir + scaled_red);
        if !ndvi.is_finite() {
            return Err(Sentinel2NdviError::InvalidReflectance);
        }

        let valid_pixels = self
            .valid_pixels
            .checked_add(1)
            .ok_or(Sentinel2NdviError::StatisticsOverflow)?;
        let sum = self.sum + ndvi;
        if !sum.is_finite() {
            return Err(Sentinel2NdviError::StatisticsOverflow);
        }

        self.valid_pixels = valid_pixels;
        self.minimum = self.minimum.min(ndvi);
        self.maximum = self.maximum.max(ndvi);
        self.sum = sum;
        Ok(())
    }

    /// Adds one spatially aligned B04/B08 raster window.
    ///
    /// Geometry and sample lengths are validated before any pixel in the
    /// window is consumed. Windows with no valid pixels are allowed; the
    /// complete scene is checked when `finish` is called.
    pub fn push_window(
        &mut self,
        red: &Sentinel2RasterBand,
        nir: &Sentinel2RasterBand,
    ) -> Result<(), Sentinel2NdviError> {
        if red.asset_key != "B04" || nir.asset_key != "B08" {
            return Err(Sentinel2NdviError::UnexpectedBandIdentity);
        }
        if red.width == 0 || red.height == 0 || nir.width == 0 || nir.height == 0 {
            return Err(Sentinel2NdviError::InvalidRasterWindow);
        }
        let red_count = red
            .width
            .checked_mul(red.height)
            .ok_or(Sentinel2NdviError::InvalidRasterWindow)?;
        let nir_count = nir
            .width
            .checked_mul(nir.height)
            .ok_or(Sentinel2NdviError::InvalidRasterWindow)?;
        if red.samples.len() != red_count || nir.samples.len() != nir_count {
            return Err(Sentinel2NdviError::InvalidRasterWindow);
        }
        if red.width != nir.width || red.height != nir.height {
            return Err(Sentinel2NdviError::MismatchedBandDimensions);
        }
        match (&red.grid, &nir.grid) {
            (Some(red_grid), Some(nir_grid)) => {
                if !is_valid_spatial_grid(red_grid, red.width, red.height)
                    || !is_valid_spatial_grid(nir_grid, nir.width, nir.height)
                {
                    return Err(Sentinel2NdviError::InvalidSpatialGrid);
                }
                let same_transform = red_grid
                    .transform
                    .iter()
                    .zip(nir_grid.transform.iter())
                    .all(|(left, right)| (left - right).abs() <= 1e-9);
                if !same_coordinate_reference_system(&red_grid.crs, &nir_grid.crs)
                    || !same_transform
                {
                    return Err(Sentinel2NdviError::MismatchedBandGrid);
                }
            }
            (None, None) => {}
            _ => return Err(Sentinel2NdviError::MismatchedBandGrid),
        }

        // Commit a window atomically: a malformed sample or counter overflow
        // must not leave half of this window reflected in scene statistics.
        let mut next = self.clone();
        for (red_sample, nir_sample) in red.samples.iter().copied().zip(nir.samples.iter().copied())
        {
            next.push(red_sample, nir_sample)?;
        }
        *self = next;
        Ok(())
    }

    pub fn finish(self) -> Result<Sentinel2NdviStatistics, Sentinel2NdviError> {
        if self.valid_pixels == 0 {
            return Err(Sentinel2NdviError::NoValidPixels);
        }
        Ok(Sentinel2NdviStatistics {
            valid_pixels: self.valid_pixels,
            no_data_pixels: self.no_data_pixels,
            zero_reflectance_pixels: self.zero_reflectance_pixels,
            minimum: self.minimum,
            maximum: self.maximum,
            mean: self.sum / self.valid_pixels as f64,
        })
    }
}

impl Default for Sentinel2NdviAccumulator {
    fn default() -> Self {
        Self::new()
    }
}

fn calculate_sentinel2_ndvi_from_pairs<I>(
    samples: I,
) -> Result<Sentinel2NdviStatistics, Sentinel2NdviError>
where
    I: IntoIterator<Item = (Option<f64>, Option<f64>)>,
{
    let mut accumulator = Sentinel2NdviAccumulator::new();
    for (red, nir) in samples {
        accumulator.push(red, nir)?;
    }
    accumulator.finish()
}

// Tests for Sentinel-2 surface-reflectance NDVI processing.

/// Failures while converting aligned band samples into a provenance-bound product.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sentinel2NdviProductError {
    Calculation(Sentinel2NdviError),
    Product(cultureops_green_tech::SatelliteNdviError),
}

/// Calculates the index summary and binds it to the validated scene and source assets.
pub fn calculate_sentinel2_ndvi_product(
    evidence: &cultureops_green_tech::SatelliteSceneEvidence,
    red_asset_key: &str,
    nir_asset_key: &str,
    samples: &[(Option<f64>, Option<f64>)],
) -> Result<cultureops_green_tech::SatelliteNdviProduct, Sentinel2NdviProductError> {
    let statistics =
        calculate_sentinel2_ndvi(samples).map_err(Sentinel2NdviProductError::Calculation)?;
    build_sentinel2_ndvi_product_from_statistics(
        evidence,
        red_asset_key,
        nir_asset_key,
        &statistics,
    )
}

/// Builds the provenance-bound product from statistics already calculated
/// after the asset pipeline has validated and aligned the decoded raster grids.
pub(crate) fn build_sentinel2_ndvi_product_from_statistics(
    evidence: &cultureops_green_tech::SatelliteSceneEvidence,
    red_asset_key: &str,
    nir_asset_key: &str,
    statistics: &Sentinel2NdviStatistics,
) -> Result<cultureops_green_tech::SatelliteNdviProduct, Sentinel2NdviProductError> {
    cultureops_green_tech::SatelliteNdviProduct::new(
        evidence,
        red_asset_key,
        nir_asset_key,
        statistics.valid_pixels(),
        statistics.no_data_pixels(),
        statistics.zero_reflectance_pixels(),
        statistics.minimum(),
        statistics.maximum(),
        statistics.mean(),
    )
    .map_err(Sentinel2NdviProductError::Product)
}

#[cfg(test)]
mod tests {
    use super::{
        calculate_sentinel2_ndvi, calculate_sentinel2_ndvi_product, Sentinel2NdviError,
        Sentinel2NdviProductError,
    };
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
    };

    #[test]
    fn accumulator_consumes_aligned_raster_windows_and_merges_their_statistics() {
        use super::{Sentinel2NdviAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid};

        let grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let red_first = Sentinel2RasterBand::new_georeferenced(
            "B04",
            2,
            1,
            vec![Some(0.2), None],
            grid.clone(),
        );
        let nir_first = Sentinel2RasterBand::new_georeferenced(
            "B08",
            2,
            1,
            vec![Some(0.6), Some(0.4)],
            grid.clone(),
        );
        let red_second =
            Sentinel2RasterBand::new_georeferenced("B04", 1, 1, vec![Some(0.1)], grid.clone());
        let nir_second = Sentinel2RasterBand::new_georeferenced("B08", 1, 1, vec![Some(0.3)], grid);

        let mut accumulator = Sentinel2NdviAccumulator::new();
        accumulator.push_window(&red_first, &nir_first).unwrap();
        accumulator.push_window(&red_second, &nir_second).unwrap();
        let result = accumulator.finish().unwrap();

        assert_eq!(result.valid_pixels(), 2);
        assert_eq!(result.no_data_pixels(), 1);
        assert!((result.minimum() - 0.5).abs() < 1e-12);
        assert!((result.maximum() - 0.5).abs() < 1e-12);
        assert!((result.mean() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn accumulator_rejects_invalid_sample_without_partially_committing_window() {
        use super::{
            Sentinel2NdviAccumulator, Sentinel2NdviError, Sentinel2RasterBand, Sentinel2RasterGrid,
        };

        let grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let red = Sentinel2RasterBand::new_georeferenced(
            "B04",
            2,
            1,
            vec![Some(0.2), Some(-0.1)],
            grid.clone(),
        );
        let nir =
            Sentinel2RasterBand::new_georeferenced("B08", 2, 1, vec![Some(0.6), Some(0.4)], grid);

        let mut accumulator = Sentinel2NdviAccumulator::new();
        assert_eq!(
            accumulator.push_window(&red, &nir),
            Err(Sentinel2NdviError::InvalidReflectance)
        );
        assert_eq!(accumulator.finish(), Err(Sentinel2NdviError::NoValidPixels));
    }

    #[test]
    fn accumulator_rejects_misaligned_window_before_adding_any_pixels() {
        use super::{
            Sentinel2NdviAccumulator, Sentinel2NdviError, Sentinel2RasterBand, Sentinel2RasterGrid,
        };

        let red = Sentinel2RasterBand::new_georeferenced(
            "B04",
            1,
            1,
            vec![Some(0.2)],
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]),
        );
        let nir = Sentinel2RasterBand::new_georeferenced(
            "B08",
            1,
            1,
            vec![Some(0.6)],
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500010.0, 0.0, -10.0, 4100000.0]),
        );

        let mut accumulator = Sentinel2NdviAccumulator::new();
        assert_eq!(
            accumulator.push_window(&red, &nir),
            Err(Sentinel2NdviError::MismatchedBandGrid)
        );
        assert_eq!(accumulator.finish(), Err(Sentinel2NdviError::NoValidPixels));
    }

    #[test]
    fn streaming_accumulator_accepts_samples_incrementally_and_finishes_once() {
        use super::{Sentinel2NdviAccumulator, Sentinel2NdviError};

        let mut accumulator = Sentinel2NdviAccumulator::new();
        accumulator.push(None, Some(0.4)).unwrap();
        accumulator.push(Some(0.0), Some(0.0)).unwrap();
        accumulator.push(Some(0.2), Some(0.6)).unwrap();

        let statistics = accumulator.finish().unwrap();
        assert_eq!(statistics.valid_pixels(), 1);
        assert_eq!(statistics.no_data_pixels(), 1);
        assert_eq!(statistics.zero_reflectance_pixels(), 1);
        assert!((statistics.mean() - 0.5).abs() < 1e-12);

        let empty = Sentinel2NdviAccumulator::new();
        assert_eq!(empty.finish(), Err(Sentinel2NdviError::NoValidPixels));
    }

    #[test]
    fn streaming_accumulator_rejects_invalid_reflectance_without_counting_it() {
        use super::{Sentinel2NdviAccumulator, Sentinel2NdviError};

        let mut accumulator = Sentinel2NdviAccumulator::new();
        assert_eq!(
            accumulator.push(Some(-0.1), Some(0.4)),
            Err(Sentinel2NdviError::InvalidReflectance)
        );
        accumulator.push(Some(0.2), Some(0.6)).unwrap();
        let statistics = accumulator.finish().unwrap();
        assert_eq!(statistics.valid_pixels(), 1);
    }

    #[test]
    fn calculates_ndvi_across_multiple_windows_without_materializing_full_scene() {
        use super::{calculate_sentinel2_ndvi_from_windows, Sentinel2NdviError};

        let windows = [
            vec![(Some(0.2), Some(0.6)), (Some(0.1), Some(0.3))],
            vec![(None, Some(0.4)), (Some(0.0), Some(0.0))],
        ];
        let stats = calculate_sentinel2_ndvi_from_windows(
            windows.iter().map(|window| window.iter().copied()),
        )
        .unwrap();
        assert_eq!(stats.valid_pixels(), 2);
        assert_eq!(stats.no_data_pixels(), 1);
        assert_eq!(stats.zero_reflectance_pixels(), 1);
        assert!((stats.mean() - 0.5).abs() < 1e-12);

        let empty: Vec<Vec<(Option<f64>, Option<f64>)>> = Vec::new();
        assert_eq!(
            calculate_sentinel2_ndvi_from_windows(
                empty.iter().map(|window| window.iter().copied())
            ),
            Err(Sentinel2NdviError::NoValidPixels)
        );
    }

    #[test]
    fn streaming_ndvi_allows_windows_without_valid_pixels_before_valid_windows() {
        use super::calculate_sentinel2_ndvi_from_windows;

        let windows = [
            vec![(None, Some(0.4)), (Some(0.0), Some(0.0))],
            vec![(Some(0.2), Some(0.6))],
            vec![(None, None)],
        ];
        let stats = calculate_sentinel2_ndvi_from_windows(
            windows.iter().map(|window| window.iter().copied()),
        )
        .unwrap();

        assert_eq!(stats.valid_pixels(), 1);
        assert_eq!(stats.no_data_pixels(), 2);
        assert_eq!(stats.zero_reflectance_pixels(), 1);
        assert!((stats.mean() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn raster_encoding_applies_scale_and_offset_and_masks_nodata_before_ndvi() {
        use super::{decode_sentinel2_reflectance_samples, Sentinel2RasterEncoding};
        let encoding = Sentinel2RasterEncoding::new(Some(0.0), 0.0001, 0.0).unwrap();
        let decoded = decode_sentinel2_reflectance_samples(
            &[Some(2000.0), Some(6000.0), Some(0.0), None],
            &encoding,
        )
        .unwrap();
        assert_eq!(decoded, vec![Some(0.2), Some(0.6), None, None]);
    }

    #[test]
    fn raster_encoding_rejects_infinite_nodata_metadata() {
        use super::{Sentinel2RasterEncoding, Sentinel2RasterEncodingError};
        assert_eq!(
            Sentinel2RasterEncoding::new(Some(f64::INFINITY), 0.0001, 0.0),
            Err(Sentinel2RasterEncodingError::InvalidNoDataValue)
        );
        assert_eq!(
            Sentinel2RasterEncoding::new(Some(f64::NEG_INFINITY), 0.0001, 0.0),
            Err(Sentinel2RasterEncodingError::InvalidNoDataValue)
        );
    }

    #[test]
    fn raster_encoding_rejects_zero_or_negative_scale_factors() {
        use super::{Sentinel2RasterEncoding, Sentinel2RasterEncodingError};
        assert_eq!(
            Sentinel2RasterEncoding::new(None, 0.0, 0.0),
            Err(Sentinel2RasterEncodingError::InvalidScaleOrOffset)
        );
        assert_eq!(
            Sentinel2RasterEncoding::new(None, -0.0001, 0.0),
            Err(Sentinel2RasterEncodingError::InvalidScaleOrOffset)
        );
    }

    #[test]
    fn raster_encoding_masks_nan_nodata_and_applies_nonzero_offset() {
        use super::{decode_sentinel2_reflectance_samples, Sentinel2RasterEncoding};
        let encoding = Sentinel2RasterEncoding::new(Some(f64::NAN), 0.0001, 0.01).unwrap();
        let decoded =
            decode_sentinel2_reflectance_samples(&[Some(f64::NAN), Some(1000.0)], &encoding)
                .unwrap();
        assert_eq!(decoded[0], None);
        assert_eq!(decoded[1], Some(0.11));
    }

    #[test]
    fn raster_encoding_rejects_non_finite_scale_and_negative_reflectance() {
        use super::{
            decode_sentinel2_reflectance_samples, Sentinel2RasterEncoding,
            Sentinel2RasterEncodingError,
        };
        assert_eq!(
            Sentinel2RasterEncoding::new(None, f64::NAN, 0.0),
            Err(Sentinel2RasterEncodingError::InvalidScaleOrOffset)
        );
        let encoding = Sentinel2RasterEncoding::new(None, 0.0001, 0.0).unwrap();
        assert_eq!(
            decode_sentinel2_reflectance_samples(&[Some(-100.0)], &encoding),
            Err(Sentinel2RasterEncodingError::InvalidReflectance)
        );
    }

    #[test]
    fn rejects_geospatial_grids_with_empty_crs_or_non_invertible_transform() {
        use super::{
            calculate_sentinel2_ndvi_from_bands, Sentinel2NdviError, Sentinel2RasterBand,
            Sentinel2RasterGrid,
        };
        let samples = vec![Some(0.2)];
        let empty_crs = Sentinel2RasterBand::new_georeferenced(
            "B04",
            1,
            1,
            samples.clone(),
            Sentinel2RasterGrid::new("  ", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]),
        );
        let valid = Sentinel2RasterBand::new_georeferenced(
            "B08",
            1,
            1,
            vec![Some(0.6)],
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]),
        );
        assert_eq!(
            calculate_sentinel2_ndvi_from_bands(&empty_crs, &valid),
            Err(Sentinel2NdviError::InvalidSpatialGrid)
        );

        let singular = Sentinel2RasterBand::new_georeferenced(
            "B04",
            1,
            1,
            samples,
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 20.0, 500000.0, 5.0, 10.0, 4100000.0]),
        );
        assert_eq!(
            calculate_sentinel2_ndvi_from_bands(&singular, &valid),
            Err(Sentinel2NdviError::InvalidSpatialGrid)
        );
    }

    #[test]
    fn rejects_spatial_grids_whose_window_extent_overflows_coordinates() {
        use super::{
            calculate_sentinel2_ndvi_from_bands, Sentinel2NdviError, Sentinel2RasterBand,
            Sentinel2RasterGrid,
        };
        let red = Sentinel2RasterBand::new_georeferenced(
            "B04",
            2,
            1,
            vec![Some(0.2), Some(0.1)],
            Sentinel2RasterGrid::new("EPSG:32631", [1.0e308, 0.0, 0.0, 0.0, 1.0e-308, 0.0]),
        );
        let nir = Sentinel2RasterBand::new_georeferenced(
            "B08",
            2,
            1,
            vec![Some(0.6), Some(0.3)],
            Sentinel2RasterGrid::new("EPSG:32631", [1.0e308, 0.0, 0.0, 0.0, 1.0e-308, 0.0]),
        );

        assert_eq!(
            calculate_sentinel2_ndvi_from_bands(&red, &nir),
            Err(Sentinel2NdviError::InvalidSpatialGrid)
        );
    }

    #[test]
    fn raster_band_windows_reject_same_size_bands_with_different_spatial_grids() {
        use super::{
            calculate_sentinel2_ndvi_from_bands, Sentinel2NdviError, Sentinel2RasterBand,
            Sentinel2RasterGrid,
        };
        let red_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let shifted_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500010.0, 0.0, -10.0, 4100000.0]);
        let red = Sentinel2RasterBand::new_georeferenced(
            "B04",
            2,
            1,
            vec![Some(0.2), Some(0.1)],
            red_grid,
        );
        let nir = Sentinel2RasterBand::new_georeferenced(
            "B08",
            2,
            1,
            vec![Some(0.6), Some(0.3)],
            shifted_grid,
        );
        assert_eq!(
            calculate_sentinel2_ndvi_from_bands(&red, &nir),
            Err(Sentinel2NdviError::MismatchedBandGrid)
        );
    }

    #[test]
    fn raster_band_windows_accept_equivalent_epsg_crs_identifiers() {
        use super::{
            calculate_sentinel2_ndvi_from_bands, Sentinel2RasterBand, Sentinel2RasterGrid,
        };
        let transform = [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0];
        let red = Sentinel2RasterBand::new_georeferenced(
            "B04",
            1,
            1,
            vec![Some(0.2)],
            Sentinel2RasterGrid::new("EPSG:32631", transform),
        );
        let nir = Sentinel2RasterBand::new_georeferenced(
            "B08",
            1,
            1,
            vec![Some(0.6)],
            Sentinel2RasterGrid::new("https://www.opengis.net/def/crs/EPSG/0/32631", transform),
        );
        let result = calculate_sentinel2_ndvi_from_bands(&red, &nir).unwrap();
        assert_eq!(result.valid_pixels(), 1);
        assert!((result.mean() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn raster_band_windows_reject_different_coordinate_reference_systems() {
        use super::{
            calculate_sentinel2_ndvi_from_bands, Sentinel2NdviError, Sentinel2RasterBand,
            Sentinel2RasterGrid,
        };
        let transform = [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0];
        let red = Sentinel2RasterBand::new_georeferenced(
            "B04",
            1,
            1,
            vec![Some(0.2)],
            Sentinel2RasterGrid::new("EPSG:32631", transform),
        );
        let nir = Sentinel2RasterBand::new_georeferenced(
            "B08",
            1,
            1,
            vec![Some(0.6)],
            Sentinel2RasterGrid::new("EPSG:4326", transform),
        );
        assert_eq!(
            calculate_sentinel2_ndvi_from_bands(&red, &nir),
            Err(Sentinel2NdviError::MismatchedBandGrid)
        );
    }

    #[test]
    fn raster_band_windows_require_matching_dimensions_and_pixel_counts() {
        use super::{calculate_sentinel2_ndvi_from_bands, Sentinel2NdviError, Sentinel2RasterBand};

        let red = Sentinel2RasterBand::new("B04", 2, 1, vec![Some(0.2), Some(0.1)]);
        let nir = Sentinel2RasterBand::new("B08", 2, 1, vec![Some(0.6), Some(0.3)]);
        let result = calculate_sentinel2_ndvi_from_bands(&red, &nir).unwrap();
        assert_eq!(result.valid_pixels(), 2);
        assert!((result.mean() - 0.5).abs() < 1e-12);

        let wrong_width = Sentinel2RasterBand::new("B08", 1, 2, vec![Some(0.6), Some(0.3)]);
        assert_eq!(
            calculate_sentinel2_ndvi_from_bands(&red, &wrong_width),
            Err(Sentinel2NdviError::MismatchedBandDimensions)
        );

        let wrong_count = Sentinel2RasterBand::new("B08", 2, 1, vec![Some(0.6)]);
        assert_eq!(
            calculate_sentinel2_ndvi_from_bands(&red, &wrong_count),
            Err(Sentinel2NdviError::InvalidRasterWindow)
        );
    }

    #[test]
    fn raster_band_windows_reject_wrong_band_identity_and_empty_dimensions() {
        use super::{calculate_sentinel2_ndvi_from_bands, Sentinel2NdviError, Sentinel2RasterBand};

        let red = Sentinel2RasterBand::new("B08", 2, 1, vec![Some(0.2), Some(0.1)]);
        let nir = Sentinel2RasterBand::new("B04", 2, 1, vec![Some(0.6), Some(0.3)]);
        assert_eq!(
            calculate_sentinel2_ndvi_from_bands(&red, &nir),
            Err(Sentinel2NdviError::UnexpectedBandIdentity)
        );

        let empty = Sentinel2RasterBand::new("B04", 0, 1, vec![]);
        let valid_nir = Sentinel2RasterBand::new("B08", 0, 1, vec![]);
        assert_eq!(
            calculate_sentinel2_ndvi_from_bands(&empty, &valid_nir),
            Err(Sentinel2NdviError::InvalidRasterWindow)
        );
    }

    #[test]
    fn merges_independent_window_statistics_without_replaying_pixels() {
        use super::{calculate_sentinel2_ndvi, Sentinel2NdviError};

        let mut first =
            calculate_sentinel2_ndvi(&[(Some(0.2), Some(0.6)), (None, Some(0.4))]).unwrap();
        let second =
            calculate_sentinel2_ndvi(&[(Some(0.1), Some(0.3)), (Some(0.0), Some(0.0))]).unwrap();

        first.merge(&second).unwrap();

        assert_eq!(first.valid_pixels(), 2);
        assert_eq!(first.no_data_pixels(), 1);
        assert_eq!(first.zero_reflectance_pixels(), 1);
        assert!((first.minimum() - 0.5).abs() < 1e-12);
        assert!((first.maximum() - 0.5).abs() < 1e-12);
        assert!((first.mean() - 0.5).abs() < 1e-12);

        let mut invalid = calculate_sentinel2_ndvi(&[(Some(0.2), Some(0.6))]).unwrap();
        let invalid_counts = super::Sentinel2NdviStatistics {
            valid_pixels: usize::MAX,
            no_data_pixels: 0,
            zero_reflectance_pixels: 0,
            minimum: 0.0,
            maximum: 0.0,
            mean: 0.0,
        };
        assert_eq!(
            invalid.merge(&invalid_counts),
            Err(Sentinel2NdviError::StatisticsOverflow)
        );
    }

    #[test]
    fn calculates_ndvi_statistics_from_a_stream_of_aligned_band_samples() {
        use super::{calculate_sentinel2_ndvi_from_pairs, Sentinel2NdviError};

        let samples = [
            (Some(0.2), Some(0.6)),
            (None, Some(0.4)),
            (Some(0.0), Some(0.0)),
            (Some(0.1), None),
        ];

        let result = calculate_sentinel2_ndvi_from_pairs(samples).unwrap();

        assert_eq!(result.valid_pixels(), 1);
        assert_eq!(result.no_data_pixels(), 2);
        assert_eq!(result.zero_reflectance_pixels(), 1);
        assert!((result.mean() - 0.5).abs() < 1e-12);
        assert_eq!(
            calculate_sentinel2_ndvi_from_pairs([(Some(-0.1), Some(0.4))].into_iter()),
            Err(Sentinel2NdviError::InvalidReflectance)
        );
    }

    #[test]
    fn calculates_ndvi_statistics_from_aligned_red_and_nir_samples() {
        let samples = [
            (Some(0.2), Some(0.6)),
            (Some(0.1), Some(0.3)),
            (Some(0.2), Some(0.2)),
        ];

        let result = calculate_sentinel2_ndvi(&samples).unwrap();

        assert_eq!(result.valid_pixels(), 3);
        assert_eq!(result.no_data_pixels(), 0);
        assert_eq!(result.zero_reflectance_pixels(), 0);
        assert!((result.minimum() - 0.0).abs() < 1e-12);
        assert!((result.maximum() - 0.5).abs() < 1e-12);
        assert!((result.mean() - (1.0 / 3.0)).abs() < 1e-12);
    }

    #[test]
    fn excludes_missing_and_zero_sum_pixels_without_fabricating_ndvi() {
        let samples = [
            (Some(0.2), Some(0.6)),
            (None, Some(0.4)),
            (Some(0.0), Some(0.0)),
            (Some(0.1), None),
        ];

        let result = calculate_sentinel2_ndvi(&samples).unwrap();

        assert_eq!(result.valid_pixels(), 1);
        assert_eq!(result.no_data_pixels(), 2);
        assert_eq!(result.zero_reflectance_pixels(), 1);
        assert!((result.mean() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn rejects_negative_or_non_finite_reflectance() {
        for invalid in [-0.01, f64::NAN, f64::INFINITY] {
            let samples = [(Some(invalid), Some(0.4))];
            assert_eq!(
                calculate_sentinel2_ndvi(&samples),
                Err(Sentinel2NdviError::InvalidReflectance)
            );
        }
    }

    #[test]
    fn rejects_an_image_window_without_any_valid_ndvi_pixel() {
        let samples = [(None, Some(0.4)), (Some(0.0), Some(0.0))];
        assert_eq!(
            calculate_sentinel2_ndvi(&samples),
            Err(Sentinel2NdviError::NoValidPixels)
        );
    }

    #[test]
    fn calculation_builds_a_provenance_bound_domain_product() {
        let scene = SatelliteScene::new(
            "ndvi-integration-scene",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(2.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/ndvi-integration-scene",
        )
        .unwrap();
        let evidence = SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let samples = [(Some(0.2), Some(0.6)), (Some(0.1), Some(0.3))];

        let product = calculate_sentinel2_ndvi_product(&evidence, "B04", "B08", &samples).unwrap();

        assert_eq!(product.scene_id(), "ndvi-integration-scene");
        assert_eq!(product.red_asset_key(), "B04");
        assert_eq!(product.nir_asset_key(), "B08");
        assert_eq!(product.valid_pixels(), 2);
        assert!((product.mean() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn product_calculation_reports_unknown_source_band_asset() {
        let scene = SatelliteScene::new(
            "ndvi-missing-band-scene",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            None,
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/ndvi-missing-band-scene",
        )
        .unwrap();
        let evidence = SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new("B04", None, vec![]).unwrap(),
                SatelliteAssetDescriptor::new("B08", None, vec![]).unwrap(),
            ],
        )
        .unwrap();
        let samples = [(Some(0.2), Some(0.6))];

        assert_eq!(
            calculate_sentinel2_ndvi_product(&evidence, "B04", "B11", &samples),
            Err(Sentinel2NdviProductError::Product(
                cultureops_green_tech::SatelliteNdviError::UnknownBandAsset
            ))
        );
    }
    #[test]
    fn temporal_raster_comparison_classifies_pixel_changes_on_identical_grids() {
        use super::{compare_sentinel2_ndvi_rasters, Sentinel2NdviRaster, Sentinel2RasterGrid};
        let grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let earlier = Sentinel2NdviRaster::new(
            1_700_000_000,
            3,
            1,
            vec![Some(0.2), Some(0.5), None],
            grid.clone(),
        )
        .unwrap();
        let later = Sentinel2NdviRaster::new(
            1_800_000_000,
            3,
            1,
            vec![Some(0.4), Some(0.48), Some(0.7)],
            grid,
        )
        .unwrap();
        let change = compare_sentinel2_ndvi_rasters(&earlier, &later, 0.05).unwrap();
        assert_eq!(change.width(), 3);
        assert_eq!(change.height(), 1);
        assert_eq!(change.grid().crs(), "EPSG:32631");
        assert_eq!(
            change.grid().transform(),
            &[10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]
        );
        assert_eq!(change.improved_pixels(), 1);
        assert_eq!(change.degraded_pixels(), 0);
        assert_eq!(change.stable_pixels(), 1);
        assert_eq!(change.no_data_pixels(), 1);
        assert_eq!(change.deltas()[0], Some(0.2));
        assert!((change.deltas()[1].unwrap() + 0.02).abs() < 1e-12);
        assert_eq!(change.deltas()[2], None);
    }

    #[test]
    fn temporal_raster_change_map_exports_source_crs_geojson_footprint_and_metrics() {
        use super::{compare_sentinel2_ndvi_rasters, Sentinel2NdviRaster, Sentinel2RasterGrid};
        let grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let earlier =
            Sentinel2NdviRaster::new(1_700_000_000, 2, 2, vec![Some(0.2); 4], grid.clone())
                .unwrap();
        let later =
            Sentinel2NdviRaster::new(1_800_000_000, 2, 2, vec![Some(0.5); 4], grid).unwrap();
        let change = compare_sentinel2_ndvi_rasters(&earlier, &later, 0.05).unwrap();

        let feature = change.to_source_crs_feature_collection();
        assert_eq!(feature["type"], "FeatureCollection");
        assert_eq!(feature["source_crs"], "EPSG:32631");
        assert_eq!(feature["coordinate_convention"], "source_crs_not_wgs84");
        assert_eq!(feature["features"][0]["geometry"]["type"], "Polygon");
        assert_eq!(
            feature["features"][0]["geometry"]["coordinates"][0][0],
            serde_json::json!([500000.0, 4100000.0])
        );
        assert_eq!(
            feature["features"][0]["geometry"]["coordinates"][0][2],
            serde_json::json!([500020.0, 4099980.0])
        );
        assert_eq!(feature["features"][0]["properties"]["improved_pixels"], 4);
        assert_eq!(feature["features"][0]["properties"]["no_data_pixels"], 0);
        assert_eq!(
            feature["features"][0]["properties"]["earlier_acquired_at"],
            1_700_000_000
        );
        assert_eq!(
            feature["features"][0]["properties"]["later_acquired_at"],
            1_800_000_000
        );
    }

    #[test]
    fn temporal_raster_comparison_rejects_shifted_grids_and_invalid_thresholds() {
        use super::{
            compare_sentinel2_ndvi_rasters, Sentinel2NdviRaster, Sentinel2RasterGrid,
            Sentinel2TemporalChangeError,
        };
        let first =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let shifted =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500010.0, 0.0, -10.0, 4100000.0]);
        let earlier =
            Sentinel2NdviRaster::new(1_700_000_000, 1, 1, vec![Some(0.2)], first).unwrap();
        let later =
            Sentinel2NdviRaster::new(1_800_000_000, 1, 1, vec![Some(0.3)], shifted).unwrap();
        assert_eq!(
            compare_sentinel2_ndvi_rasters(&earlier, &later, 0.01),
            Err(Sentinel2TemporalChangeError::MismatchedGrid)
        );
        assert_eq!(
            compare_sentinel2_ndvi_rasters(&earlier, &earlier, f64::NAN),
            Err(Sentinel2TemporalChangeError::InvalidThreshold)
        );
    }

    #[test]
    fn temporal_raster_comparison_rejects_threshold_above_possible_ndvi_delta() {
        use super::{
            compare_sentinel2_ndvi_rasters, Sentinel2NdviRaster, Sentinel2RasterGrid,
            Sentinel2TemporalChangeError,
        };
        let grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let raster = Sentinel2NdviRaster::new(1_700_000_000, 1, 1, vec![Some(0.4)], grid).unwrap();
        assert_eq!(
            compare_sentinel2_ndvi_rasters(&raster, &raster, 2.01),
            Err(Sentinel2TemporalChangeError::InvalidThreshold)
        );
    }

    #[test]
    fn temporal_raster_comparison_rejects_non_chronological_acquisitions() {
        use super::{
            compare_sentinel2_ndvi_rasters, Sentinel2NdviRaster, Sentinel2RasterGrid,
            Sentinel2TemporalChangeError,
        };
        let grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let newer =
            Sentinel2NdviRaster::new(1_800_000_000, 1, 1, vec![Some(0.4)], grid.clone()).unwrap();
        let older = Sentinel2NdviRaster::new(1_700_000_000, 1, 1, vec![Some(0.3)], grid).unwrap();
        assert_eq!(
            compare_sentinel2_ndvi_rasters(&newer, &older, 0.01),
            Err(Sentinel2TemporalChangeError::NonChronologicalAcquisitions)
        );
    }

    #[test]
    fn streaming_ndvi_change_accumulator_classifies_windows_without_retaining_pixels() {
        use super::{Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid};
        let grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let earlier = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            3,
            1,
            vec![Some(0.2), Some(0.5), None],
            grid.clone(),
        );
        let later = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            3,
            1,
            vec![Some(0.4), Some(0.48), Some(0.7)],
            grid,
        );
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.05).unwrap();
        accumulator.push_window(&earlier, &later).unwrap();
        let summary = accumulator.finish().unwrap();
        assert_eq!(summary.improved_pixels(), 1);
        assert_eq!(summary.degraded_pixels(), 0);
        assert_eq!(summary.stable_pixels(), 1);
        assert_eq!(summary.no_data_pixels(), 1);
        assert_eq!(summary.total_pixels(), 3);
    }

    #[test]
    fn streaming_ndvi_change_accumulator_rejects_misaligned_windows_atomically() {
        use super::{
            Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid,
            Sentinel2TemporalChangeError,
        };
        let first =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let shifted =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500010.0, 0.0, -10.0, 4100000.0]);
        let earlier = Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.2)], first);
        let later = Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.3)], shifted);
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        assert_eq!(
            accumulator.push_window(&earlier, &later),
            Err(Sentinel2TemporalChangeError::MismatchedGrid)
        );
        assert_eq!(accumulator.finish().unwrap().total_pixels(), 0);
    }

    #[test]
    fn streaming_ndvi_change_accumulator_rejects_invalid_samples_and_dimensions() {
        use super::{
            Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid,
            Sentinel2TemporalChangeError,
        };
        let grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let invalid =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(1.2)], grid.clone());
        let valid =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], grid.clone());
        let wrong_size =
            Sentinel2RasterBand::new_georeferenced("NDVI", 2, 1, vec![Some(0.4), Some(0.5)], grid);
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        assert_eq!(
            accumulator.push_window(&invalid, &valid),
            Err(Sentinel2TemporalChangeError::InvalidNdviSample)
        );
        assert_eq!(
            accumulator.push_window(&valid, &wrong_size),
            Err(Sentinel2TemporalChangeError::MismatchedDimensions)
        );
        assert_eq!(accumulator.finish().unwrap().total_pixels(), 0);
    }

    #[test]
    fn streaming_ndvi_change_summary_preserves_georeferenced_tile_statistics() {
        use super::{Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid};
        let first_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let second_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500020.0, 0.0, -10.0, 4100000.0]);
        let first_before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            2,
            1,
            vec![Some(0.2), Some(0.5)],
            first_grid.clone(),
        );
        let first_after = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            2,
            1,
            vec![Some(0.4), Some(0.48)],
            first_grid,
        );
        let second_before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            1,
            1,
            vec![Some(0.3)],
            second_grid.clone(),
        );
        let second_after =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.6)], second_grid);
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.05).unwrap();
        accumulator
            .push_window(&first_before, &first_after)
            .unwrap();
        accumulator
            .push_window(&second_before, &second_after)
            .unwrap();
        let summary = accumulator.finish().unwrap();
        assert_eq!(summary.tiles().len(), 2);
        assert_eq!(summary.tiles()[0].grid().transform()[2], 500000.0);
        assert_eq!(summary.tiles()[1].grid().transform()[2], 500020.0);
        assert_eq!(summary.tiles()[0].improved_pixels(), 1);
        assert_eq!(summary.tiles()[0].degraded_pixels(), 0);
        assert_eq!(summary.tiles()[1].improved_pixels(), 1);
        assert_eq!(summary.total_pixels(), 3);
    }

    #[test]
    fn streaming_ndvi_change_accumulator_rejects_partial_tile_overlaps_atomically() {
        use super::{
            Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid,
            Sentinel2TemporalChangeError,
        };
        let first_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let overlapping_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500010.0, 0.0, -10.0, 4100000.0]);
        let first_before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            2,
            1,
            vec![Some(0.2), Some(0.3)],
            first_grid.clone(),
        );
        let first_after = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            2,
            1,
            vec![Some(0.4), Some(0.5)],
            first_grid,
        );
        let overlap_before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            1,
            1,
            vec![Some(0.2)],
            overlapping_grid.clone(),
        );
        let overlap_after =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], overlapping_grid);

        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        accumulator
            .push_window(&first_before, &first_after)
            .unwrap();
        assert_eq!(
            accumulator.push_window(&overlap_before, &overlap_after),
            Err(Sentinel2TemporalChangeError::OverlappingTiles)
        );
        let summary = accumulator.finish().unwrap();
        assert_eq!(summary.total_pixels(), 2);
        assert_eq!(summary.tiles().len(), 1);
    }

    #[test]
    fn streaming_ndvi_change_accumulator_rejects_duplicate_georeferenced_windows() {
        use super::{
            Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid,
            Sentinel2TemporalChangeError,
        };
        let grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let before =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.2)], grid.clone());
        let after = Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], grid);
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        accumulator.push_window(&before, &after).unwrap();
        assert_eq!(
            accumulator.push_window(&before, &after),
            Err(Sentinel2TemporalChangeError::DuplicateTile)
        );
        let summary = accumulator.finish().unwrap();
        assert_eq!(summary.total_pixels(), 1);
        assert_eq!(summary.tiles().len(), 1);
    }

    #[test]
    fn change_summary_exposes_tile_footprints_in_source_crs_with_affine_corners() {
        use super::{Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid};
        let grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 2.0, 500000.0, 1.0, -10.0, 4100000.0]);
        let before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            2,
            1,
            vec![Some(0.2), Some(0.3)],
            grid.clone(),
        );
        let after =
            Sentinel2RasterBand::new_georeferenced("NDVI", 2, 1, vec![Some(0.4), Some(0.5)], grid);
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        accumulator.push_window(&before, &after).unwrap();
        let summary = accumulator.finish().unwrap();
        let footprint = &summary.tile_footprints()[0];
        assert_eq!(footprint.crs(), "EPSG:32631");
        assert_eq!(
            footprint.corners(),
            &[
                [500000.0, 4100000.0],
                [500020.0, 4100002.0],
                [500022.0, 4099992.0],
                [500002.0, 4099990.0],
            ]
        );
        assert_eq!(footprint.improved_pixels(), 2);
    }

    #[test]
    fn streaming_change_summary_rejects_incomplete_scene_coverage() {
        use super::{
            Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid,
            Sentinel2TemporalChangeError,
        };
        let tile_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let scene_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            1,
            1,
            vec![Some(0.2)],
            tile_grid.clone(),
        );
        let after =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], tile_grid);
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        accumulator.push_window(&before, &after).unwrap();
        assert_eq!(
            accumulator.finish_with_scene_coverage(2, 1, &scene_grid),
            Err(Sentinel2TemporalChangeError::IncompleteCoverage)
        );
    }

    #[test]
    fn streaming_change_summary_accepts_exact_full_scene_coverage() {
        use super::{Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid};
        let scene_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let left_grid = scene_grid.clone();
        let right_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500010.0, 0.0, -10.0, 4100000.0]);
        let left_before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            1,
            1,
            vec![Some(0.2)],
            left_grid.clone(),
        );
        let left_after =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], left_grid);
        let right_before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            1,
            1,
            vec![Some(0.3)],
            right_grid.clone(),
        );
        let right_after =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.5)], right_grid);
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        accumulator.push_window(&left_before, &left_after).unwrap();
        accumulator
            .push_window(&right_before, &right_after)
            .unwrap();
        let summary = accumulator
            .finish_with_scene_coverage(2, 1, &scene_grid)
            .unwrap();
        assert_eq!(summary.total_pixels(), 2);
        assert_eq!(summary.tiles().len(), 2);
    }

    #[test]
    fn change_summary_detects_shared_edges_between_neighboring_tiles() {
        use super::{Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid};
        let left_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let right_grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500010.0, 0.0, -10.0, 4100000.0]);
        let left_before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            1,
            1,
            vec![Some(0.2)],
            left_grid.clone(),
        );
        let left_after =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], left_grid);
        let right_before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            1,
            1,
            vec![Some(0.3)],
            right_grid.clone(),
        );
        let right_after =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.5)], right_grid);
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        accumulator.push_window(&left_before, &left_after).unwrap();
        accumulator
            .push_window(&right_before, &right_after)
            .unwrap();

        let adjacencies = accumulator.finish().unwrap().tile_adjacencies();
        assert_eq!(adjacencies.len(), 1);
        assert_eq!(adjacencies[0].first_tile_index(), 0);
        assert_eq!(adjacencies[0].second_tile_index(), 1);
        assert!((adjacencies[0].shared_edge_length() - 10.0).abs() < 1e-9);
    }

    #[test]
    fn change_summary_reprojects_utm_tiles_to_wgs84_feature_collection() {
        use super::{Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid};
        let grid = Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, 10.0, 0.0]);
        let before =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.2)], grid.clone());
        let after = Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], grid);
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        accumulator.push_window(&before, &after).unwrap();
        let summary = accumulator.finish().unwrap();

        let layer = summary.to_wgs84_feature_collection().unwrap();
        assert_eq!(layer["type"], "FeatureCollection");
        assert_eq!(layer["coordinate_reference_system"], "EPSG:4326");
        let bbox = layer["bbox"].as_array().unwrap();
        let feature_bbox = layer["features"][0]["bbox"].as_array().unwrap();
        assert_eq!(bbox, feature_bbox);
        assert_eq!(bbox.len(), 4);
        assert!((bbox[0].as_f64().unwrap() - 3.0).abs() < 1e-8);
        assert!(bbox[2].as_f64().unwrap() > bbox[0].as_f64().unwrap());
        assert!(bbox[3].as_f64().unwrap() > bbox[1].as_f64().unwrap());
        let ring = layer["features"][0]["geometry"]["coordinates"][0]
            .as_array()
            .unwrap();
        let first = ring[0].as_array().unwrap();
        assert!((first[0].as_f64().unwrap() - 3.0).abs() < 1e-8);
        assert!(first[1].as_f64().unwrap().abs() < 1e-8);
        assert_eq!(ring.first(), ring.last());
        let centroid = layer["features"][0]["properties"]["centroid"]
            .as_array()
            .unwrap();
        assert_eq!(centroid.len(), 2);
        assert!((centroid[0].as_f64().unwrap() - 3.0000449).abs() < 1e-7);
        assert!(centroid[1].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn wgs84_export_rejects_unknown_projection_instead_of_relabelling_coordinates() {
        use super::{
            Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid,
            Sentinel2TemporalChangeError,
        };
        let grid = Sentinel2RasterGrid::new("LOCAL:GRID", [1.0, 0.0, 10.0, 0.0, -1.0, 20.0]);
        let before =
            Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.2)], grid.clone());
        let after = Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.4)], grid);
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        accumulator.push_window(&before, &after).unwrap();
        assert_eq!(
            accumulator.finish().unwrap().to_wgs84_feature_collection(),
            Err(Sentinel2TemporalChangeError::UnsupportedCrs)
        );
    }

    #[test]
    fn change_summary_exports_source_crs_feature_collection_with_provenance() {
        use super::{Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid};
        let grid =
            Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, 500000.0, 0.0, -10.0, 4100000.0]);
        let before = Sentinel2RasterBand::new_georeferenced(
            "NDVI",
            2,
            1,
            vec![Some(0.2), None],
            grid.clone(),
        );
        let after =
            Sentinel2RasterBand::new_georeferenced("NDVI", 2, 1, vec![Some(0.5), Some(0.3)], grid);
        let mut accumulator =
            Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.05).unwrap();
        accumulator.push_window(&before, &after).unwrap();
        let summary = accumulator.finish().unwrap();

        let layer = summary.to_source_crs_feature_collection();
        assert_eq!(layer["type"], "FeatureCollection");
        assert_eq!(layer["source_crs"], "EPSG:32631");
        assert_eq!(layer["features"][0]["type"], "Feature");
        assert_eq!(
            layer["features"][0]["properties"]["earlier_acquired_at"],
            1_700_000_000
        );
        assert_eq!(
            layer["features"][0]["properties"]["later_acquired_at"],
            1_800_000_000
        );
        assert_eq!(layer["features"][0]["properties"]["improved_pixels"], 1);
        assert_eq!(layer["features"][0]["properties"]["no_data_pixels"], 1);
        assert_eq!(
            layer["features"][0]["geometry"]["coordinates"][0][0],
            serde_json::json!([500000.0, 4100000.0])
        );
        assert_eq!(
            layer["features"][0]["geometry"]["coordinates"][0][4],
            serde_json::json!([500000.0, 4100000.0])
        );
    }
}

/// Exports a persisted NDVI change record as WGS84 GeoJSON without loading raster pixels.
pub fn export_satellite_ndvi_change_record_wgs84(
    record: &cultureops_green_tech::SatelliteNdviChangeRecord,
) -> Result<serde_json::Value, Sentinel2TemporalChangeError> {
    let epsg = parse_epsg_code(record.crs()).ok_or(Sentinel2TemporalChangeError::UnsupportedCrs)?;
    let transform = record.affine_transform();
    let coordinate = |column: f64, row: f64| {
        [
            transform[0] * column + transform[1] * row + transform[2],
            transform[3] * column + transform[4] * row + transform[5],
        ]
    };
    let width = record.width() as f64;
    let height = record.height() as f64;
    let source_corners = [
        coordinate(0.0, 0.0),
        coordinate(width, 0.0),
        coordinate(width, height),
        coordinate(0.0, height),
    ];
    let mut ring = Vec::with_capacity(5);
    for corner in source_corners {
        ring.push(reproject_coordinate_to_wgs84(corner, epsg)?);
    }
    ring.push(ring[0]);
    let mut bbox = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for [longitude, latitude] in ring.iter().take(4) {
        bbox[0] = bbox[0].min(*longitude);
        bbox[1] = bbox[1].min(*latitude);
        bbox[2] = bbox[2].max(*longitude);
        bbox[3] = bbox[3].max(*latitude);
    }
    Ok(serde_json::json!({
        "type": "FeatureCollection",
        "coordinate_reference_system": "EPSG:4326",
        "bbox": bbox,
        "features": [{
            "type": "Feature",
            "bbox": bbox,
            "geometry": { "type": "Polygon", "coordinates": [ring] },
            "properties": {
                "earlier_scene_id": record.earlier_scene_id(),
                "earlier_acquired_at": record.earlier_acquired_at(),
                "later_scene_id": record.later_scene_id(),
                "later_acquired_at": record.later_acquired_at(),
                "source_crs": record.crs(),
                "width": record.width(),
                "height": record.height(),
                "stable_threshold": record.stable_threshold(),
                "algorithm_version": record.algorithm_version(),
                "improved_pixels": record.improved_pixels(),
                "degraded_pixels": record.degraded_pixels(),
                "stable_pixels": record.stable_pixels(),
                "no_data_pixels": record.no_data_pixels(),
                "total_pixels": record.total_pixels()
            }
        }]
    }))
}

#[cfg(test)]
mod persisted_change_record_export_tests {
    use super::{export_satellite_ndvi_change_record_wgs84, Sentinel2TemporalChangeError};
    use cultureops_green_tech::SatelliteNdviChangeRecord;

    fn record(crs: &str) -> SatelliteNdviChangeRecord {
        SatelliteNdviChangeRecord::new(
            "scene-before",
            1_700_000_000,
            "scene-after",
            1_800_000_000,
            crs,
            2,
            1,
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
            0.05,
            1,
            1,
            0,
            0,
        )
        .unwrap()
    }

    #[test]
    fn persisted_change_record_exports_affine_footprint_and_metrics_as_wgs84_geojson() {
        let collection = export_satellite_ndvi_change_record_wgs84(&record("EPSG:32631")).unwrap();

        assert_eq!(collection["type"], "FeatureCollection");
        assert_eq!(collection["coordinate_reference_system"], "EPSG:4326");
        assert_eq!(collection["features"][0]["geometry"]["type"], "Polygon");
        assert_eq!(
            collection["features"][0]["properties"]["algorithm_version"],
            "ndvi-change-v1"
        );
        assert_eq!(
            collection["features"][0]["geometry"]["coordinates"][0]
                .as_array()
                .unwrap()
                .len(),
            5
        );
        assert_eq!(
            collection["features"][0]["properties"]["earlier_scene_id"],
            "scene-before"
        );
        assert_eq!(
            collection["features"][0]["properties"]["improved_pixels"],
            1
        );
        assert_eq!(
            collection["features"][0]["properties"]["degraded_pixels"],
            1
        );
        assert!(collection["bbox"].is_array());
    }

    #[test]
    fn persisted_change_record_export_rejects_unsupported_projection() {
        assert_eq!(
            export_satellite_ndvi_change_record_wgs84(&record("EPSG:999999")),
            Err(Sentinel2TemporalChangeError::UnsupportedCrs)
        );
    }
}
