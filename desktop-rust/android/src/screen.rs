use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, Read};

pub fn row_hashes(
    mut input: impl Read,
    width: usize,
    height: usize,
    stride: usize,
) -> io::Result<Vec<i64>> {
    if width == 0
        || height == 0
        || height > 1_000_000
        || stride > 16 * 1024 * 1024
        || width > stride / 4
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid screenshot dimensions",
        ));
    }
    // Ignore the fading scroll indicator at the right edge. No pixels leave the local pipe.
    let count = ((width as f64 * 0.93).round_ties_even() as usize).max(1) * 4;
    let mut row = vec![0u8; stride];
    let mut result = Vec::with_capacity(height);
    for _ in 0..height {
        input.read_exact(&mut row)?;
        let mut hash = 0xcbf29ce484222325_u64;
        for &byte in &row[..count] {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
        result.push(hash as i64);
    }
    Ok(result)
}

pub fn fixed_bottom(frames: &[Vec<i64>]) -> Result<usize, &'static str> {
    let height = frames.first().ok_or("No screenshots")?.len();
    if frames.iter().any(|frame| frame.len() != height) {
        return Err("Screenshot height changed");
    }
    let limit = (height as f64 / 3.0).round() as usize;
    Ok(frames.windows(2).fold(limit, |limit, pair| {
        pair[0]
            .iter()
            .rev()
            .zip(pair[1].iter().rev())
            .take(limit)
            .take_while(|(a, b)| a == b)
            .count()
    }))
}

pub fn offset(previous: &[i64], next: &[i64], minimum_votes: usize) -> usize {
    let mut positions = HashMap::new();
    for (row, &hash) in previous.iter().enumerate() {
        positions
            .entry(hash)
            .and_modify(|value| *value = None)
            .or_insert(Some(row));
    }
    let mut votes = vec![0usize; previous.len()];
    let mut total = 0;
    for (row, hash) in next.iter().enumerate() {
        if let Some(&Some(position)) = positions.get(hash) {
            if position > row {
                votes[position - row] += 1;
                total += 1;
            }
        }
    }
    let Some((best, &count)) = votes.iter().enumerate().max_by_key(|&(_, count)| count) else {
        return 0;
    };
    if total == 0 || count < minimum_votes || count * 10 < total * 3 {
        return 0;
    }
    best
}

pub fn join_row(previous: &[i64], next: &[i64], offset: usize, run: usize) -> usize {
    let bottom = previous.len();
    let start = offset.saturating_add(run).saturating_add(1);
    for end in (start..=bottom).rev() {
        if previous[end - run..end] == next[end - offset - run..end - offset] {
            return end;
        }
    }
    bottom
}

pub fn layout(height: usize, offsets: &[usize], joins: &[usize]) -> Result<Value, &'static str> {
    if height == 0 || offsets.is_empty() || offsets.len() != joins.len() {
        return Err("Invalid screenshot sequence");
    }
    let mut top = 0usize;
    let mut rows = vec![];
    for (index, &offset) in offsets.iter().enumerate() {
        let start = if index == 0 {
            0
        } else {
            joins[index]
                .checked_sub(offset)
                .ok_or("Invalid screenshot offset")?
        };
        let end = joins.get(index + 1).copied().unwrap_or(height);
        if end > height || end < start {
            return Err("Inconsistent screenshot join");
        }
        rows.push(json!({"From":start,"Count":end-start,"Top":top}));
        top = top
            .checked_add(end - start)
            .ok_or("Screenshot is too long")?;
    }
    Ok(json!({"Height":top,"Rows":rows}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scroll_offset_and_clip_rounded_corners() {
        let prev: Vec<i64> = (0..100).chain([5; 10]).collect();
        let next: Vec<i64> = (38..138).chain([5; 10]).collect();
        assert_eq!(fixed_bottom(&[prev.clone(), next.clone()]), Ok(10));
        assert_eq!(offset(&prev[..100], &next[..100], 8), 38);
        assert_eq!(offset(&prev, &prev, 8), 0);
        assert_eq!(join_row(&prev[..100], &next[..100], 38, 6), 100);
        let mut effect = prev.clone();
        effect[92..100].fill(0);
        assert_eq!(join_row(&effect[..100], &next[..100], 38, 6), 92);
        let plan = layout(110, &[0, 38], &[0, 92]).unwrap();
        assert_eq!(plan["Height"], 148);
        assert_eq!(plan["Rows"][1]["From"], 54);
    }
    #[test]
    fn ignore_scrollbar_and_reject_truncation() {
        let mut data = [0u8; 800];
        data[399] = 1;
        let hash = row_hashes(&data[..], 100, 2, 400).unwrap();
        assert_eq!(hash[0], hash[1]);
        assert!(row_hashes(&data[..500], 100, 2, 400).is_err());
    }
}
