use crate::sentinel2_ndvi::Sentinel2NdviChangeSummary;

/// Connected groups of tile indices in a temporal NDVI change summary.
pub trait Sentinel2NdviTileTopology {
    /// Returns deterministic connected components; isolated tiles are singleton components.
    fn tile_connected_components(&self) -> Vec<Vec<usize>>;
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
}

#[cfg(test)]
mod tests {
    use super::Sentinel2NdviTileTopology;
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
    }
}
