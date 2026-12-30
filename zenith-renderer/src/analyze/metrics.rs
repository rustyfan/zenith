use super::rmse;
use anyhow::{ensure, Context, Result};

#[derive(Debug)]
pub struct LinearImage {
    width: u32,
    height: u32,
    pixels: Vec<[f32; 3]>,
}

impl LinearImage {
    pub fn new(width: u32, height: u32, pixels: Vec<[f32; 3]>) -> Result<Self> {
        ensure!(
            !pixels.is_empty() && u64::from(width) * u64::from(height) == pixels.len() as u64,
            "linear RGB image dimensions must match its nonempty pixel buffer"
        );
        ensure!(
            pixels.iter().flatten().all(|x| x.is_finite()),
            "nonfinite linear RGB value"
        );
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn pixels(&self) -> &[[f32; 3]] {
        &self.pixels
    }

    pub fn mean_luminance(&self) -> f64 {
        self.pixels
            .iter()
            .map(|&[r, g, b]| 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b))
            .sum::<f64>()
            / self.pixels.len() as f64
    }

    pub fn rmse(&self, other: &Self) -> Result<f64> {
        ensure!(
            self.dimensions() == other.dimensions(),
            "measurement requires matching image dimensions"
        );
        rmse(self.pixels(), other.pixels())
    }

    pub fn into_pixels(self) -> Vec<[f32; 3]> {
        self.pixels
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ImageMetrics {
    pub trials: u32,
    pub rmse: f64,
    pub variance: f64,
}

pub struct ImageStatistics<'a> {
    reference: &'a LinearImage,
    trials: u32,
    means: Vec<[f64; 3]>,
    m2: f64,
    sum_mse: f64,
}

impl<'a> ImageStatistics<'a> {
    pub fn new(reference: &'a LinearImage) -> Self {
        Self {
            reference,
            trials: 0,
            means: vec![[0.0; 3]; reference.pixels.len()],
            m2: 0.0,
            sum_mse: 0.0,
        }
    }

    pub fn add(&mut self, image: &LinearImage) -> Result<f64> {
        let error = self.reference.rmse(image)?;
        self.trials = self.trials.checked_add(1).context("trial count overflow")?;
        self.sum_mse += error * error;
        // Welford updates need a mean per pixel/channel, but only the sum of their M2s.
        for (mean, &x) in self
            .means
            .iter_mut()
            .flatten()
            .zip(image.pixels.iter().flatten())
        {
            let x = f64::from(x);
            let delta = x - *mean;
            *mean += delta / f64::from(self.trials);
            self.m2 += delta * (x - *mean);
        }
        Ok(error)
    }

    pub fn metrics(&self) -> Result<ImageMetrics> {
        ensure!(
            self.trials >= 2,
            "sample variance requires at least two trials"
        );
        let channels = self.means.len() as f64 * 3.0;
        Ok(ImageMetrics {
            trials: self.trials,
            rmse: (self.sum_mse / f64::from(self.trials)).sqrt(),
            variance: self.m2 / (f64::from(self.trials - 1) * channels),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pooled_rmse_and_unbiased_variance_are_per_pixel_and_channel() -> Result<()> {
        let reference = LinearImage::new(2, 1, vec![[0.0; 3], [10.0; 3]])?;
        assert!((reference.mean_luminance() - 5.0).abs() < 1e-12);
        let mut stats = ImageStatistics::new(&reference);
        assert!(stats.metrics().is_err());
        assert_eq!(stats.add(&reference)?, 0.0);
        assert!(stats.metrics().is_err());
        let other = LinearImage::new(2, 1, vec![[6.0, 0.0, 0.0], [10.0; 3]])?;
        assert!((stats.add(&other)? - 6.0f64.sqrt()).abs() < 1e-12);
        let metrics = stats.metrics()?;
        assert!((metrics.rmse - 3.0f64.sqrt()).abs() < 1e-12);
        assert_eq!(metrics.variance, 3.0);
        stats.add(&reference)?;
        assert_eq!(stats.metrics()?.variance, 2.0);
        Ok(())
    }

    #[test]
    fn invalid_images_cannot_change_statistics() -> Result<()> {
        assert!(LinearImage::new(0, 1, vec![]).is_err());
        assert!(LinearImage::new(2, 2, vec![[0.0; 3]; 2]).is_err());
        for v in [f32::NAN, f32::INFINITY] {
            assert!(LinearImage::new(1, 1, vec![[v; 3]]).is_err());
        }
        let image = LinearImage::new(2, 1, vec![[f32::MAX; 3], [-1.0; 3]])?;
        let mut stats = ImageStatistics::new(&image);
        stats.add(&image)?;
        let transposed = LinearImage::new(1, 2, image.pixels.clone())?;
        assert!(stats.add(&transposed).is_err());
        stats.add(&image)?;
        let metrics = stats.metrics()?;
        assert_eq!(metrics.trials, 2);
        assert_eq!((metrics.rmse, metrics.variance), (0.0, 0.0));
        Ok(())
    }
}
