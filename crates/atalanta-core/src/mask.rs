// SPDX-FileCopyrightText: the Atalanta authors
// SPDX-License-Identifier: AGPL-3.0-only

//! Secure text fields blacked out of a screenshot before a model sees it.
//!
//! Frames are in the driver's logical units (Android pixels, iOS points,
//! CSS pixels) and the screenshot in device pixels, so each axis is scaled
//! by image size over screen size. It fails closed: a secure field that
//! can't be placed on the image is an error, and the caller sends no image.

use std::borrow::Cow;

use atalanta_common::{Element, Rect};

/// How far past its frame a field is blacked out, in image pixels: frames
/// are rounded, and a focus ring or caret may spill over.
const MARGIN: i64 = 4;

#[derive(Debug, Clone, PartialEq)]
pub enum MaskError {
    NoScreen,
    NoFrame(Rect),
    Image(String),
}

impl std::fmt::Display for MaskError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoScreen => write!(f, "the screen size is unknown"),
            Self::NoFrame(r) => write!(
                f,
                "a secure field has no usable frame ({}x{} at {},{})",
                r.width, r.height, r.x, r.y
            ),
            Self::Image(e) => write!(f, "the screenshot can't be edited: {e}"),
        }
    }
}

impl std::error::Error for MaskError {}

/// The frames of every visible secure field in the tree, in logical units.
pub fn secure_frames(root: &Element) -> Vec<Rect> {
    fn walk(el: &Element, out: &mut Vec<Rect>) {
        if el.obscured && el.visible {
            out.push(el.visible_bounds.unwrap_or(el.bounds));
        }
        for c in &el.children {
            walk(c, out);
        }
    }
    let mut out = Vec::new();
    walk(root, &mut out);
    out
}

/// `png` with every secure field on `root` painted opaque black; the same
/// bytes, undecoded, when there is none.
pub fn mask_secure_fields<'a>(
    png: &'a [u8],
    root: &Element,
    screen: Option<&Rect>,
) -> Result<Cow<'a, [u8]>, MaskError> {
    let frames = secure_frames(root);
    if frames.is_empty() {
        return Ok(Cow::Borrowed(png));
    }
    let screen = screen
        .filter(|s| s.width > 0 && s.height > 0)
        .ok_or(MaskError::NoScreen)?;
    if let Some(bad) = frames.iter().find(|f| f.width <= 0 || f.height <= 0) {
        return Err(MaskError::NoFrame(*bad));
    }
    let mut img = crate::visual::decode(png).map_err(|e| MaskError::Image(e.to_string()))?;
    let (w, h) = (i64::from(img.width), i64::from(img.height));
    let sx = |v: i32| i64::from(v - screen.x) * w / i64::from(screen.width);
    let sy = |v: i32| i64::from(v - screen.y) * h / i64::from(screen.height);
    for f in frames {
        let x0 = (sx(f.x) - MARGIN).clamp(0, w);
        let x1 = (sx(f.x + f.width) + MARGIN + 1).clamp(0, w);
        let y0 = (sy(f.y) - MARGIN).clamp(0, h);
        let y1 = (sy(f.y + f.height) + MARGIN + 1).clamp(0, h);
        for y in y0..y1 {
            let row = (y * w) as usize;
            for x in x0..x1 {
                let p = (row + x as usize) * 4;
                img.data[p..p + 4].copy_from_slice(&[0, 0, 0, 255]);
            }
        }
    }
    crate::visual::encode(&img)
        .map(Cow::Owned)
        .ok_or_else(|| MaskError::Image("encoding failed".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        crate::visual::encode(&crate::visual::Rgba {
            width: w,
            height: h,
            data: vec![255; (w * h * 4) as usize],
        })
        .unwrap()
    }

    fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn field(bounds: Rect) -> Element {
        Element {
            bounds,
            obscured: true,
            visible: true,
            ..Default::default()
        }
    }

    fn pixel(png: &[u8], x: u32, y: u32) -> [u8; 4] {
        let img = crate::visual::decode(png).unwrap();
        let p = ((y * img.width + x) * 4) as usize;
        img.data[p..p + 4].try_into().unwrap()
    }

    fn screen_with(children: Vec<Element>) -> Element {
        Element {
            bounds: rect(0, 0, 50, 100),
            visible: true,
            children,
            ..Default::default()
        }
    }

    #[test]
    fn a_secure_field_is_black_at_the_screenshots_scale() {
        let shot = png(100, 200);
        // Logical 50x100, image 100x200: (10,10,20,10) is (20..60, 20..40).
        let root = screen_with(vec![field(rect(10, 10, 20, 10))]);
        let out = mask_secure_fields(&shot, &root, Some(&rect(0, 0, 50, 100))).unwrap();
        for (x, y) in [(20, 20), (59, 39), (16, 16), (64, 44)] {
            assert_eq!(pixel(&out, x, y), [0, 0, 0, 255], "({x},{y})");
        }
        for (x, y) in [(10, 10), (70, 30), (40, 50)] {
            assert_eq!(pixel(&out, x, y), [255; 4], "({x},{y})");
        }
    }

    #[test]
    fn without_a_secure_field_the_bytes_are_untouched() {
        let shot = png(100, 200);
        let mut plain = field(rect(10, 10, 20, 10));
        plain.obscured = false;
        let out = mask_secure_fields(&shot, &screen_with(vec![plain]), None).unwrap();
        assert!(matches!(out, Cow::Borrowed(b) if b == shot.as_slice()));
    }

    #[test]
    fn a_hidden_secure_field_is_ignored() {
        let mut hidden = field(rect(0, 0, 0, 0));
        hidden.visible = false;
        let shot = png(10, 10);
        assert!(matches!(
            mask_secure_fields(&shot, &screen_with(vec![hidden]), None),
            Ok(Cow::Borrowed(_))
        ));
    }

    #[test]
    fn a_secure_field_that_cannot_be_placed_fails_closed() {
        let shot = png(100, 200);
        let root = screen_with(vec![field(rect(10, 10, 20, 10))]);
        assert_eq!(
            mask_secure_fields(&shot, &root, None),
            Err(MaskError::NoScreen)
        );
        assert_eq!(
            mask_secure_fields(&shot, &root, Some(&rect(0, 0, 0, 100))),
            Err(MaskError::NoScreen)
        );
        let flat = screen_with(vec![field(rect(10, 10, 20, 0))]);
        assert!(matches!(
            mask_secure_fields(&shot, &flat, Some(&rect(0, 0, 50, 100))),
            Err(MaskError::NoFrame(_))
        ));
        assert!(matches!(
            mask_secure_fields(b"not a png", &root, Some(&rect(0, 0, 50, 100))),
            Err(MaskError::Image(_))
        ));
    }

    #[test]
    fn nested_and_off_image_fields() {
        let shot = png(100, 200);
        let mut outer = screen_with(vec![]);
        outer.children = vec![Element {
            visible: true,
            children: vec![field(rect(30, 80, 10, 10)), field(rect(500, 500, 10, 10))],
            ..Default::default()
        }];
        let out = mask_secure_fields(&shot, &outer, Some(&rect(0, 0, 50, 100))).unwrap();
        assert_eq!(pixel(&out, 70, 170), [0, 0, 0, 255]);
        assert_eq!(pixel(&out, 0, 0), [255; 4]);
    }
}
