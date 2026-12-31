//! Boxes for a treemap, laid out so that they stay as close to squares as they can ("squarified",
//! Bruls, Huizing and van Wijk, 2000). The area of a box is in proportion to its size.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// One box for each size, in the order given. Give the sizes largest first; the first box is then at the
/// top left, and the order of reading follows the order of the list. A size of zero gets no box, and
/// neither does anything when the space itself is empty.
pub fn layout(sizes: &[u64], width: f64, height: f64) -> Vec<Option<Rect>> {
    let mut boxes = vec![None; sizes.len()];
    let total: f64 = sizes.iter().map(|&size| size as f64).sum();
    if total <= 0.0 || !(width > 0.0 && height > 0.0) || !(width * height).is_finite() {
        return boxes;
    }
    let scale = width * height / total;
    let areas: Vec<(usize, f64)> = sizes
        .iter()
        .enumerate()
        .filter(|(_, size)| **size > 0)
        .map(|(place, &size)| (place, size as f64 * scale))
        .collect();

    let mut free = Rect {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    let mut start = 0;
    while start < areas.len() {
        // A row lies along the shorter side of what is left. It grows while its worst box gets better.
        let side = free.width.min(free.height);
        let (mut end, mut sum) = (start + 1, areas[start].1);
        let (mut least, mut most) = (sum, sum);
        while end < areas.len() {
            let area = areas[end].1;
            let grown = worst(sum + area, least.min(area), most.max(area), side);
            if grown > worst(sum, least, most, side) {
                break;
            }
            (sum, least, most) = (sum + area, least.min(area), most.max(area));
            end += 1;
        }
        let across = free.width >= free.height;
        let thickness = (sum / side).min(if across { free.width } else { free.height });
        let mut along = 0.0;
        for &(place, area) in &areas[start..end] {
            let length = area / sum * side;
            boxes[place] = Some(if across {
                Rect {
                    x: free.x,
                    y: free.y + along,
                    width: thickness,
                    height: length,
                }
            } else {
                Rect {
                    x: free.x + along,
                    y: free.y,
                    width: length,
                    height: thickness,
                }
            });
            along += length;
        }
        if across {
            free.x += thickness;
            free.width = (free.width - thickness).max(0.0);
        } else {
            free.y += thickness;
            free.height = (free.height - thickness).max(0.0);
        }
        start = end;
    }
    boxes
}

/// How far from square the worst box of a row is; 1 is a square.
fn worst(sum: f64, least: f64, most: f64, side: f64) -> f64 {
    let (side, sum) = (side * side, sum * sum);
    (side * most / sum).max(sum / (side * least))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(sizes: &[u64], width: f64, height: f64) {
        let boxes = layout(sizes, width, height);
        let total: f64 = sizes.iter().map(|&size| size as f64).sum();
        let placed: Vec<Rect> = boxes.iter().flatten().copied().collect();
        assert_eq!(placed.len(), sizes.iter().filter(|&&size| size > 0).count());
        for (size, rect) in sizes.iter().zip(&boxes) {
            let Some(rect) = rect else { continue };
            let expected = *size as f64 / total * width * height;
            assert!((rect.width * rect.height - expected).abs() < 1e-6 * width * height);
            assert!(rect.x >= -1e-6 && rect.x + rect.width <= width + 1e-6);
            assert!(rect.y >= -1e-6 && rect.y + rect.height <= height + 1e-6);
        }
        for (place, a) in placed.iter().enumerate() {
            for b in &placed[place + 1..] {
                let across = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
                let down = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
                assert!(across < 1e-6 || down < 1e-6, "{a:?} and {b:?} overlap");
            }
        }
    }

    #[test]
    fn boxes_fill_the_space_without_overlap() {
        check(&[6, 6, 4, 3, 2, 2, 1], 600.0, 400.0);
        check(&[1], 10.0, 10.0);
        check(&[84, 47, 31, 22, 13, 9, 0], 1730.0, 810.0);
        check(&[u64::MAX / 2, 1, 1], 100.0, 300.0);
        let many: Vec<u64> = (1..500).rev().collect();
        check(&many, 1000.0, 700.0);
    }

    #[test]
    fn the_published_example_stays_near_square() {
        for rect in layout(&[6, 6, 4, 3, 2, 2, 1], 6.0, 4.0).iter().flatten() {
            let ratio = (rect.width / rect.height).max(rect.height / rect.width);
            assert!(ratio < 3.0, "{rect:?}");
        }
    }

    #[test]
    fn nothing_to_draw() {
        assert_eq!(layout(&[], 10.0, 10.0), vec![]);
        assert_eq!(layout(&[0, 0], 10.0, 10.0), vec![None, None]);
        assert_eq!(layout(&[5], 0.0, 10.0), vec![None]);
        assert_eq!(layout(&[5], f64::NAN, 10.0), vec![None]);
    }
}
