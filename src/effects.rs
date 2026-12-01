use anyhow::{bail, Result};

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
}
