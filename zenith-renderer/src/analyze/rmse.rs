use anyhow::{ensure, Result};

pub fn rmse(baseline: &[[f32; 3]], candidate: &[[f32; 3]]) -> Result<f64> {
    ensure!(
        !baseline.is_empty() && baseline.len() == candidate.len(),
        "RMSE requires nonempty images with matching pixel counts"
    );
    let mut error = 0.0;
    for (a, b) in baseline.iter().flatten().zip(candidate.iter().flatten()) {
        ensure!(
            a.is_finite() && b.is_finite(),
            "RMSE requires finite RGB values"
        );
        error += (f64::from(*a) - f64::from(*b)).powi(2);
    }
    Ok((error / (baseline.len() as f64 * 3.0)).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_rgb_error_uses_all_channels_and_f64_accumulation() -> Result<()> {
        assert_eq!(rmse(&[[1.0, 2.0, 3.0]], &[[1.0, 2.0, 3.0]])?, 0.0);
        assert_eq!(rmse(&[[0.0; 3]; 2], &[[2.0; 3]; 2])?, 2.0);
        let error = rmse(&[[0.0; 3]], &[[3.0, 0.0, 0.0]])?;
        assert!((error - 3.0f64.sqrt()).abs() < 1e-12);
        assert!(rmse(&[[f32::MAX; 3]], &[[-f32::MAX; 3]])?.is_finite());
        Ok(())
    }

    #[test]
    fn invalid_images_are_rejected() {
        assert!(rmse(&[], &[]).is_err());
        assert!(rmse(&[[0.0; 3]], &[[0.0; 3]; 2]).is_err());
        assert!(rmse(&[[f32::NAN; 3]], &[[0.0; 3]]).is_err());
        assert!(rmse(&[[0.0; 3]], &[[f32::INFINITY; 3]]).is_err());
    }
}
