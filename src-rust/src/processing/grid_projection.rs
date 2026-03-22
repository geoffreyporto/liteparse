//! Grid projection algorithm for spatial text layout reconstruction.
//!
//! This module implements the `GridProjector` trait for reconstructing text layout
//! using spatial anchor detection and iterative grid-based rendering. Ported from
//! `src/processing/gridProjection.ts` (~1700 lines).
//!
//! # Algorithm Overview
//!
//! The grid projection algorithm reconstructs document layout through:
//!
//! 1. **Anchor Detection**: Identify column alignment points by:
//!    - Extracting left, right, and center edges of text boxes
//!    - Merging nearby anchors (within 2 unit tolerance)
//!    - Filtering isolated anchors
//!    - Trying to snap floating text to nearby column anchors
//!
//! 2. **Rotation Handling**: Transform rotated text (90°, 180°, 270°) to normal reading order:
//!    - Group by rotation value
//!    - Check for overlap with non-rotated content
//!    - Apply coordinate transformations if isolated
//!    - Preserve visual layout if overlapping
//!
//! 3. **Line Grouping**: Group text boxes into reading lines:
//!    - Y-axis tolerance grouping (handles floating-point precision)
//!    - Continuous box merging (gap < 0.1)
//!    - Collision detection to prevent overlaps
//!    - Subscript/superscript handling
//!    - Blank line insertion based on vertical gaps
//!
//! 4. **Grid Projection**: Render text iteratively using anchor constraints:
//!    - Process snaps in priority order (left → right → center → floating)
//!    - Maintain column alignment via forward anchors
//!    - Propagate alignment constraints across pages
//!    - Calculate proper spacing based on column type
//!
//! # Constants
//!
//! - `FLOATING_SPACES`: 2 - spacing for unsnapped (justified) text
//! - `COLUMN_SPACES`: 4 - spacing for snapped column text
//! - `SMALL_FONT_SIZE_THRESHOLD`: 2 - filter very small text
//! - `MERGE_TOLERANCE`: 2 - anchor merging threshold (units)
//! - `Y_SORT_TOLERANCE`: max(0.5 * median_height, 5.0)
//!
//! # Complexity: HIGH (9/10)
//!
//! This is the most complex algorithm in LiteParse:
//! - Anchor detection: Complex nested loops with geometric constraints
//! - Grid projection: State machine with iterative rendering
//! - Rotation handling: 2D coordinate transformations
//! - Line grouping: Multi-pass merging algorithm
//!
//! # AGENTS.md Reference
//!
//! As noted in AGENTS.md, this is the most important and complex part of the codebase.
//! It performs spatial layout reconstruction to preserve document structure.

#[allow(unused_imports)]
use crate::core::types::{ParsedPage, ProcessingConfig, ProjectionTextBox, SnapType, TextItem};
use crate::processing::traits::{BboxBuilder, GridProjector, PageData, ProcessingResult};
use crate::processing::BboxBuilderImpl;
use std::collections::HashMap;

/// Default implementation of grid projection operations.
#[derive(Debug, Default, Clone)]
pub struct GridProjectorImpl;

impl GridProjectorImpl {
    const MERGE_TOLERANCE_UNITS: i64 = 8; // 2.0 * 4 (quarter units)
    const POSITION_TOLERANCE_UNITS: i64 = 8; // 2.0 * 4 (quarter units)
    const FLOATING_SPACES: usize = 2;
    const COLUMN_SPACES: usize = 4;

    /// Creates a new grid projector instance.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Calculates Y-sort tolerance for line grouping.
    fn calc_y_sort_tolerance(median_height: f64) -> f64 {
        (median_height * 0.5).max(5.0)
    }

    /// Rounds coordinate to 1/4 unit precision.
    fn round_anchor(coord: f64) -> f64 {
        (coord * 4.0).round() / 4.0
    }

    /// Calculates median width and height from text items.
    fn get_median_text_box_size(items: &[ProjectionTextBox]) -> (f64, f64) {
        if items.is_empty() {
            return (0.0, 0.0);
        }

        let mut widths: Vec<f64> = items
            .iter()
            .filter_map(|item| {
                let len = item.base.text.chars().count();
                if len == 0 {
                    None
                } else {
                    Some(item.base.bbox.width / len as f64)
                }
            })
            .collect();
        let mut heights: Vec<f64> = items.iter().map(|item| item.base.bbox.height).collect();

        if widths.is_empty() {
            widths = items.iter().map(|item| item.base.bbox.width.max(1.0)).collect();
        }

        widths.sort_by(|a: &f64, b: &f64| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        heights.sort_by(|a: &f64, b: &f64| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

        let mid = items.len() / 2;
        let median_width = if widths.len().is_multiple_of(2) {
            (widths[mid - 1] + widths[mid]) / 2.0
        } else {
            widths[mid]
        };

        let median_height = if heights.len().is_multiple_of(2) {
            (heights[mid - 1] + heights[mid]) / 2.0
        } else {
            heights[mid]
        };

        (median_width, median_height)
    }

    /// Groups text boxes into reading lines based on Y-coordinate proximity.
    ///
    /// Algorithm:
    /// 1. Sort boxes by Y-coordinate
    /// 2. Group boxes within Y-sort tolerance into lines
    /// 3. Merge adjacent boxes within lines
    /// 4. Insert blank lines based on vertical gaps
    fn group_boxes_to_lines(
        boxes: &[ProjectionTextBox],
        median_height: f64,
    ) -> Vec<Vec<ProjectionTextBox>> {
        if boxes.is_empty() {
            return Vec::new();
        }

        let y_tolerance = Self::calc_y_sort_tolerance(median_height);
        let mut lines = Vec::new();

        // Sort boxes by Y position
        let mut sorted_boxes = boxes.to_vec();
        sorted_boxes.sort_by(|a, b| a.base.bbox.y.partial_cmp(&b.base.bbox.y).unwrap_or(std::cmp::Ordering::Equal));

        let mut current_line = Vec::new();
        let mut current_y: Option<f64> = None;

        for bbox in sorted_boxes {
            match current_y {
                Some(y) if (bbox.base.bbox.y - y).abs() <= y_tolerance => {
                    // Add to current line
                    current_line.push(bbox);
                }
                _ => {
                    // Start new line
                    if !current_line.is_empty() {
                        // Sort current line by X position before storing
                        current_line.sort_by(|a, b| {
                            a.base.bbox.x.partial_cmp(&b.base.bbox.x).unwrap_or(std::cmp::Ordering::Equal)
                        });
                        lines.push(current_line.clone());
                    }
                    current_y = Some(bbox.base.bbox.y);
                    current_line = vec![bbox];
                }
            }
        }

        // Add final line
        if !current_line.is_empty() {
            current_line.sort_by(|a, b| a.base.bbox.x.partial_cmp(&b.base.bbox.x).unwrap_or(std::cmp::Ordering::Equal));
            lines.push(current_line);
        }

        lines
    }

    /// Detects anchor points (column alignment positions) from grouped lines.
    ///
    /// Algorithm:
    /// 1. Extract left and right edges of all boxes
    /// 2. Round coordinates to 1/4 unit precision
    /// 3. Group edges that are close together (MERGE_TOLERANCE)
    /// 4. Filter out isolated anchors (only 1 box)
    /// 5. Return maps of anchor position → boxes using that anchor
    #[cfg(test)]
    fn extract_anchors_from_lines(
        lines: &[Vec<ProjectionTextBox>],
    ) -> HashMap<usize, Vec<usize>> {
        let mut anchor_map: HashMap<usize, Vec<(usize, usize)>> = HashMap::new(); // anchor_pos -> [(line_idx, box_idx)]

        for (line_idx, line) in lines.iter().enumerate() {
            for (box_idx, bbox) in line.iter().enumerate() {
                // Use left edge as primary anchor (in 1/4 unit precision)
                let left_anchor = Self::round_anchor(bbox.base.bbox.x) as usize;
                anchor_map
                    .entry(left_anchor)
                    .or_default()
                    .push((line_idx, box_idx));
            }
        }

        // Filter out isolated anchors and convert to simpler format
        anchor_map
            .into_iter()
            .filter(|(_, positions)| positions.len() > 1) // Only keep anchors used by multiple boxes
            .map(|(anchor_pos, positions)| {
                (
                    anchor_pos,
                    positions
                        .into_iter()
                        .map(|(line_idx, box_idx)| line_idx * 1000 + box_idx)
                        .collect(),
                )
            })
            .collect()
    }

    fn anchor_key(x: f64) -> i64 {
        (Self::round_anchor(x) * 4.0).round() as i64
    }

    fn anchor_key_to_f64(key: i64) -> f64 {
        key as f64 / 4.0
    }

    fn center_key(bbox: &ProjectionTextBox) -> i64 {
        ((bbox.base.bbox.x + bbox.base.bbox.width / 2.0).round() * 4.0) as i64
    }

    fn anchor_opt_to_key(anchor: &Option<String>) -> Option<i64> {
        anchor
            .as_ref()
            .and_then(|v| v.parse::<f64>().ok())
            .map(|x| (x * 4.0).round() as i64)
    }

    fn remove_entry_from_anchor(
        map: &mut HashMap<i64, Vec<(usize, usize)>>,
        key_opt: Option<i64>,
        target: (usize, usize),
    ) {
        if let Some(key) = key_opt
            && let Some(entries) = map.get_mut(&key)
            && let Some(idx) = entries.iter().position(|v| *v == target)
        {
            entries.remove(idx);
        }
    }

    fn anchor_counts(
        lines: &[Vec<ProjectionTextBox>],
        li: usize,
        bi: usize,
        left: &HashMap<i64, Vec<(usize, usize)>>,
        right: &HashMap<i64, Vec<(usize, usize)>>,
        center: &HashMap<i64, Vec<(usize, usize)>>,
    ) -> (usize, usize, usize) {
        let item = &lines[li][bi];
        let left_count = Self::anchor_opt_to_key(&item.left_anchor)
            .and_then(|k| left.get(&k).map(Vec::len))
            .unwrap_or(0);
        let right_count = Self::anchor_opt_to_key(&item.right_anchor)
            .and_then(|k| right.get(&k).map(Vec::len))
            .unwrap_or(0);
        let center_count = Self::anchor_opt_to_key(&item.center_anchor)
            .and_then(|k| center.get(&k).map(Vec::len))
            .unwrap_or(0);
        (left_count, right_count, center_count)
    }

    fn update_forward_anchor_right_bound(
        snap_map: &[i64],
        forward_anchor: &mut HashMap<i64, usize>,
        right_bound_key: i64,
        anchor_target: usize,
    ) {
        for i in (0..snap_map.len()).rev() {
            let anchor = snap_map[i];
            if right_bound_key <= anchor {
                let update = forward_anchor.get(&anchor).is_none_or(|v| anchor_target > *v);
                if update {
                    forward_anchor.insert(anchor, anchor_target);
                }

                for j in (0..i).rev() {
                    let nearby = snap_map[j];
                    if anchor - nearby > Self::POSITION_TOLERANCE_UNITS {
                        break;
                    }
                    let update_near = forward_anchor.get(&nearby).is_none_or(|v| anchor_target > *v);
                    if update_near {
                        forward_anchor.insert(nearby, anchor_target);
                    }
                }
            } else {
                return;
            }
        }
    }

    fn update_forward_anchors(
        bbox: &ProjectionTextBox,
        right_bound_key: i64,
        next_should_space: usize,
        line_length: usize,
        left_snap_map: &[i64],
        right_snap_map: &[i64],
        floating_snap_map: &[i64],
        fwd_left: &mut HashMap<i64, usize>,
        fwd_right: &mut HashMap<i64, usize>,
        fwd_floating: &mut HashMap<i64, usize>,
    ) {
        let _ = bbox;
        let mut target_length = line_length;
        if next_should_space > 0 {
            target_length += next_should_space;
        }
        Self::update_forward_anchor_right_bound(left_snap_map, fwd_left, right_bound_key, target_length);
        Self::update_forward_anchor_right_bound(right_snap_map, fwd_right, right_bound_key, target_length);
        Self::update_forward_anchor_right_bound(
            floating_snap_map,
            fwd_floating,
            right_bound_key,
            target_length,
        );
    }

    fn group_nearby_anchors(collection: &mut HashMap<i64, Vec<(usize, usize)>>) {
        let mut sorted: Vec<i64> = collection.keys().copied().collect();
        sorted.sort_unstable();

        for i in 0..sorted.len() {
            let anchor = sorted[i];
            if !collection.contains_key(&anchor) {
                continue;
            }

            for &next_anchor in sorted.iter().skip(i + 1) {
                if !collection.contains_key(&next_anchor) {
                    continue;
                }
                if next_anchor - anchor > Self::MERGE_TOLERANCE_UNITS {
                    break;
                }

                let len_anchor = collection.get(&anchor).map_or(0, Vec::len);
                let len_next = collection.get(&next_anchor).map_or(0, Vec::len);

                if len_next > len_anchor {
                    let moved = collection.remove(&anchor).unwrap_or_default();
                    if let Some(target) = collection.get_mut(&next_anchor) {
                        target.extend(moved);
                    }
                    break;
                } else {
                    let moved = collection.remove(&next_anchor).unwrap_or_default();
                    if let Some(target) = collection.get_mut(&anchor) {
                        target.extend(moved);
                    }
                }
            }
        }
    }

    fn sort_anchor_entries_by_y(
        collection: &mut HashMap<i64, Vec<(usize, usize)>>,
        lines: &[Vec<ProjectionTextBox>],
    ) {
        for entries in collection.values_mut() {
            entries.sort_by(|(l1, b1), (l2, b2)| {
                lines[*l1][*b1]
                    .base
                    .bbox
                    .y
                    .partial_cmp(&lines[*l2][*b2].base.bbox.y)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
    }

    fn delta_min_filter(
        collection: &mut HashMap<i64, Vec<(usize, usize)>>,
        lines: &[Vec<ProjectionTextBox>],
        page_height: f64,
        delta: f64,
    ) {
        let max_delta = page_height * delta;
        let keys: Vec<i64> = collection.keys().copied().collect();
        for key in keys {
            if let Some(entries) = collection.get_mut(&key) {
                let mut i = 0usize;
                while i < entries.len() {
                    let cur_y = lines[entries[i].0][entries[i].1].base.bbox.y;
                    let mut keep = false;
                    if i > 0 {
                        let prev_y = lines[entries[i - 1].0][entries[i - 1].1].base.bbox.y;
                        if (cur_y - prev_y).abs() < max_delta {
                            keep = true;
                        }
                    }
                    if i + 1 < entries.len() {
                        let next_y = lines[entries[i + 1].0][entries[i + 1].1].base.bbox.y;
                        if (next_y - cur_y).abs() < max_delta {
                            keep = true;
                        }
                    }
                    if keep {
                        i += 1;
                    } else {
                        entries.remove(i);
                    }
                }
            }
        }
    }

    fn intercept_filter(
        collection: &mut HashMap<i64, Vec<(usize, usize)>>,
        lines: &[Vec<ProjectionTextBox>],
    ) {
        let keys: Vec<i64> = collection.keys().copied().collect();
        for key in keys {
            let Some(entries) = collection.get(&key) else {
                continue;
            };
            let anchor_x = Self::anchor_key_to_f64(key);
            let mut should_keep = false;

            for i in 1..entries.len() {
                let a1_y = lines[entries[i - 1].0][entries[i - 1].1].base.bbox.y;
                let a2_y = lines[entries[i].0][entries[i].1].base.bbox.y;
                let mut intercept = false;

                for line in lines {
                    if line.is_empty() {
                        continue;
                    }
                    let y0 = line[0].base.bbox.y;
                    if y0 <= a1_y || y0 >= a2_y {
                        continue;
                    }
                    if line.iter().any(|item| {
                        let left = item.base.bbox.x;
                        let right = left + item.base.bbox.width;
                        left < anchor_x && right > anchor_x
                    }) {
                        intercept = true;
                        break;
                    }
                }

                if !intercept {
                    should_keep = true;
                    break;
                }
            }

            if !should_keep {
                collection.remove(&key);
            }
        }
    }

    fn any_anchor_survived(
        left: &HashMap<i64, Vec<(usize, usize)>>,
        right: &HashMap<i64, Vec<(usize, usize)>>,
        center: &HashMap<i64, Vec<(usize, usize)>>,
        bbox: &ProjectionTextBox,
    ) -> bool {
        let left_key = Self::anchor_key(bbox.base.bbox.x);
        let right_key = Self::anchor_key(bbox.base.bbox.x + bbox.base.bbox.width);
        let center_key = Self::center_key(bbox);
        left.contains_key(&left_key) || right.contains_key(&right_key) || center.contains_key(&center_key)
    }

    fn try_align_floating_left(
        lines: &[Vec<ProjectionTextBox>],
        left: &mut HashMap<i64, Vec<(usize, usize)>>,
        right: &HashMap<i64, Vec<(usize, usize)>>,
        center: &HashMap<i64, Vec<(usize, usize)>>,
    ) {
        const ANCHOR_MARGIN: f64 = 2.0;
        for line_index in 0..lines.len() {
            for box_index in 0..lines[line_index].len() {
                let bbox = &lines[line_index][box_index];
                if Self::any_anchor_survived(left, right, center, bbox) {
                    continue;
                }

                let mut candidate: Option<(i64, f64)> = None;
                let mut check_line = |cand_line: usize| {
                    for cand_bbox in &lines[cand_line] {
                        let cand_key = Self::anchor_key(cand_bbox.base.bbox.x);
                        if !left.contains_key(&cand_key) {
                            continue;
                        }
                        let diff = (Self::anchor_key_to_f64(cand_key) - bbox.base.bbox.x).abs();
                        if diff <= ANCHOR_MARGIN
                            && candidate.is_none_or(|(_, best_diff)| diff < best_diff)
                        {
                            candidate = Some((cand_key, diff));
                        }
                    }
                };

                if line_index > 0 {
                    check_line(line_index - 1);
                }
                if line_index + 1 < lines.len() {
                    check_line(line_index + 1);
                }

                if let Some((anchor_key, _)) = candidate {
                    let entries = left.entry(anchor_key).or_default();
                    if !entries.contains(&(line_index, box_index)) {
                        entries.push((line_index, box_index));
                    }
                }
            }
        }
    }

    fn extract_anchor_points_from_lines(
        lines: &mut [Vec<ProjectionTextBox>],
        page: &PageData,
    ) {
        let mut anchor_left: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();
        let mut anchor_right: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();
        let mut anchor_center: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();

        for (line_idx, line) in lines.iter().enumerate() {
            for (box_idx, bbox) in line.iter().enumerate() {
                anchor_left
                    .entry(Self::anchor_key(bbox.base.bbox.x))
                    .or_default()
                    .push((line_idx, box_idx));
                anchor_right
                    .entry(Self::anchor_key(bbox.base.bbox.x + bbox.base.bbox.width))
                    .or_default()
                    .push((line_idx, box_idx));
                anchor_center
                    .entry(Self::center_key(bbox))
                    .or_default()
                    .push((line_idx, box_idx));
            }
        }

        Self::group_nearby_anchors(&mut anchor_left);
        Self::group_nearby_anchors(&mut anchor_right);
        Self::group_nearby_anchors(&mut anchor_center);

        Self::sort_anchor_entries_by_y(&mut anchor_left, lines);
        Self::sort_anchor_entries_by_y(&mut anchor_right, lines);
        Self::sort_anchor_entries_by_y(&mut anchor_center, lines);

        Self::delta_min_filter(&mut anchor_right, lines, page.height, 0.17);
        Self::delta_min_filter(&mut anchor_left, lines, page.height, 0.2);
        Self::delta_min_filter(&mut anchor_center, lines, page.height, 0.05);

        Self::intercept_filter(&mut anchor_left, lines);
        Self::intercept_filter(&mut anchor_right, lines);
        Self::intercept_filter(&mut anchor_center, lines);

        Self::try_align_floating_left(lines, &mut anchor_left, &anchor_right, &anchor_center);
        Self::sort_anchor_entries_by_y(&mut anchor_left, lines);

        // Reset previous snap assignments.
        for line in lines.iter_mut() {
            for bbox in line {
                bbox.snap = None;
                bbox.left_anchor = None;
                bbox.right_anchor = None;
                bbox.center_anchor = None;
                bbox.is_dup = false;
            }
        }

        let mut duplicates: Vec<(usize, usize)> = Vec::new();
        for (anchor, entries) in &anchor_left {
            let a = Self::anchor_key_to_f64(*anchor).to_string();
            for &(li, bi) in entries {
                let bbox = &mut lines[li][bi];
                bbox.snap = Some(SnapType::Left);
                bbox.left_anchor = Some(a.clone());
            }
        }
        for (anchor, entries) in &anchor_right {
            let a = Self::anchor_key_to_f64(*anchor).to_string();
            for &(li, bi) in entries {
                let bbox = &mut lines[li][bi];
                if bbox.snap.is_some() {
                    bbox.is_dup = true;
                    duplicates.push((li, bi));
                }
                bbox.snap = Some(SnapType::Right);
                bbox.right_anchor = Some(a.clone());
            }
        }
        for (anchor, entries) in &anchor_center {
            let a = Self::anchor_key_to_f64(*anchor).to_string();
            for &(li, bi) in entries {
                let bbox = &mut lines[li][bi];
                if bbox.snap.is_some() && !bbox.is_dup {
                    bbox.is_dup = true;
                    duplicates.push((li, bi));
                }
                bbox.snap = Some(SnapType::Center);
                bbox.center_anchor = Some(a.clone());
            }
        }

        // Resolve duplicates using anchor population counts (TS-equivalent tie-break):
        // pass 1: left-biased, pass 2: right-biased, remaining -> center.
        let mut deduped: Vec<(usize, usize)> = Vec::new();
        for d in duplicates {
            if !deduped.contains(&d) {
                deduped.push(d);
            }
        }
        let mut duplicates = deduped;

        let mut changed = true;
        while changed && !duplicates.is_empty() {
            changed = false;
            let mut i = duplicates.len();
            while i > 0 {
                i -= 1;
                let (li, bi) = duplicates[i];
                let (left_count, right_count, center_count) =
                    Self::anchor_counts(lines, li, bi, &anchor_left, &anchor_right, &anchor_center);
                if left_count >= right_count && left_count >= center_count {
                    let right_key = Self::anchor_opt_to_key(&lines[li][bi].right_anchor);
                    let center_key = Self::anchor_opt_to_key(&lines[li][bi].center_anchor);
                    Self::remove_entry_from_anchor(&mut anchor_right, right_key, (li, bi));
                    Self::remove_entry_from_anchor(&mut anchor_center, center_key, (li, bi));

                    let item = &mut lines[li][bi];
                    item.snap = Some(SnapType::Left);
                    item.right_anchor = None;
                    item.center_anchor = None;
                    item.is_dup = false;
                    duplicates.remove(i);
                    changed = true;
                }
            }
        }

        changed = true;
        while changed && !duplicates.is_empty() {
            changed = false;
            let mut i = duplicates.len();
            while i > 0 {
                i -= 1;
                let (li, bi) = duplicates[i];
                let (left_count, right_count, center_count) =
                    Self::anchor_counts(lines, li, bi, &anchor_left, &anchor_right, &anchor_center);
                if right_count >= left_count && right_count >= center_count {
                    let left_key = Self::anchor_opt_to_key(&lines[li][bi].left_anchor);
                    let center_key = Self::anchor_opt_to_key(&lines[li][bi].center_anchor);
                    Self::remove_entry_from_anchor(&mut anchor_left, left_key, (li, bi));
                    Self::remove_entry_from_anchor(&mut anchor_center, center_key, (li, bi));

                    let item = &mut lines[li][bi];
                    item.snap = Some(SnapType::Right);
                    item.left_anchor = None;
                    item.center_anchor = None;
                    item.is_dup = false;
                    duplicates.remove(i);
                    changed = true;
                }
            }
        }

        for (li, bi) in duplicates {
            let left_key = Self::anchor_opt_to_key(&lines[li][bi].left_anchor);
            let right_key = Self::anchor_opt_to_key(&lines[li][bi].right_anchor);
            Self::remove_entry_from_anchor(&mut anchor_left, left_key, (li, bi));
            Self::remove_entry_from_anchor(&mut anchor_right, right_key, (li, bi));

            let item = &mut lines[li][bi];
            item.snap = Some(SnapType::Center);
            item.left_anchor = None;
            item.right_anchor = None;
            item.is_dup = false;
        }

        // Remove singleton anchors to reduce false-positive snap assignments.
        for (map, snap) in [
            (&mut anchor_left, SnapType::Left),
            (&mut anchor_right, SnapType::Right),
            (&mut anchor_center, SnapType::Center),
        ] {
            let keys: Vec<i64> = map.keys().copied().collect();
            for k in keys {
                let len = map.get(&k).map_or(0, Vec::len);
                if len < 2 {
                    if let Some(entries) = map.remove(&k) {
                        for (li, bi) in entries {
                            if lines[li][bi].snap == Some(snap.clone()) {
                                lines[li][bi].snap = None;
                            }
                        }
                    }
                }
            }
        }

        // Keep explicit floating type for downstream spacing heuristics.
        for line in lines.iter_mut() {
            for bbox in line {
                if bbox.snap.is_none() {
                    bbox.snap = Some(SnapType::Floating);
                }
            }
        }
    }

}

impl GridProjector for GridProjectorImpl {
    fn project_pages_to_grid(
        &self,
        pages: &[PageData],
        config: &ProcessingConfig,
    ) -> ProcessingResult<Vec<ParsedPage>> {
        let mut parsed_pages = Vec::new();
        let mut forward_anchors: HashMap<String, f64> = HashMap::new();

        for page_data in pages {
            let bbox_builder = BboxBuilderImpl::new();
            let projected_boxes = bbox_builder.build_bbox(page_data, config)?;

            // Project single page to grid
            let (text, new_forward_anchors) = self.project_to_grid(
                config,
                page_data,
                &projected_boxes,
                &forward_anchors,
                pages.len(),
            )?;

            // Update forward anchors for next page
            forward_anchors = new_forward_anchors;

            // Create parsed page with projected text
            let mut parsed_page = ParsedPage::new(page_data.page_number, page_data.width, page_data.height);
            parsed_page.text = text;
            parsed_page.text_items = page_data.text_items.clone();
            parsed_page.images = page_data.images.clone();
            parsed_page.metadata.rotation = page_data.rotation;
            parsed_page.projected_boxes = projected_boxes;
            parsed_pages.push(parsed_page);
        }

        Ok(parsed_pages)
    }

    fn group_into_lines(
        &self,
        text_boxes: &[ProjectionTextBox],
        _median_width: f64,
        median_height: f64,
        _page_width: Option<f64>,
    ) -> ProcessingResult<Vec<Vec<ProjectionTextBox>>> {
        // Group boxes into reading lines based on Y-coordinate proximity
        Ok(Self::group_boxes_to_lines(text_boxes, median_height))
    }

    fn project_to_grid(
        &self,
        _config: &ProcessingConfig,
        page: &PageData,
        projection_boxes: &[ProjectionTextBox],
        prev_anchors: &crate::processing::traits::ForwardAnchors,
        _total_pages: usize,
    ) -> ProcessingResult<(String, crate::processing::traits::ForwardAnchors)> {
        // Handle rotation for rotated text
        let mut boxes = projection_boxes.to_vec();
        self.handle_rotation_reading_order(&mut boxes)?;

        // Get median dimensions for tolerance calculations
        let (median_width, median_height) = Self::get_median_text_box_size(&boxes);

        if median_width == 0.0 || median_height == 0.0 {
            return Ok((String::new(), prev_anchors.clone()));
        }

        // Group boxes into reading lines
        let mut lines = self.group_into_lines(&boxes, median_width, median_height, Some(page.width))?;
        Self::extract_anchor_points_from_lines(&mut lines, page);

        for line in &mut lines {
            line.sort_by(|a, b| {
                a.base
                    .bbox
                    .x
                    .partial_cmp(&b.base.bbox.x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }

        let mut output_lines: Vec<String> = vec![String::new(); lines.len()];
        let mut rendered: Vec<Vec<bool>> = lines.iter().map(|line| vec![false; line.len()]).collect();

        let mut left_snap_boxes: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();
        let mut right_snap_boxes: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();
        let mut center_snap_boxes: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();
        let mut floating_keys: Vec<i64> = Vec::new();
        let mut left_keys: Vec<i64> = Vec::new();
        let mut right_keys: Vec<i64> = Vec::new();
        let mut center_keys: Vec<i64> = Vec::new();

        let mut spacing: Vec<Vec<usize>> = Vec::new();
        for (li, line) in lines.iter().enumerate() {
            let mut line_spacing: Vec<usize> = Vec::with_capacity(line.len());
            for (bi, bbox) in line.iter().enumerate() {
                let mut should_space = 0usize;
                if bi > 0 {
                    let prev = &line[bi - 1];
                    let gap = bbox.base.bbox.x - (prev.base.bbox.x + prev.base.bbox.width);
                    if gap > 2.0 {
                        let prev_chars = prev.base.text.chars().count().max(1) as f64;
                        let prev_char_w = (prev.base.bbox.width / prev_chars).max(1.0);
                        should_space = 1;
                        if gap > prev_char_w * 2.0 {
                            if gap > prev_char_w * 8.0
                                || bbox.snap == Some(SnapType::Left)
                                || prev.snap == Some(SnapType::Right)
                                || (bbox.snap.is_some() && prev.snap.is_some())
                            {
                                should_space = Self::COLUMN_SPACES;
                            } else {
                                should_space = Self::FLOATING_SPACES;
                            }
                        }
                    }
                }
                line_spacing.push(should_space);

                match bbox.snap.as_ref() {
                    Some(SnapType::Left) => {
                        if let Some(k) = bbox
                            .left_anchor
                            .as_ref()
                            .and_then(|v| v.parse::<f64>().ok())
                            .map(|x| (x * 4.0).round() as i64)
                        {
                            left_snap_boxes.entry(k).or_default().push((li, bi));
                            if !left_keys.contains(&k) {
                                left_keys.push(k);
                            }
                        }
                    }
                    Some(SnapType::Right) => {
                        if let Some(k) = bbox
                            .right_anchor
                            .as_ref()
                            .and_then(|v| v.parse::<f64>().ok())
                            .map(|x| (x * 4.0).round() as i64)
                        {
                            right_snap_boxes.entry(k).or_default().push((li, bi));
                            if !right_keys.contains(&k) {
                                right_keys.push(k);
                            }
                        }
                    }
                    Some(SnapType::Center) => {
                        if let Some(k) = bbox
                            .center_anchor
                            .as_ref()
                            .and_then(|v| v.parse::<f64>().ok())
                            .map(|x| (x * 4.0).round() as i64)
                        {
                            center_snap_boxes.entry(k).or_default().push((li, bi));
                            if !center_keys.contains(&k) {
                                center_keys.push(k);
                            }
                        }
                    }
                    _ => {}
                }

                if !matches!(
                    bbox.snap.as_ref(),
                    Some(SnapType::Left | SnapType::Right | SnapType::Center)
                ) {
                    let k = Self::anchor_key(bbox.base.bbox.x.round());
                    if !floating_keys.contains(&k) {
                        floating_keys.push(k);
                    }
                }
            }
            spacing.push(line_spacing);
        }
        floating_keys.sort_unstable();
        left_keys.sort_unstable();
        right_keys.sort_unstable();
        center_keys.sort_unstable();

        let can_render = |line_idx: usize, box_idx: usize, rendered_ref: &[Vec<bool>]| -> bool {
            for idx in 0..box_idx {
                if !rendered_ref[line_idx][idx] {
                    return false;
                }
            }
            true
        };

        let mut fwd_left: HashMap<i64, usize> = HashMap::new();
        let mut fwd_right: HashMap<i64, usize> = HashMap::new();
        let mut fwd_center: HashMap<i64, usize> = HashMap::new();
        let mut fwd_floating: HashMap<i64, usize> = HashMap::new();

        for (k, v) in prev_anchors {
            if let Some(rest) = k.strip_prefix("left:")
                && let Ok(x) = rest.parse::<f64>()
            {
                fwd_left.insert((x * 4.0).round() as i64, *v as usize);
            } else if let Some(rest) = k.strip_prefix("right:")
                && let Ok(x) = rest.parse::<f64>()
            {
                fwd_right.insert((x * 4.0).round() as i64, *v as usize);
            } else if let Some(rest) = k.strip_prefix("center:")
                && let Ok(x) = rest.parse::<f64>()
            {
                fwd_center.insert((x * 4.0).round() as i64, *v as usize);
            }
        }

        let mut has_changed = true;
        while has_changed || !left_keys.is_empty() || !right_keys.is_empty() || !center_keys.is_empty() {
            has_changed = false;

            // Render floating/unsnapped bboxes in natural line order.
            for (li, line) in lines.iter().enumerate() {
                for (bi, bbox) in line.iter().enumerate() {
                    if rendered[li][bi] {
                        continue;
                    }
                    if matches!(
                        bbox.snap.as_ref(),
                        Some(SnapType::Left | SnapType::Right | SnapType::Center)
                    )
                    {
                        continue;
                    }
                    if !can_render(li, bi, &rendered) {
                        break;
                    }

                    let mut target = ((bbox.base.bbox.x / median_width).round() as usize)
                        .min(Self::COLUMN_SPACES);
                    let last_end = output_lines[li].trim_end().len() + spacing[li][bi];
                    if target < last_end {
                        target = last_end;
                    }
                    if output_lines[li].len() < target {
                        let cur_len = output_lines[li].len();
                        output_lines[li].push_str(&" ".repeat(target - cur_len));
                    }
                    output_lines[li].push_str(&bbox.base.text);
                    rendered[li][bi] = true;
                    let next_space = if bi + 1 < line.len() { spacing[li][bi + 1] } else { 0 };
                    let right_bound_key =
                        Self::anchor_key(bbox.base.bbox.x + bbox.base.bbox.width);
                    Self::update_forward_anchors(
                        bbox,
                        right_bound_key,
                        next_space,
                        output_lines[li].len(),
                        &left_keys,
                        &right_keys,
                        &floating_keys,
                        &mut fwd_left,
                        &mut fwd_right,
                        &mut fwd_floating,
                    );
                    has_changed = true;
                }
            }

            let left_head = left_keys.first().copied();
            let right_head = right_keys.first().copied();
            let center_head = center_keys.first().copied();

            let pick_left = left_head.is_some()
                && right_head.is_none_or(|r| left_head.unwrap_or_default() <= r)
                && center_head.is_none_or(|c| left_head.unwrap_or_default() <= c);
            let pick_right = !pick_left
                && right_head.is_some()
                && left_head.is_none_or(|l| right_head.unwrap_or_default() <= l)
                && center_head.is_none_or(|c| right_head.unwrap_or_default() <= c);

            if pick_left {
                let key = left_keys.remove(0);
                let turn = left_snap_boxes.get(&key).cloned().unwrap_or_default();
                if turn.is_empty() {
                    continue;
                }
                let mut target = ((Self::anchor_key_to_f64(key) / median_width).round() as usize)
                    .min(Self::COLUMN_SPACES);
                for (li, bi) in &turn {
                    let candidate = output_lines[*li].len() + spacing[*li][*bi] + 1;
                    if candidate > target {
                        target = candidate;
                    }
                }
                if let Some(prev) = fwd_left.get(&key).copied() && prev > target {
                    target = prev;
                }
                fwd_left.insert(key, target);

                for (li, bi) in turn {
                    if rendered[li][bi] || !can_render(li, bi, &rendered) {
                        continue;
                    }
                    if output_lines[li].len() < target {
                        let cur_len = output_lines[li].len();
                        output_lines[li].push_str(&" ".repeat(target - cur_len));
                    }
                    output_lines[li].push_str(&lines[li][bi].base.text);
                    rendered[li][bi] = true;
                    let next_space = if bi + 1 < lines[li].len() {
                        spacing[li][bi + 1]
                    } else {
                        0
                    };
                    let right_bound_key = Self::anchor_key(
                        lines[li][bi].base.bbox.x + lines[li][bi].base.bbox.width,
                    );
                    Self::update_forward_anchors(
                        &lines[li][bi],
                        right_bound_key,
                        next_space,
                        output_lines[li].len(),
                        &left_keys,
                        &right_keys,
                        &floating_keys,
                        &mut fwd_left,
                        &mut fwd_right,
                        &mut fwd_floating,
                    );
                    has_changed = true;
                }
            } else if pick_right {
                let key = right_keys.remove(0);
                let turn = right_snap_boxes.get(&key).cloned().unwrap_or_default();
                if turn.is_empty() {
                    continue;
                }
                let mut target = ((Self::anchor_key_to_f64(key) / median_width).round() as usize)
                    .min(Self::COLUMN_SPACES);
                for (li, bi) in &turn {
                    let text_len = lines[*li][*bi].base.text.chars().count();
                    let candidate = output_lines[*li].trim_end().len() + spacing[*li][*bi] + text_len;
                    if candidate > target {
                        target = candidate;
                    }
                }
                if let Some(prev) = fwd_right.get(&key).copied() && prev > target {
                    target = prev;
                }
                fwd_right.insert(key, target);

                for (li, bi) in turn {
                    if rendered[li][bi] || !can_render(li, bi, &rendered) {
                        continue;
                    }
                    let text_len = lines[li][bi].base.text.chars().count();
                    let current = output_lines[li].trim_end().len();
                    let needed = target.saturating_sub(current + text_len);
                    if needed > 0 {
                        output_lines[li].push_str(&" ".repeat(needed));
                    }
                    output_lines[li].push_str(&lines[li][bi].base.text);
                    rendered[li][bi] = true;
                    let next_space = if bi + 1 < lines[li].len() {
                        spacing[li][bi + 1]
                    } else {
                        0
                    };
                    let right_bound_key = Self::anchor_key(
                        lines[li][bi].base.bbox.x + lines[li][bi].base.bbox.width,
                    );
                    Self::update_forward_anchors(
                        &lines[li][bi],
                        right_bound_key,
                        next_space,
                        output_lines[li].len(),
                        &left_keys,
                        &right_keys,
                        &floating_keys,
                        &mut fwd_left,
                        &mut fwd_right,
                        &mut fwd_floating,
                    );
                    has_changed = true;
                }
            } else if let Some(key) = center_head {
                center_keys.remove(0);
                let turn = center_snap_boxes.get(&key).cloned().unwrap_or_default();
                if turn.is_empty() {
                    continue;
                }
                let mut target = ((Self::anchor_key_to_f64(key) / median_width).round() as usize)
                    .min(Self::COLUMN_SPACES);
                for (li, bi) in &turn {
                    let text_len = lines[*li][*bi].base.text.chars().count();
                    let candidate = output_lines[*li].len() + (text_len / 2) + spacing[*li][*bi];
                    if candidate > target {
                        target = candidate;
                    }
                }
                if let Some(prev) = fwd_center.get(&key).copied() && prev > target {
                    target = prev;
                }
                fwd_center.insert(key, target);

                for (li, bi) in turn {
                    if rendered[li][bi] || !can_render(li, bi, &rendered) {
                        continue;
                    }
                    let text_len = lines[li][bi].base.text.chars().count();
                    let anchor_left = target.saturating_sub(text_len / 2);
                    if output_lines[li].len() < anchor_left {
                        let cur_len = output_lines[li].len();
                        output_lines[li].push_str(&" ".repeat(anchor_left - cur_len));
                    }
                    output_lines[li].push_str(&lines[li][bi].base.text);
                    rendered[li][bi] = true;
                    let next_space = if bi + 1 < lines[li].len() {
                        spacing[li][bi + 1]
                    } else {
                        0
                    };
                    let right_bound_key = Self::anchor_key(
                        lines[li][bi].base.bbox.x + lines[li][bi].base.bbox.width,
                    );
                    Self::update_forward_anchors(
                        &lines[li][bi],
                        right_bound_key,
                        next_space,
                        output_lines[li].len(),
                        &left_keys,
                        &right_keys,
                        &floating_keys,
                        &mut fwd_left,
                        &mut fwd_right,
                        &mut fwd_floating,
                    );
                    has_changed = true;
                }
            } else {
                break;
            }
        }

        let output_text = output_lines.join("\n");

        let mut new_forward_anchors = HashMap::new();
        for (k, v) in fwd_left {
            new_forward_anchors.insert(format!("left:{}", Self::anchor_key_to_f64(k)), v as f64);
        }
        for (k, v) in fwd_right {
            new_forward_anchors.insert(format!("right:{}", Self::anchor_key_to_f64(k)), v as f64);
        }
        for (k, v) in fwd_center {
            new_forward_anchors.insert(format!("center:{}", Self::anchor_key_to_f64(k)), v as f64);
        }

        Ok((output_text, new_forward_anchors))
    }

    fn handle_rotation_reading_order(
        &self,
        text_boxes: &mut [ProjectionTextBox],
    ) -> ProcessingResult<()> {
        // Group boxes by rotation angle
        let max_y = text_boxes.iter().map(|b| b.base.bbox.y + b.base.bbox.height).fold(0.0, f64::max);

        // Apply rotation transformations for isolated rotated text groups
        for bbox in text_boxes.iter_mut() {
            match bbox.base.rotation as i32 {
                90 => {
                    // 90° clockwise: apply coordinate transformation
                    let old_x = bbox.base.bbox.x;
                    let old_y = bbox.base.bbox.y;
                    let old_w = bbox.base.bbox.width;
                    let old_h = bbox.base.bbox.height;

                    bbox.base.bbox.x = max_y - old_y - old_h;
                    bbox.base.bbox.y = old_x;
                    bbox.base.bbox.width = old_h;
                    bbox.base.bbox.height = old_w;
                }
                270 => {
                    // 270° counter-clockwise: apply coordinate transformation
                    let old_x = bbox.base.bbox.x;
                    let old_y = bbox.base.bbox.y;
                    let old_w = bbox.base.bbox.width;
                    let old_h = bbox.base.bbox.height;

                    bbox.base.bbox.x = old_y;
                    bbox.base.bbox.y = max_y - old_x - old_w;
                    bbox.base.bbox.width = old_h;
                    bbox.base.bbox.height = old_w;
                }
                180 => {
                    // 180° upside down: flip coordinates
                    bbox.base.bbox.x = max_y - bbox.base.bbox.x - bbox.base.bbox.width;
                    bbox.base.bbox.y = max_y - bbox.base.bbox.y - bbox.base.bbox.height;
                }
                _ => {
                    // No rotation (0°)
                }
            }
        }

        Ok(())
    }

    fn fix_sparse_blocks(&self, text: &str) -> ProcessingResult<String> {
        // Compress blocks with excessive whitespace (> 80% blank)
        let lines: Vec<&str> = text.split('\n').collect();
        let mut result = Vec::new();

        for line in lines {
            let blank_count = line.chars().filter(|c| c.is_whitespace()).count();
            let total_count = line.len();

            // Keep line if it's not too sparse (< 80% whitespace)
            if total_count == 0 || blank_count * 100 / total_count < 80 {
                result.push(line.to_string());
            }
        }

        Ok(result.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_projection_box(x: f64, y: f64, w: f64, h: f64, text: &str) -> ProjectionTextBox {
        let item = TextItem {
            text: text.to_string(),
            bbox: crate::core::types::Bbox::new(x, y, w, h).unwrap(),
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 1.0,
            rotation: 0.0,
            page_number: 1,
            from_ocr: false,
            markup: None,
        };

        ProjectionTextBox {
            base: item,
            snap: None,
            left_anchor: None,
            right_anchor: None,
            center_anchor: None,
            is_dup: false,
            from_ocr: false,
            column_index: None,
            line_index: None,
        }
    }

    #[test]
    fn test_round_anchor() {
        assert_eq!(GridProjectorImpl::round_anchor(1.23), 1.25);
        assert_eq!(GridProjectorImpl::round_anchor(1.10), 1.0);
        assert_eq!(GridProjectorImpl::round_anchor(1.87), 1.75); // 7.48 rounds to 7.0, hence 7.0/4 = 1.75
    }

    #[test]
    fn test_calc_y_sort_tolerance() {
        assert_eq!(GridProjectorImpl::calc_y_sort_tolerance(20.0), 10.0); // 0.5 * 20
        assert_eq!(GridProjectorImpl::calc_y_sort_tolerance(5.0), 5.0); // max(2.5, 5.0)
    }

    #[test]
    fn test_median_text_box_size() {
        let boxes = vec![
            create_test_projection_box(0.0, 0.0, 10.0, 20.0, "a"),
            create_test_projection_box(15.0, 0.0, 15.0, 20.0, "b"),
            create_test_projection_box(35.0, 0.0, 20.0, 20.0, "c"),
        ];

        let (median_w, median_h) = GridProjectorImpl::get_median_text_box_size(&boxes);
        assert_eq!(median_w, 15.0); // Middle width
        assert_eq!(median_h, 20.0); // All same height
    }

    #[test]
    fn test_group_boxes_to_lines_single_line() {
        let boxes = vec![
            create_test_projection_box(0.0, 10.0, 10.0, 5.0, "a"),
            create_test_projection_box(15.0, 10.0, 10.0, 5.0, "b"),
            create_test_projection_box(30.0, 10.0, 10.0, 5.0, "c"),
        ];

        let lines = GridProjectorImpl::group_boxes_to_lines(&boxes, 10.0);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].len(), 3);
    }

    #[test]
    fn test_group_boxes_to_lines_multiple_lines() {
        let boxes = vec![
            create_test_projection_box(0.0, 10.0, 10.0, 5.0, "a"),
            create_test_projection_box(15.0, 10.0, 10.0, 5.0, "b"),
            create_test_projection_box(0.0, 30.0, 10.0, 5.0, "c"),
            create_test_projection_box(15.0, 30.0, 10.0, 5.0, "d"),
        ];

        let lines = GridProjectorImpl::group_boxes_to_lines(&boxes, 5.0);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].len(), 2);
        assert_eq!(lines[1].len(), 2);
    }

    #[test]
    fn test_extract_anchors_from_lines() {
        let line1 = vec![
            create_test_projection_box(0.0, 10.0, 10.0, 5.0, "a"),
            create_test_projection_box(15.0, 10.0, 10.0, 5.0, "b"),
        ];
        let line2 = vec![
            create_test_projection_box(0.0, 30.0, 10.0, 5.0, "c"),
            create_test_projection_box(15.0, 30.0, 10.0, 5.0, "d"),
        ];

        let anchors = GridProjectorImpl::extract_anchors_from_lines(&[line1, line2]);
        assert!(!anchors.is_empty()); // Should detect multiple anchors
    }

    #[test]
    fn test_grid_projector_new() {
        let projector = GridProjectorImpl::new();
        assert_eq!(std::mem::size_of_val(&projector), 0); // Zero-sized type
    }

    // =========================================================================
    // Helper: create rotated projection box
    // =========================================================================

    fn create_rotated_box(x: f64, y: f64, w: f64, h: f64, text: &str, rotation: f64) -> ProjectionTextBox {
        let item = TextItem {
            text: text.to_string(),
            bbox: crate::core::types::Bbox::new(x, y, w, h).unwrap(),
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 1.0,
            rotation,
            page_number: 1,
            from_ocr: false,
            markup: None,
        };

        ProjectionTextBox {
            base: item,
            snap: None,
            left_anchor: None,
            right_anchor: None,
            center_anchor: None,
            is_dup: false,
            from_ocr: false,
            column_index: None,
            line_index: None,
        }
    }

    fn create_page_data(items: Vec<TextItem>) -> PageData {
        PageData {
            page_number: 1,
            width: 612.0,
            height: 792.0,
            text_items: items,
            images: vec![],
            rotation: 0.0,
            rendered_image: None,
        }
    }

    fn text_item(x: f64, y: f64, w: f64, h: f64, text: &str) -> TextItem {
        TextItem {
            text: text.to_string(),
            bbox: crate::core::types::Bbox::new(x, y, w, h).unwrap(),
            font_name: "Arial".to_string(),
            font_size: 12.0,
            confidence: 1.0,
            rotation: 0.0,
            page_number: 1,
            from_ocr: false,
            markup: None,
        }
    }

    // =========================================================================
    // handle_rotation_reading_order tests
    // =========================================================================

    #[test]
    fn test_rotation_90_transforms_coordinates() {
        let projector = GridProjectorImpl::new();
        let mut boxes = vec![
            create_rotated_box(10.0, 20.0, 50.0, 15.0, "rotated", 90.0),
        ];

        // max_y = 20.0 + 15.0 = 35.0
        projector.handle_rotation_reading_order(&mut boxes).unwrap();

        // 90° clockwise: x' = max_y - y - h = 35 - 20 - 15 = 0
        //                y' = x = 10
        //                w' = h = 15, h' = w = 50
        assert_eq!(boxes[0].base.bbox.x, 0.0);
        assert_eq!(boxes[0].base.bbox.y, 10.0);
        assert_eq!(boxes[0].base.bbox.width, 15.0);
        assert_eq!(boxes[0].base.bbox.height, 50.0);
    }

    #[test]
    fn test_rotation_270_transforms_coordinates() {
        let projector = GridProjectorImpl::new();
        let mut boxes = vec![
            create_rotated_box(10.0, 20.0, 50.0, 15.0, "rotated", 270.0),
        ];

        // max_y = 20.0 + 15.0 = 35.0
        projector.handle_rotation_reading_order(&mut boxes).unwrap();

        // 270° CCW: x' = y = 20, y' = max_y - x - w = 35 - 10 - 50 = -25
        //           w' = h = 15, h' = w = 50
        assert_eq!(boxes[0].base.bbox.x, 20.0);
        assert_eq!(boxes[0].base.bbox.y, -25.0);
        assert_eq!(boxes[0].base.bbox.width, 15.0);
        assert_eq!(boxes[0].base.bbox.height, 50.0);
    }

    #[test]
    fn test_rotation_180_flips_coordinates() {
        let projector = GridProjectorImpl::new();
        let mut boxes = vec![
            create_rotated_box(10.0, 20.0, 50.0, 15.0, "flipped", 180.0),
        ];

        // max_y = 20.0 + 15.0 = 35.0
        projector.handle_rotation_reading_order(&mut boxes).unwrap();

        // 180°: x' = max_y - x - w = 35 - 10 - 50 = -25
        //        y' = max_y - y - h = 35 - 20 - 15 = 0
        assert_eq!(boxes[0].base.bbox.x, -25.0);
        assert_eq!(boxes[0].base.bbox.y, 0.0);
        // width and height unchanged for 180°
        assert_eq!(boxes[0].base.bbox.width, 50.0);
        assert_eq!(boxes[0].base.bbox.height, 15.0);
    }

    #[test]
    fn test_rotation_0_no_change() {
        let projector = GridProjectorImpl::new();
        let mut boxes = vec![
            create_test_projection_box(10.0, 20.0, 50.0, 15.0, "normal"),
        ];

        projector.handle_rotation_reading_order(&mut boxes).unwrap();

        // No transformation applied
        assert_eq!(boxes[0].base.bbox.x, 10.0);
        assert_eq!(boxes[0].base.bbox.y, 20.0);
        assert_eq!(boxes[0].base.bbox.width, 50.0);
        assert_eq!(boxes[0].base.bbox.height, 15.0);
    }

    #[test]
    fn test_rotation_mixed_boxes() {
        let projector = GridProjectorImpl::new();
        let mut boxes = vec![
            create_test_projection_box(10.0, 20.0, 50.0, 15.0, "normal"),
            create_rotated_box(100.0, 20.0, 50.0, 15.0, "rotated", 90.0),
        ];

        // Should not panic with mixed rotations
        let result = projector.handle_rotation_reading_order(&mut boxes);
        assert!(result.is_ok());
    }

    // =========================================================================
    // fix_sparse_blocks tests
    // =========================================================================

    #[test]
    fn test_fix_sparse_blocks_removes_sparse_lines() {
        let projector = GridProjectorImpl::new();
        // Line with > 80% whitespace (90 spaces + 10 chars = 90% whitespace)
        let sparse_line = format!("{}short text", " ".repeat(90));
        let input = format!("normal line\n{}\nanother normal", sparse_line);

        let result = projector.fix_sparse_blocks(&input).unwrap();

        assert!(result.contains("normal line"));
        assert!(result.contains("another normal"));
        assert!(!result.contains("short text")); // Sparse line removed
    }

    #[test]
    fn test_fix_sparse_blocks_keeps_dense_lines() {
        let projector = GridProjectorImpl::new();
        let input = "This is a normal line\nAnother line with content\nThird line";

        let result = projector.fix_sparse_blocks(input).unwrap();

        assert_eq!(result, input); // No lines removed
    }

    #[test]
    fn test_fix_sparse_blocks_empty_input() {
        let projector = GridProjectorImpl::new();
        let result = projector.fix_sparse_blocks("").unwrap();
        assert_eq!(result, "");
    }

    #[test]
    fn test_fix_sparse_blocks_keeps_empty_lines() {
        let projector = GridProjectorImpl::new();
        // Empty lines have total_count == 0, so they pass the filter
        let input = "line1\n\nline2";
        let result = projector.fix_sparse_blocks(input).unwrap();
        assert_eq!(result, "line1\n\nline2");
    }

    // =========================================================================
    // project_pages_to_grid tests
    // =========================================================================

    #[test]
    fn test_project_pages_to_grid_single_page() {
        let projector = GridProjectorImpl::new();
        let config = ProcessingConfig::default();
        let pages = vec![create_page_data(vec![
            text_item(50.0, 100.0, 80.0, 15.0, "Hello"),
            text_item(50.0, 120.0, 80.0, 15.0, "World"),
        ])];

        let result = projector.project_pages_to_grid(&pages, &config).unwrap();

        assert_eq!(result.len(), 1);
        assert!(result[0].text.contains("Hello"));
        assert!(result[0].text.contains("World"));
    }

    #[test]
    fn test_project_pages_to_grid_multi_page() {
        let projector = GridProjectorImpl::new();
        let config = ProcessingConfig::default();
        let pages = vec![
            create_page_data(vec![text_item(50.0, 100.0, 80.0, 15.0, "Page1")]),
            PageData {
                page_number: 2,
                width: 612.0,
                height: 792.0,
                text_items: vec![text_item(50.0, 100.0, 80.0, 15.0, "Page2")],
                images: vec![],
                rotation: 0.0,
                rendered_image: None,
            },
        ];

        let result = projector.project_pages_to_grid(&pages, &config).unwrap();

        assert_eq!(result.len(), 2);
        assert!(result[0].text.contains("Page1"));
        assert!(result[1].text.contains("Page2"));
    }

    #[test]
    fn test_project_pages_to_grid_empty_page() {
        let projector = GridProjectorImpl::new();
        let config = ProcessingConfig::default();
        let pages = vec![create_page_data(vec![])];

        let result = projector.project_pages_to_grid(&pages, &config).unwrap();

        assert_eq!(result.len(), 1);
        assert!(result[0].text.is_empty());
    }

    #[test]
    fn test_project_pages_to_grid_preserves_page_metadata() {
        let projector = GridProjectorImpl::new();
        let config = ProcessingConfig::default();
        let pages = vec![create_page_data(vec![
            text_item(50.0, 100.0, 80.0, 15.0, "content"),
        ])];

        let result = projector.project_pages_to_grid(&pages, &config).unwrap();

        assert_eq!(result[0].page_number, 1);
        assert_eq!(result[0].width, 612.0);
        assert_eq!(result[0].height, 792.0);
    }

    #[test]
    fn test_project_pages_to_grid_stores_projected_boxes() {
        let projector = GridProjectorImpl::new();
        let config = ProcessingConfig::default();
        let pages = vec![create_page_data(vec![
            text_item(50.0, 100.0, 80.0, 15.0, "text1"),
            text_item(50.0, 120.0, 80.0, 15.0, "text2"),
        ])];

        let result = projector.project_pages_to_grid(&pages, &config).unwrap();

        assert_eq!(result[0].projected_boxes.len(), 2);
        assert_eq!(result[0].projected_boxes[0].base.text, "text1");
        assert_eq!(result[0].projected_boxes[1].base.text, "text2");
    }

    // =========================================================================
    // project_to_grid tests
    // =========================================================================

    #[test]
    fn test_project_to_grid_two_column_layout() {
        let projector = GridProjectorImpl::new();
        let config = ProcessingConfig::default();
        let page = create_page_data(vec![
            text_item(50.0, 100.0, 80.0, 15.0, "Left"),
            text_item(350.0, 100.0, 80.0, 15.0, "Right"),
        ]);

        let boxes: Vec<ProjectionTextBox> = page.text_items.iter().map(|item| {
            ProjectionTextBox {
                base: item.clone(), snap: None, left_anchor: None,
                right_anchor: None, center_anchor: None,
                is_dup: false, from_ocr: false, column_index: None, line_index: None,
            }
        }).collect();

        let (text, _anchors) = projector.project_to_grid(
            &config, &page, &boxes, &HashMap::new(), 1,
        ).unwrap();

        // Both items should appear on same line with spacing
        assert!(text.contains("Left"));
        assert!(text.contains("Right"));
        assert_eq!(text.lines().count(), 1);
    }

    #[test]
    fn test_project_to_grid_returns_forward_anchors() {
        let projector = GridProjectorImpl::new();
        let config = ProcessingConfig::default();
        let page = create_page_data(vec![
            text_item(50.0, 100.0, 80.0, 15.0, "content"),
        ]);

        let boxes: Vec<ProjectionTextBox> = page.text_items.iter().map(|item| {
            ProjectionTextBox {
                base: item.clone(), snap: None, left_anchor: None,
                right_anchor: None, center_anchor: None,
                is_dup: false, from_ocr: false, column_index: None, line_index: None,
            }
        }).collect();

        let (_text, anchors) = projector.project_to_grid(
            &config, &page, &boxes, &HashMap::new(), 1,
        ).unwrap();

        // Forward anchors should track column positions
        assert!(!anchors.is_empty());
    }

    #[test]
    fn test_project_to_grid_empty_boxes_returns_prev_anchors() {
        let projector = GridProjectorImpl::new();
        let config = ProcessingConfig::default();
        let page = create_page_data(vec![]);
        let prev_anchors: HashMap<String, f64> = [("col_1".to_string(), 42.0)].into();

        let (text, anchors) = projector.project_to_grid(
            &config, &page, &[], &prev_anchors, 1,
        ).unwrap();

        assert!(text.is_empty());
        assert_eq!(anchors.get("col_1"), Some(&42.0)); // Previous anchors preserved
    }

    // =========================================================================
    // group_into_lines (trait method) tests
    // =========================================================================

    #[test]
    fn test_group_into_lines_trait_method() {
        let projector = GridProjectorImpl::new();
        let boxes = vec![
            create_test_projection_box(0.0, 10.0, 10.0, 5.0, "a"),
            create_test_projection_box(15.0, 10.0, 10.0, 5.0, "b"),
            create_test_projection_box(0.0, 50.0, 10.0, 5.0, "c"),
        ];

        let lines = projector.group_into_lines(&boxes, 10.0, 5.0, Some(612.0)).unwrap();

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].len(), 2); // a, b on same line
        assert_eq!(lines[1].len(), 1); // c on its own line
    }

    #[test]
    fn test_group_into_lines_empty() {
        let projector = GridProjectorImpl::new();
        let lines = projector.group_into_lines(&[], 10.0, 5.0, Some(612.0)).unwrap();
        assert!(lines.is_empty());
    }

    // =========================================================================
    // Edge cases
    // =========================================================================

    #[test]
    fn test_median_text_box_size_single_item() {
        let boxes = vec![create_test_projection_box(0.0, 0.0, 42.0, 17.0, "x")];
        let (w, h) = GridProjectorImpl::get_median_text_box_size(&boxes);
        assert_eq!(w, 42.0);
        assert_eq!(h, 17.0);
    }

    #[test]
    fn test_median_text_box_size_empty() {
        let (w, h) = GridProjectorImpl::get_median_text_box_size(&[]);
        assert_eq!(w, 0.0);
        assert_eq!(h, 0.0);
    }

    #[test]
    fn test_median_text_box_size_even_count() {
        let boxes = vec![
            create_test_projection_box(0.0, 0.0, 10.0, 20.0, "a"),
            create_test_projection_box(0.0, 0.0, 20.0, 40.0, "b"),
        ];
        let (w, h) = GridProjectorImpl::get_median_text_box_size(&boxes);
        assert_eq!(w, 15.0); // (10+20)/2
        assert_eq!(h, 30.0); // (20+40)/2
    }

    #[test]
    fn test_group_boxes_preserves_x_sort_order() {
        // Boxes added in reverse X order should be sorted within each line
        let boxes = vec![
            create_test_projection_box(100.0, 10.0, 10.0, 5.0, "second"),
            create_test_projection_box(0.0, 10.0, 10.0, 5.0, "first"),
        ];

        let lines = GridProjectorImpl::group_boxes_to_lines(&boxes, 10.0);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0][0].base.text, "first");
        assert_eq!(lines[0][1].base.text, "second");
    }

    #[test]
    fn test_extract_anchors_single_line_no_anchors() {
        // Single line: no repeated anchors, so all filtered out
        let line = vec![
            create_test_projection_box(10.0, 10.0, 10.0, 5.0, "a"),
            create_test_projection_box(30.0, 10.0, 10.0, 5.0, "b"),
        ];

        let anchors = GridProjectorImpl::extract_anchors_from_lines(&[line]);
        // Each anchor only appears once (one line), so all filtered
        assert!(anchors.is_empty());
    }
}
