use anyhow::{bail, Result};

pub fn rotation_filter(rotation_degrees: i16) -> Result<Option<&'static str>> {
    match rotation_degrees {
        0 => Ok(None),
        90 => Ok(Some("transpose=clock")),
        180 => Ok(Some("hflip,vflip")),
        270 => Ok(Some("transpose=cclock")),
        _ => bail!("rotation must be 0, 90, 180, or 270 degrees"),
    }
}

pub fn color_adjustment_filter(brightness: f32, contrast: f32) -> Result<Option<String>> {
    if !brightness.is_finite() || !(-1.0..=1.0).contains(&brightness) {
        bail!("brightness must be between -1 and 1");
    }
    if !contrast.is_finite() || !(0.0..=2.0).contains(&contrast) {
        bail!("contrast must be between 0 and 2");
    }
    if brightness == 0.0 && contrast == 1.0 {
        return Ok(None);
    }
    Ok(Some(format!(
        "eq=brightness={brightness:.6}:contrast={contrast:.6}"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_adjustments_need_no_filter() {
        assert_eq!(color_adjustment_filter(0.0, 1.0).unwrap(), None);
    }

    #[test]
    fn adjustment_ranges_are_validated() {
        assert!(color_adjustment_filter(1.1, 1.0).is_err());
        assert!(color_adjustment_filter(0.0, f32::NAN).is_err());
    }

    #[test]
    fn right_angle_rotations_are_supported() {
        assert_eq!(rotation_filter(0).unwrap(), None);
        assert_eq!(rotation_filter(90).unwrap(), Some("transpose=clock"));
        assert_eq!(rotation_filter(180).unwrap(), Some("hflip,vflip"));
        assert_eq!(rotation_filter(270).unwrap(), Some("transpose=cclock"));
        assert!(rotation_filter(45).is_err());
    }
}
