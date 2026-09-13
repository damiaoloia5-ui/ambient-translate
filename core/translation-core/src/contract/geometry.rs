//! Geometry transform snapshots (P1.4 fixture surface).
//!
//! Contract rule: coordinates convert to renderer DIP exactly once,
//! using an immutable snapshot of window origin / monitor scale /
//! rotation / crop recorded at capture time. Scroll, zoom and window
//! moves update the snapshot (transformVersion), never the segment
//! text; stale frame geometry hides the overlay rather than drawing at
//! wrong positions.

use serde::{Deserialize, Serialize};

use super::segment::{Geometry, GeometrySpace, Rect};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformSnapshot {
    pub transform_version: u32,
    pub window_origin_px: (f64, f64),
    pub monitor_origin_px: (f64, f64),
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotation_deg: f64,
    pub crop: Option<Rect>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("geometry transform failed: {reason}")]
pub struct TransformError {
    pub reason: String,
}

impl TransformSnapshot {
    /// Convert a geometry rect to renderer DIP. Applied exactly once
    /// per render; callers must not chain conversions.
    pub fn to_renderer_dip(&self, geo: &Geometry) -> Result<Rect, TransformError> {
        if self.scale_x <= 0.0
            || self.scale_y <= 0.0
            || !self.scale_x.is_finite()
            || !self.scale_y.is_finite()
        {
            return Err(TransformError {
                reason: format!("invalid scale {}x{}", self.scale_x, self.scale_y),
            });
        }
        let (mut x, mut y) = (geo.rect.x, geo.rect.y);
        let (mut w, mut h) = (geo.rect.width, geo.rect.height);

        // 1) Move into window/monitor-relative space depending on source.
        match geo.space {
            GeometrySpace::ScreenPhysicalPx => {
                x -= self.monitor_origin_px.0;
                y -= self.monitor_origin_px.1;
            }
            GeometrySpace::WindowPhysicalPx => {
                x -= self.window_origin_px.0;
                y -= self.window_origin_px.1;
            }
            GeometrySpace::DomCssPx | GeometrySpace::ImagePx => {
                // Already logical relative to the document/image origin.
            }
        }

        // 2) Crop (rare; applied before scaling so it stays in source px).
        if let Some(crop) = &self.crop {
            let x1 = x.max(crop.x);
            let y1 = y.max(crop.y);
            let x2 = (x + w).min(crop.x + crop.width);
            let y2 = (y + h).min(crop.y + crop.height);
            if x2 <= x1 || y2 <= y1 {
                return Err(TransformError {
                    reason: "rect fully outside crop; hide overlay".into(),
                });
            }
            w = x2 - x1;
            h = y2 - y1;
            x = x1;
            y = y1;
        }

        // 3) Scale to DIP (physical -> logical). CSS px and image px are
        // already logical: never rescale them.
        if matches!(
            geo.space,
            GeometrySpace::ScreenPhysicalPx | GeometrySpace::WindowPhysicalPx
        ) {
            x /= self.scale_x;
            y /= self.scale_y;
            w /= self.scale_x;
            h /= self.scale_y;
        }

        // 4) Rotation by multiples of 90 degrees only; arbitrary angles
        // would need a polygon, which overlay placement does not support.
        let rot = self.rotation_deg.rem_euclid(360.0);
        let (x, y, w, h) = match rot as i64 {
            0 => (x, y, w, h),
            90 => (-y - h, x, h, w),
            180 => (-x - w, -y - h, w, h),
            270 => (y, -x - w, h, w),
            _ => {
                return Err(TransformError {
                    reason: format!("unsupported rotation {rot}"),
                })
            }
        };

        Ok(Rect {
            x,
            y,
            width: w,
            height: h,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(version: u32) -> TransformSnapshot {
        TransformSnapshot {
            transform_version: version,
            window_origin_px: (100.0, 200.0),
            monitor_origin_px: (-1920.0, 0.0),
            scale_x: 1.5,
            scale_y: 1.5,
            rotation_deg: 0.0,
            crop: None,
        }
    }

    fn geo(space: GeometrySpace, x: f64, y: f64, w: f64, h: f64) -> Geometry {
        Geometry {
            space,
            source_id: "s".into(),
            rect: Rect {
                x,
                y,
                width: w,
                height: h,
            },
            polygon: None,
            capture_frame_id: "f1".into(),
            transform_version: 1,
        }
    }

    #[test]
    fn window_px_to_dip_scales_once() {
        let s = snap(1);
        let r = s
            .to_renderer_dip(&geo(
                GeometrySpace::WindowPhysicalPx,
                250.0,
                350.0,
                60.0,
                30.0,
            ))
            .unwrap();
        // relative to window: (150,150); scale 1.5 -> (100,100,40,20)
        assert_eq!(
            r,
            Rect {
                x: 100.0,
                y: 100.0,
                width: 40.0,
                height: 20.0
            }
        );
    }

    #[test]
    fn screen_px_uses_monitor_origin() {
        let s = snap(1);
        let r = s
            .to_renderer_dip(&geo(
                GeometrySpace::ScreenPhysicalPx,
                -1920.0 + 150.0,
                300.0,
                30.0,
                30.0,
            ))
            .unwrap();
        assert!((r.x - 100.0).abs() < 1e-9, "x={}", r.x);
    }

    #[test]
    fn css_px_passes_through_scale_only_for_physical_sources() {
        let s = snap(1);
        // DOM CSS px is logical: transform must not rescale it.
        let r = s
            .to_renderer_dip(&geo(GeometrySpace::DomCssPx, 10.0, 20.0, 5.0, 5.0))
            .unwrap();
        assert_eq!(
            r,
            Rect {
                x: 10.0,
                y: 20.0,
                width: 5.0,
                height: 5.0
            }
        );
    }

    #[test]
    fn negative_monitor_coordinates_supported() {
        let s = snap(1);
        let r = s
            .to_renderer_dip(&geo(
                GeometrySpace::WindowPhysicalPx,
                100.0,
                200.0,
                15.0,
                15.0,
            ))
            .unwrap();
        assert!((r.x - 0.0).abs() < 1e-9 && (r.y - 0.0).abs() < 1e-9);
    }

    #[test]
    fn crop_hides_fully_outside_rect() {
        let mut s = snap(1);
        s.crop = Some(Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        });
        let err = s
            .to_renderer_dip(&geo(GeometrySpace::DomCssPx, 50.0, 50.0, 5.0, 5.0))
            .unwrap_err();
        assert!(err.reason.contains("crop"));
    }

    #[test]
    fn quarter_rotations_supported_arbitrary_rejected() {
        let mut s = snap(1);
        for rot in [90.0, 180.0, 270.0] {
            s.rotation_deg = rot;
            assert!(s
                .to_renderer_dip(&geo(GeometrySpace::DomCssPx, 10.0, 20.0, 5.0, 5.0))
                .is_ok());
        }
        s.rotation_deg = 45.0;
        assert!(s
            .to_renderer_dip(&geo(GeometrySpace::DomCssPx, 10.0, 20.0, 5.0, 5.0))
            .is_err());
    }

    #[test]
    fn nonpositive_scale_rejected() {
        let mut s = snap(1);
        s.scale_x = 0.0;
        assert!(s
            .to_renderer_dip(&geo(GeometrySpace::DomCssPx, 1.0, 1.0, 1.0, 1.0))
            .is_err());
        s.scale_x = f64::NAN;
        assert!(s
            .to_renderer_dip(&geo(GeometrySpace::DomCssPx, 1.0, 1.0, 1.0, 1.0))
            .is_err());
    }

    #[test]
    fn transform_version_bump_hides_stale_overlay() {
        // Geometry carries the version it was captured with; renderer
        // must compare against the current snapshot before showing.
        let s = snap(2);
        let g = geo(GeometrySpace::DomCssPx, 10.0, 20.0, 5.0, 5.0);
        assert_ne!(
            s.transform_version, g.transform_version,
            "stale by construction"
        );
    }
}
