//! NASA GIBS regional map layer requests. No network or raster decoding.
//! MODIS regional products are not parcel-scale Sentinel-2 observations.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GibsRegionalLayer {
    ModisTerraNdvi16Day,
    ModisTerraTrueColor,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GibsLayerError {
    InvalidDate,
    InvalidTile,
}

impl GibsRegionalLayer {
    pub fn identifier(self) -> &'static str {
        match self {
            Self::ModisTerraNdvi16Day => "MODIS_Terra_L3_NDVI_16Day",
            Self::ModisTerraTrueColor => "MODIS_Terra_CorrectedReflectance_TrueColor",
        }
    }

    pub fn attribution(self) -> &'static str {
        "NASA GIBS / MODIS"
    }

    pub fn max_zoom(self) -> u8 {
        9
    }

    /// Builds a Web Mercator WMTS tile URL. Date is the requested GIBS time
    /// dimension, not a claim about the actual acquisition or composite period.
    pub fn tile_url(self, date: &str, z: u8, x: u32, y: u32) -> Result<String, GibsLayerError> {
        if !valid_date(date) {
            return Err(GibsLayerError::InvalidDate);
        }
        if z > self.max_zoom() || x >= (1u32 << z) || y >= (1u32 << z) {
            return Err(GibsLayerError::InvalidTile);
        }
        let extension = match self {
            Self::ModisTerraNdvi16Day => "png",
            Self::ModisTerraTrueColor => "jpg",
        };
        Ok(format!(
            "https://gibs.earthdata.nasa.gov/wmts/epsg3857/best/{}/default/{}/GoogleMapsCompatible_Level9/{}/{}/{}.{}",
            self.identifier(), date, z, y, x, extension
        ))
    }
}

fn valid_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return false;
    }
    let year: u32 = date[0..4].parse().unwrap_or(0);
    let month: u32 = date[5..7].parse().unwrap_or(0);
    let day: u32 = date[8..10].parse().unwrap_or(0);
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    year > 0 && day > 0 && day <= days
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regional_layers_use_distinct_gibs_products_and_tile_formats() {
        let ndvi = GibsRegionalLayer::ModisTerraNdvi16Day;
        let color = GibsRegionalLayer::ModisTerraTrueColor;
        assert_eq!(
            ndvi.tile_url("2026-12-01", 3, 4, 2).unwrap(),
            "https://gibs.earthdata.nasa.gov/wmts/epsg3857/best/MODIS_Terra_L3_NDVI_16Day/default/2026-12-01/GoogleMapsCompatible_Level9/3/2/4.png"
        );
        assert!(color
            .tile_url("2026-12-01", 0, 0, 0)
            .unwrap()
            .ends_with("MODIS_Terra_CorrectedReflectance_TrueColor/default/2026-12-01/GoogleMapsCompatible_Level9/0/0/0.jpg"));
    }

    #[test]
    fn rejects_invalid_dates_and_tile_coordinates() {
        let layer = GibsRegionalLayer::ModisTerraNdvi16Day;
        for date in [
            "2025-02-29",
            "2024-13-01",
            "2024-01-00",
            "2024-01-01/../",
            "é024-01-01",
        ] {
            assert_eq!(
                layer.tile_url(date, 0, 0, 0),
                Err(GibsLayerError::InvalidDate)
            );
        }
        assert!(layer.tile_url("2024-02-29", 9, 511, 511).is_ok());
        assert_eq!(
            layer.tile_url("2024-02-29", 10, 0, 0),
            Err(GibsLayerError::InvalidTile)
        );
        assert_eq!(
            layer.tile_url("2024-02-29", 1, 2, 0),
            Err(GibsLayerError::InvalidTile)
        );
        assert_eq!(
            layer.tile_url("2024-02-29", 1, 0, 2),
            Err(GibsLayerError::InvalidTile)
        );
    }
}
