use crate::error::{Error, Result};

pub fn validate_trim(
    trim_beginning: Option<f64>,
    trim_ending: Option<f64>,
    vod_length: Option<f64>,
) -> Result<()> {
    if trim_beginning.is_none() && trim_ending.is_none() {
        return Ok(());
    }

    if let Some(start) = trim_beginning {
        if !start.is_finite() || start < 0.0 {
            return Err(Error::Other("trim beginning must be >= 0".into()));
        }
        if let Some(len) = vod_length {
            if start >= len {
                return Err(Error::Other(format!(
                    "trim beginning ({start}s) must be before VOD end ({len}s)"
                )));
            }
        }
    }

    if let Some(end) = trim_ending {
        if !end.is_finite() || end <= 0.0 {
            return Err(Error::Other("trim ending must be > 0".into()));
        }
        if let Some(len) = vod_length {
            if end > len {
                return Err(Error::Other(format!(
                    "trim ending ({end}s) must not exceed VOD length ({len}s)"
                )));
            }
        }
    }

    if let (Some(start), Some(end)) = (trim_beginning, trim_ending) {
        if start >= end {
            return Err(Error::Other(format!(
                "trim beginning ({start}s) must be before trim ending ({end}s)"
            )));
        }
        if end - start < 1.0 {
            return Err(Error::Other("trim range must be at least 1 second".into()));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trm_001_no_trim_ok() {
        validate_trim(None, None, Some(3600.0)).unwrap();
    }

    #[test]
    fn trm_002_valid_range() {
        validate_trim(Some(60.0), Some(180.0), Some(3600.0)).unwrap();
    }

    #[test]
    fn trm_003_beginning_after_ending() {
        assert!(validate_trim(Some(120.0), Some(60.0), None).is_err());
    }

    #[test]
    fn trm_004_exceeds_vod_length() {
        assert!(validate_trim(Some(60.0), Some(4000.0), Some(3600.0)).is_err());
    }

    #[test]
    fn trm_005_only_beginning() {
        validate_trim(Some(60.0), None, Some(3600.0)).unwrap();
    }

    #[test]
    fn trm_006_only_ending() {
        validate_trim(None, Some(180.0), Some(3600.0)).unwrap();
    }

    #[test]
    fn trm_007_range_too_short() {
        assert!(validate_trim(Some(60.0), Some(60.5), None).is_err());
    }
}
