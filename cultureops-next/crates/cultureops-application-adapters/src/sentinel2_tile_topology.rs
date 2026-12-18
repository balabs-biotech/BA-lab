use crate::sentinel2_ndvi::{Sentinel2NdviChangeSummary, Sentinel2NdviChangeTileSummary};

/// Connected groups of tile indices in a temporal NDVI change summary.
pub trait Sentinel2NdviTileTopology {
    /// Returns deterministic connected components; isolated tiles are singleton components.
    fn tile_connected_components(&self) -> Vec<Vec<usize>>;

    /// Returns aggregate pixel statistics for each connected component.
    fn tile_component_summaries(&self) -> Vec<Sentinel2NdviTileComponentSummary>;

    /// Returns physical surface metrics, restricted to recognized metre-based UTM CRSs.
    fn tile_component_surface_summaries(&self) -> Result<Vec<Sentinel2TileSurfaceSummary>, Sentinel2TileSurfaceError>;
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
                let (parent, child) = if first < second { (first, second) } else { (second, first) };
                parents[child] = parent;
            }
        }

        let mut components: Vec<Vec<usize>> = Vec::new();
        for index in 0..tile_count {
            let representative = root(&mut parents, index);
            if let Some(component) = components.iter_mut().find(|component| {
                component.first().is_some_and(|first| root(&mut parents, *first) == representative)
            }) {
                component.push(index);
            } else {
                components.push(vec![index]);
            }
        }
        components
    }

    fn tile_component_summaries(&self) -> Vec<Sentinel2NdviTileComponentSummary> {
        self.tile_connected_components().into_iter().map(|tile_indices| {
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
        }).collect()
    }


    fn tile_component_surface_summaries(&self) -> Result<Vec<Sentinel2TileSurfaceSummary>, Sentinel2TileSurfaceError> {
        self.tile_connected_components().into_iter().map(|tile_indices| {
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
        }).collect()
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
    pub fn tile_indices(&self) -> &[usize] { &self.tile_indices }
    pub fn improved_area_m2(&self) -> f64 { self.improved_area_m2 }
    pub fn degraded_area_m2(&self) -> f64 { self.degraded_area_m2 }
    pub fn stable_area_m2(&self) -> f64 { self.stable_area_m2 }
    pub fn no_data_area_m2(&self) -> f64 { self.no_data_area_m2 }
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

fn utm_pixel_area_m2(tile: &Sentinel2NdviChangeTileSummary) -> Result<f64, Sentinel2TileSurfaceError> {
    let crs = tile.grid().crs().trim().to_ascii_uppercase();
    let Some(code) = crs.strip_prefix("EPSG:").and_then(|value| value.parse::<u32>().ok()) else {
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
    pub fn tile_indices(&self) -> &[usize] { &self.tile_indices }
    pub fn tile_count(&self) -> usize { self.tile_indices.len() }
    pub fn improved_pixels(&self) -> usize { self.improved_pixels }
    pub fn degraded_pixels(&self) -> usize { self.degraded_pixels }
    pub fn stable_pixels(&self) -> usize { self.stable_pixels }
    pub fn no_data_pixels(&self) -> usize { self.no_data_pixels }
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
        if total == 0 { 0.0 } else { self.improved_pixels as f64 / total as f64 }
    }

    /// Share of classified pixels that degraded; zero when no pixels are classifiable.
    pub fn degraded_fraction(&self) -> f64 {
        let total = self.classified_pixels();
        if total == 0 { 0.0 } else { self.degraded_pixels as f64 / total as f64 }
    }

    /// Share of classified pixels that remained stable; zero when none are classifiable.
    pub fn stable_fraction(&self) -> f64 {
        let total = self.classified_pixels();
        if total == 0 { 0.0 } else { self.stable_pixels as f64 / total as f64 }
    }

    /// Share of all pixels that have no usable NDVI change data.
    pub fn no_data_fraction(&self) -> f64 {
        let total = self.total_pixels();
        if total == 0 { 0.0 } else { self.no_data_pixels as f64 / total as f64 }
    }
}

#[cfg(test)]
mod tests {
    use super::{Sentinel2NdviTileTopology, Sentinel2NdviTileComponentSummary};
    use crate::sentinel2_ndvi::{Sentinel2NdviChangeAccumulator, Sentinel2RasterBand, Sentinel2RasterGrid};

    fn summary_with_tiles(origins: &[(f64, f64)]) -> crate::sentinel2_ndvi::Sentinel2NdviChangeSummary {
        let mut accumulator = Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        for (x, y) in origins {
            let grid = Sentinel2RasterGrid::new("EPSG:32631", [10.0, 0.0, *x, 0.0, -10.0, *y]);
            let before = Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.2)], grid.clone());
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
        let mut accumulator = Sentinel2NdviChangeAccumulator::new(1_700_000_000, 1_800_000_000, 0.01).unwrap();
        let grid = Sentinel2RasterGrid::new("EPSG:4326", [0.0001, 0.0, 3.0, 0.0, -0.0001, 36.0]);
        let before = Sentinel2RasterBand::new_georeferenced("NDVI", 1, 1, vec![Some(0.2)], grid.clone());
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
        assert_eq!(feature["geometry"]["coordinates"].as_array().unwrap().len(), 2);
        assert_eq!(feature["properties"]["tile_count"], 2);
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
        assert_eq!(summary.tile_connected_components(), vec![vec![0, 1, 2], vec![3]]);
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
}
