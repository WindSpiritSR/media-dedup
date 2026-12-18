use rayon::prelude::*;
use std::collections::HashMap;

use crate::types::NormalizedEmbedding;

#[derive(Debug, Clone, Copy)]
pub struct CandidatePair {
    pub a_idx: usize,
    pub b_idx: usize,
    pub similarity: f32,
}

pub fn query_topk_pairs(
    embeddings: &[NormalizedEmbedding],
    top_k: usize,
    threshold: f32,
) -> Vec<CandidatePair> {
    let n = embeddings.len();
    if n < 2 || top_k == 0 {
        return Vec::new();
    }

    let per_item: Vec<Vec<(usize, f32)>> = (0..n)
        .into_par_iter()
        .map(|i| {
            let a = embeddings[i].as_slice();
            let mut sims: Vec<(usize, f32)> = (0..n)
                .filter(|&j| j != i)
                .filter_map(|j| {
                    let b = embeddings[j].as_slice();
                    let dot = dot_product(a, b);
                    (dot >= threshold).then_some((j, dot))
                })
                .collect();

            sims.sort_unstable_by(|lhs, rhs| rhs.1.total_cmp(&lhs.1));
            sims.truncate(top_k);
            sims
        })
        .collect();

    let mut dedup_pairs: HashMap<(usize, usize), f32> = HashMap::new();
    for (i, neighbors) in per_item.into_iter().enumerate() {
        for (j, sim) in neighbors {
            let key = if i < j { (i, j) } else { (j, i) };
            dedup_pairs
                .entry(key)
                .and_modify(|existing| *existing = existing.max(sim))
                .or_insert(sim);
        }
    }

    let mut result: Vec<CandidatePair> = dedup_pairs
        .into_iter()
        .map(|((a_idx, b_idx), similarity)| CandidatePair {
            a_idx,
            b_idx,
            similarity,
        })
        .collect();

    result.sort_unstable_by(|a, b| b.similarity.total_cmp(&a.similarity));
    result
}

#[inline]
fn dot_product(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}
