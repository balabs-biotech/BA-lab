use super::{
    DailyWaterBalanceInputs, NasaPowerWaterBalanceError, NasaPowerWaterBalanceSeries,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        NasaPowerCommunity, NasaPowerDailyParameterSeries, NasaPowerDailyPointRequest,
        NasaPowerDailyResponse, NasaPowerParameter,
    };

    fn normalized_precipitation() -> Vec<crate::NasaPowerDailyValue> {
        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260101",
            "20260103",
            NasaPowerCommunity::Ag,
            vec![NasaPowerParameter::PrecipitationCorrected],
        )
        .unwrap();
        NasaPowerDailyResponse::new(vec![NasaPowerDailyParameterSeries::new(
            "PRECTOTCORR",
            "mm/day",
            [
                ("20260101", 4.0),
                ("20260102", 0.0),
                ("20260103", 8.5),
            ],
        )])
        .normalize(&request)
        .unwrap()
    }

    fn supplements() -> Vec<DailyWaterBalanceInputs> {
        vec![
            DailyWaterBalanceInputs::new("20260101", 2.0, 0.0, 0.0, 5.0),
            DailyWaterBalanceInputs::new("20260102", 0.0, 0.0, 0.0, 5.0),
            DailyWaterBalanceInputs::new("20260103", 0.0, 0.0, 0.0, 5.0),
        ]
    }

    #[test]
    fn nasa_power_precipitation_is_joined_by_date_to_explicit_field_forcing() {
        let series =
            NasaPowerWaterBalanceSeries::from_daily_values(&normalized_precipitation(), &supplements())
                .unwrap();

        assert_eq!(series.day_count(), 3);
        assert_eq!(\n            series.dates().iter().map(String::as_str).collect::<Vec<_>>(),\n            vec!["20260101", "20260102", "20260103"]\n        );
        let results = series.calculate(10.0, 100.0).unwrap();
        assert_eq!(results[0].soil_water_storage_mm(), 11.0);
        assert_eq!(results[1].soil_water_storage_mm(), 6.0);
        assert_eq!(results[2].soil_water_storage_mm(), 9.5);
    }

    #[test]
    fn nasa_power_water_balance_rejects_missing_daily_precipitation() {
        let mut values = normalized_precipitation();
        values.remove(1);
        assert_eq!(
            NasaPowerWaterBalanceSeries::from_daily_values(&values, &supplements()),
            Err(NasaPowerWaterBalanceError::MissingPrecipitation)
        );
    }

    #[test]
    fn nasa_power_water_balance_rejects_missing_or_duplicate_supplement_dates() {
        let values = normalized_precipitation();
        let mut missing = supplements();
        missing.remove(1);
        assert_eq!(
            NasaPowerWaterBalanceSeries::from_daily_values(&values, &missing),
            Err(NasaPowerWaterBalanceError::MissingDailyForcing)
        );

        let mut duplicate = supplements();
        duplicate.push(DailyWaterBalanceInputs::new(
            "20260101", 0.0, 0.0, 0.0, 1.0,
        ));
        assert_eq!(
            NasaPowerWaterBalanceSeries::from_daily_values(&values, &duplicate),
            Err(NasaPowerWaterBalanceError::DuplicateDate)
        );
    }

    #[test]
    fn nasa_power_water_balance_rejects_unusable_values_and_wrong_units() {
        let request = NasaPowerDailyPointRequest::new(
            36.75,
            3.05,
            "20260101",
            "20260101",
            NasaPowerCommunity::Ag,
            vec![NasaPowerParameter::PrecipitationCorrected],
        )
        .unwrap();
        let missing = NasaPowerDailyResponse::new(vec![NasaPowerDailyParameterSeries::new(
            "PRECTOTCORR",
            "mm/day",
            [("20260101", -999.0)],
        )])
        .normalize(&request)
        .unwrap();
        assert_eq!(
            NasaPowerWaterBalanceSeries::from_daily_values(
                &missing,
                &[DailyWaterBalanceInputs::new("20260101", 0.0, 0.0, 0.0, 1.0)]
            ),
            Err(NasaPowerWaterBalanceError::MissingPrecipitation)
        );

        let wrong_unit = NasaPowerDailyResponse::new(vec![NasaPowerDailyParameterSeries::new(
            "PRECTOTCORR",
            "inches/day",
            [("20260101", 1.0)],
        )])
        .normalize(&request)
        .unwrap();
        assert_eq!(
            NasaPowerWaterBalanceSeries::from_daily_values(
                &wrong_unit,
                &[DailyWaterBalanceInputs::new("20260101", 0.0, 0.0, 0.0, 1.0)]
            ),
            Err(NasaPowerWaterBalanceError::InvalidPrecipitationUnit)
        );
    }
}
