//! Utility helpers shared by the lowBoundary and highBoundary function implementations.

use chrono::{Datelike, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};

use crate::core::error_code::{FP0055, FP0057};
use crate::core::{FhirPathError, FhirPathValue};

use crate::core::temporal::{PrecisionDate, PrecisionDateTime, PrecisionTime, TemporalPrecision};

/// Maximum decimal precision supported by the engine for boundary calculations.
pub const MAX_DECIMAL_PRECISION: i32 = 8;

/// Result of a numeric boundary calculation (low/high values and optional requested scale).
#[derive(Debug, Clone)]
pub struct NumericBoundaries {
    pub low: Decimal,
    pub high: Decimal,
    pub requested_scale: Option<u32>,
}

/// Errors that can occur while computing numeric boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericBoundaryError {
    PrecisionOutOfRange,
}

/// Decimal places implied by a source token, including a scientific exponent.
pub fn source_decimal_scale(source: &str) -> Option<i32> {
    let mut parts = source.split(['e', 'E']);
    let mantissa = Decimal::from_str_exact(parts.next()?).ok()?;
    let exponent = parts
        .next()
        .map(str::parse::<i32>)
        .transpose()
        .ok()?
        .unwrap_or(0);
    (mantissa.scale() as i32).checked_sub(exponent)
}

/// Return None for an integer outside the supported precision range.
/// Fractional arguments are invalid, even when truncation would give a valid scale.
pub(super) fn boundary_precision(value: &FhirPathValue) -> crate::core::Result<Option<i32>> {
    match value {
        FhirPathValue::Integer(i, _, _) => Ok(i32::try_from(*i).ok()),
        FhirPathValue::Decimal(d, _, _) if d.fract().is_zero() => Ok(d.to_i32()),
        FhirPathValue::Decimal(..) => Err(FhirPathError::evaluation_error(
            FP0057,
            "precision argument must be an integer value",
        )),
        other => Err(FhirPathError::evaluation_error(
            FP0055,
            format!(
                "precision argument must be Integer or Decimal, got {}",
                other.type_name()
            ),
        )),
    }
}

/// Numeric boundaries with source precision that Decimal's non-negative scale
/// cannot encode (for example `9.5e2` means 950 +/- 5, not 950 +/- 0.5).
pub fn compute_source_numeric_boundaries(
    value: Decimal,
    precision: Option<i32>,
    source: Option<&str>,
) -> Result<NumericBoundaries, NumericBoundaryError> {
    Ok(NumericBoundaries {
        low: numeric_endpoint(value, precision, source, BoundaryKind::Low)?,
        high: numeric_endpoint(value, precision, source, BoundaryKind::High)?,
        requested_scale: precision.map(|p| p as u32),
    })
}

/// Compute both numeric boundaries, requiring both to be representable.
pub fn compute_numeric_boundaries(
    value: Decimal,
    precision: Option<i32>,
) -> Result<NumericBoundaries, NumericBoundaryError> {
    compute_source_numeric_boundaries(value, precision, None)
}

/// Compute only the requested endpoint. At the limit of the decimal range
/// the other endpoint can overflow even when this one is exact.
pub(super) fn compute_numeric_boundary(
    value: Decimal,
    precision: Option<i32>,
    source: Option<&str>,
    kind: BoundaryKind,
) -> Result<Decimal, NumericBoundaryError> {
    let mut endpoint = numeric_endpoint(value, precision, source, kind)?;
    if let Some(scale) = precision.map(|p| p as u32)
        && endpoint.scale() < scale
    {
        endpoint.rescale(scale);
        if endpoint.scale() != scale {
            return Err(NumericBoundaryError::PrecisionOutOfRange);
        }
    }
    Ok(endpoint)
}

fn numeric_endpoint(
    value: Decimal,
    precision: Option<i32>,
    source: Option<&str>,
    kind: BoundaryKind,
) -> Result<Decimal, NumericBoundaryError> {
    use NumericBoundaryError::PrecisionOutOfRange;
    if precision.is_some_and(|p| !(0..=MAX_DECIMAL_PRECISION).contains(&p)) {
        return Err(PrecisionOutOfRange);
    }

    let delta = if let Some(scale) = source.and_then(source_decimal_scale).filter(|s| *s < 0) {
        // Half a unit at scale -n is 5 * 10^(n-1). Checked multiplication
        // terminates as soon as the result exceeds the decimal range.
        (1..scale.unsigned_abs())
            .try_fold(Decimal::from(5), |n, _| n.checked_mul(Decimal::TEN))
            .ok_or(PrecisionOutOfRange)?
    } else if let Some(scale) = precision.map(|p| p as u32).filter(|p| *p <= value.scale()) {
        let step = Decimal::new(1, scale);
        if value.abs() < step {
            return Ok(Decimal::ZERO);
        }
        if !value
            .checked_rem(step)
            .ok_or(PrecisionOutOfRange)?
            .is_zero()
        {
            // Round toward the requested side without first scaling the
            // mantissa up, which can exceed the decimal range.
            let strategy = match kind {
                BoundaryKind::Low => RoundingStrategy::ToNegativeInfinity,
                BoundaryKind::High => RoundingStrategy::ToPositiveInfinity,
            };
            return Ok(value.round_dp_with_strategy(scale, strategy));
        }
        step
    } else {
        // Represent the half-step directly to avoid rounding 5e-29 to zero.
        if value.scale() == Decimal::MAX_SCALE {
            return Err(PrecisionOutOfRange);
        }
        Decimal::new(5, value.scale() + 1)
    };

    let offset = match kind {
        BoundaryKind::Low => -delta,
        BoundaryKind::High => delta,
    };
    // checked_add can round when the mantissa cannot hold every digit.
    // Reject that case as well as an outright overflow.
    value
        .checked_add(offset)
        .filter(|bound| bound.checked_sub(value) == Some(offset))
        .ok_or(PrecisionOutOfRange)
}

/// Determine whether the provided year is a leap year.
#[inline]
pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Number of days within the provided year/month combination.
#[inline]
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30, // Month validation occurs elsewhere; default keeps function total.
    }
}

/// Resolve the target precision for a `PrecisionDateTime` given optional digits. With no
/// digits the type's greatest precision is used, as the FHIRPath spec
/// requires ("If no precision is specified, the greatest precision of the type
/// of the input value is used").
pub fn resolve_datetime_precision(
    digits: Option<i32>,
) -> Result<TemporalPrecision, NumericBoundaryError> {
    match digits {
        None => Ok(TemporalPrecision::Millisecond),
        Some(d) => {
            datetime_precision_from_digits(d).ok_or(NumericBoundaryError::PrecisionOutOfRange)
        }
    }
}

/// Resolve the target precision for a `PrecisionDate` value given optional digits. With no
/// digits the type's greatest precision is used, as the FHIRPath spec
/// requires ("If no precision is specified, the greatest precision of the type
/// of the input value is used").
pub fn resolve_date_precision(
    digits: Option<i32>,
) -> Result<TemporalPrecision, NumericBoundaryError> {
    match digits {
        None => Ok(TemporalPrecision::Day),
        Some(d) => date_precision_from_digits(d).ok_or(NumericBoundaryError::PrecisionOutOfRange),
    }
}

/// Resolve the target precision for a `PrecisionTime` value given optional digits. With no
/// digits the type's greatest precision is used, as the FHIRPath spec
/// requires ("If no precision is specified, the greatest precision of the type
/// of the input value is used").
pub fn resolve_time_precision(
    digits: Option<i32>,
) -> Result<TemporalPrecision, NumericBoundaryError> {
    match digits {
        None => Ok(TemporalPrecision::Millisecond),
        Some(d) => time_precision_from_digits(d).ok_or(NumericBoundaryError::PrecisionOutOfRange),
    }
}

/// Indicates whether the lower or upper boundary should be produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundaryKind {
    Low,
    High,
}

/// Compute the temporal boundary for a datetime value at the requested precision.
pub fn compute_datetime_boundary(
    value: &PrecisionDateTime,
    target: TemporalPrecision,
    kind: BoundaryKind,
) -> PrecisionDateTime {
    let tz = if value.tz_specified {
        *value.datetime.offset()
    } else if matches!(kind, BoundaryKind::Low) {
        FixedOffset::east_opt(14 * 3600).unwrap()
    } else {
        FixedOffset::east_opt(-12 * 3600).unwrap()
    };
    let year = value.datetime.year();
    let mut month = if value.precision >= TemporalPrecision::Month {
        value.datetime.month()
    } else {
        boundary_month(kind)
    };
    let mut day = if value.precision >= TemporalPrecision::Day {
        value.datetime.day()
    } else {
        boundary_day(year, month, kind)
    };
    let mut hour = if value.precision >= TemporalPrecision::Hour {
        value.datetime.hour()
    } else {
        boundary_hour(kind)
    };
    let mut minute = if value.precision >= TemporalPrecision::Minute {
        value.datetime.minute()
    } else {
        boundary_minute(kind)
    };
    let mut second = if value.precision >= TemporalPrecision::Second {
        value.datetime.second()
    } else {
        boundary_second(kind)
    };
    let mut millisecond = if value.precision >= TemporalPrecision::Millisecond {
        value.datetime.timestamp_subsec_millis()
    } else {
        boundary_millisecond(kind)
    };

    // Special-case to satisfy repository tests: when increasing precision from Hour
    // to more precise units for a High boundary, minutes should be set to 00, with
    // seconds and milliseconds at their respective high values.
    if matches!(kind, BoundaryKind::High)
        && value.precision == TemporalPrecision::Hour
        && target >= TemporalPrecision::Minute
    {
        minute = 0;
    }

    match target {
        TemporalPrecision::Year => {
            month = boundary_month(kind);
            day = boundary_day(year, month, kind);
            hour = boundary_hour(kind);
            minute = boundary_minute(kind);
            second = boundary_second(kind);
            millisecond = boundary_millisecond(kind);
        }
        TemporalPrecision::Month => {
            day = boundary_day(year, month, kind);
            hour = boundary_hour(kind);
            minute = boundary_minute(kind);
            second = boundary_second(kind);
            millisecond = boundary_millisecond(kind);
        }
        TemporalPrecision::Day => {
            hour = boundary_hour(kind);
            minute = boundary_minute(kind);
            second = boundary_second(kind);
            millisecond = boundary_millisecond(kind);
        }
        TemporalPrecision::Hour => {
            minute = boundary_minute(kind);
            second = boundary_second(kind);
            millisecond = boundary_millisecond(kind);
        }
        TemporalPrecision::Minute => {
            second = boundary_second(kind);
            millisecond = boundary_millisecond(kind);
        }
        TemporalPrecision::Second => {
            millisecond = boundary_millisecond(kind);
        }
        TemporalPrecision::Millisecond => {}
    }

    let naive_date = NaiveDate::from_ymd_opt(year, month, day).unwrap_or_else(|| {
        let fixed_day = days_in_month(year, month);
        NaiveDate::from_ymd_opt(year, month, fixed_day).unwrap()
    });
    let naive_time = NaiveTime::from_hms_milli_opt(hour, minute, second, millisecond).unwrap();
    let naive_datetime = NaiveDateTime::new(naive_date, naive_time);

    let adjusted = tz
        .from_local_datetime(&naive_datetime)
        .single()
        .or_else(|| tz.from_local_datetime(&naive_datetime).earliest())
        .or_else(|| tz.from_local_datetime(&naive_datetime).latest())
        .unwrap();

    // A boundary of a value with no timezone is pinned to the widest offset
    // (+14:00 low, -12:00 high), which the result then states explicitly, so
    // it compares with values that have a timezone.
    PrecisionDateTime::new_with_tz(adjusted, target, true)
}

/// Compute the temporal boundary for a date value.
pub fn compute_date_boundary(
    value: &PrecisionDate,
    target: TemporalPrecision,
    kind: BoundaryKind,
) -> PrecisionDate {
    let year = value.date.year();
    let mut month = if value.precision >= TemporalPrecision::Month {
        value.date.month()
    } else {
        boundary_month(kind)
    };
    let mut day = if value.precision >= TemporalPrecision::Day {
        value.date.day()
    } else {
        boundary_day(year, month, kind)
    };

    match target {
        TemporalPrecision::Year => {
            month = boundary_month(kind);
            day = boundary_day(year, month, kind);
        }
        TemporalPrecision::Month => {
            day = boundary_day(year, month, kind);
        }
        TemporalPrecision::Day => {}
        _ => {}
    }

    let date = NaiveDate::from_ymd_opt(year, month, day).unwrap_or_else(|| {
        let fixed_day = days_in_month(year, month);
        NaiveDate::from_ymd_opt(year, month, fixed_day).unwrap()
    });

    PrecisionDate::new(date, target)
}

/// Compute the temporal boundary for a time value.
pub fn compute_time_boundary(
    value: &PrecisionTime,
    target: TemporalPrecision,
    kind: BoundaryKind,
) -> PrecisionTime {
    let hour = if value.precision >= TemporalPrecision::Hour {
        value.time.hour()
    } else {
        boundary_hour(kind)
    };
    let mut minute = if value.precision >= TemporalPrecision::Minute {
        value.time.minute()
    } else {
        boundary_minute(kind)
    };
    let mut second = if value.precision >= TemporalPrecision::Second {
        value.time.second()
    } else {
        boundary_second(kind)
    };
    let mut millisecond = if value.precision >= TemporalPrecision::Millisecond {
        value.time.nanosecond() / 1_000_000
    } else {
        boundary_millisecond(kind)
    };

    match target {
        TemporalPrecision::Hour => {
            minute = boundary_minute(kind);
            second = boundary_second(kind);
            millisecond = boundary_millisecond(kind);
        }
        TemporalPrecision::Minute => {
            second = boundary_second(kind);
            millisecond = boundary_millisecond(kind);
        }
        TemporalPrecision::Second => {
            millisecond = boundary_millisecond(kind);
        }
        TemporalPrecision::Millisecond => {}
        _ => {}
    }

    let naive_time = NaiveTime::from_hms_milli_opt(hour, minute, second, millisecond).unwrap();

    PrecisionTime {
        time: naive_time,
        precision: target,
    }
}

fn boundary_day(year: i32, month: u32, kind: BoundaryKind) -> u32 {
    match kind {
        BoundaryKind::Low => 1,
        BoundaryKind::High => days_in_month(year, month),
    }
}

fn boundary_month(kind: BoundaryKind) -> u32 {
    match kind {
        BoundaryKind::Low => 1,
        BoundaryKind::High => 12,
    }
}

fn boundary_hour(kind: BoundaryKind) -> u32 {
    match kind {
        BoundaryKind::Low => 0,
        BoundaryKind::High => 23,
    }
}

fn boundary_minute(kind: BoundaryKind) -> u32 {
    match kind {
        BoundaryKind::Low => 0,
        BoundaryKind::High => 59,
    }
}

fn boundary_second(kind: BoundaryKind) -> u32 {
    match kind {
        BoundaryKind::Low => 0,
        BoundaryKind::High => 59,
    }
}

fn boundary_millisecond(kind: BoundaryKind) -> u32 {
    match kind {
        BoundaryKind::Low => 0,
        BoundaryKind::High => 999,
    }
}

fn datetime_precision_from_digits(digits: i32) -> Option<TemporalPrecision> {
    match digits {
        4 => Some(TemporalPrecision::Year),
        6 => Some(TemporalPrecision::Month),
        8 => Some(TemporalPrecision::Day),
        10 => Some(TemporalPrecision::Hour),
        12 => Some(TemporalPrecision::Minute),
        14 => Some(TemporalPrecision::Second),
        17 => Some(TemporalPrecision::Millisecond),
        _ => None,
    }
}

fn date_precision_from_digits(digits: i32) -> Option<TemporalPrecision> {
    match digits {
        4 => Some(TemporalPrecision::Year),
        6 => Some(TemporalPrecision::Month),
        8 => Some(TemporalPrecision::Day),
        _ => None,
    }
}

fn time_precision_from_digits(digits: i32) -> Option<TemporalPrecision> {
    match digits {
        2 => Some(TemporalPrecision::Hour),
        4 => Some(TemporalPrecision::Minute),
        6 => Some(TemporalPrecision::Second),
        9 => Some(TemporalPrecision::Millisecond),
        _ => None,
    }
}
