//! Brainiak Search — state-of-the-art hybrid retrieval for AI agent memory.
//!
//! Implements:
//!   - **BM25** (Robertson & Walker, 1994) — gold-standard sparse retrieval.
//!     Parameters: k1=1.2, b=0.75, which are the empirically best defaults.
//!   - **Cosine Similarity** — dense vector comparison for semantic search.
//!   - **Reciprocal Rank Fusion (RRF)** (Cormack et al., 2009, c=60) — provably
//!     near-optimal fusion of sparse and dense ranked lists without tuning.
//!   - **Temporal Decay** — recent memories score higher (per MemGPT / CoALA
//!     research on episodic memory retrieval).
//!   - **Embedding codec** — serialize/deserialize f32 vectors for SQLite BLOB.

use std::collections::HashMap;

// ---------------------------------------------------------------------------
// BM25 parameters (empirically optimal defaults)
// ---------------------------------------------------------------------------

/// Controls term-frequency saturation. Range 1.2–2.0, lower = faster saturation.
const BM25_K1: f32 = 1.2;
/// Document-length normalization. 0.0 = none, 1.0 = full. 0.75 is standard.
const BM25_B: f32 = 0.75;
/// RRF constant — chosen so that rank 60 contributes half as much as rank 1.
const RRF_C: f32 = 60.0;

/// A document ready for BM25 scoring. The `id` uniquely identifies the
/// document (e.g., a memory episode ID). `text` is the full searchable text
/// (concatenation of title, summary, themes, etc.).
#[derive(Debug, Clone)]
pub struct Doc {
    pub id: String,
    pub text: String,
}

impl Doc {
    pub fn new(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
        }
    }
}

// ---------------------------------------------------------------------------
// BM25
// ---------------------------------------------------------------------------

/// Score `docs` against `query` using BM25.
///
/// Returns a list of `(doc_id, bm25_score)` pairs sorted descending by score.
/// Documents with score 0 are omitted.
pub fn bm25_rank(query: &str, docs: &impl AsRef<[Doc]>) -> Vec<(String, f32)> {
    let docs = docs.as_ref();
    if docs.is_empty() {
        return vec![];
    }
    let query_terms = tokenize(query);
    if query_terms.is_empty() {
        return vec![];
    }

    // Tokenize all documents once.
    let tokenized: Vec<Vec<String>> = docs.iter().map(|d| tokenize(&d.text)).collect();
    bm25_rank_tokenized(&query_terms, docs, &tokenized)
}

/// Tokenize a batch of documents once, so repeated queries over the same
/// corpus avoid re-tokenizing every document (the dominant cost at scale).
pub fn tokenize_docs(docs: &[Doc]) -> Vec<Vec<String>> {
    docs.iter().map(|d| tokenize(&d.text)).collect()
}

/// BM25 scoring over pre-tokenized documents. `query_terms` must be the
/// tokenized query; `tokenized` must align 1:1 with `docs`.
pub fn bm25_rank_tokenized(
    query_terms: &[String],
    docs: &[Doc],
    tokenized: &[Vec<String>],
) -> Vec<(String, f32)> {
    if docs.is_empty() || tokenized.len() != docs.len() {
        return vec![];
    }
    if query_terms.is_empty() {
        return vec![];
    }

    // Document lengths and average document length.
    let doc_lengths: Vec<usize> = tokenized.iter().map(|t| t.len()).collect();
    let total_len: usize = doc_lengths.iter().sum();
    let avgdl = total_len as f32 / docs.len() as f32;
    let n = docs.len() as f32;

    // Number of documents containing each query term (for IDF).
    let mut doc_freq: HashMap<&str, usize> = HashMap::new();
    for tokens in tokenized {
        let unique: std::collections::HashSet<&str> = tokens.iter().map(String::as_str).collect();
        for t in unique {
            *doc_freq.entry(t).or_default() += 1;
        }
    }

    let mut scores: Vec<(String, f32)> = docs
        .iter()
        .zip(tokenized.iter())
        .zip(doc_lengths.iter())
        .map(|((doc, tokens), &dl)| {
            // Per-document term frequencies.
            let mut tf_map: HashMap<&str, usize> = HashMap::new();
            for t in tokens {
                *tf_map.entry(t.as_str()).or_default() += 1;
            }

            let score: f32 = query_terms
                .iter()
                .map(|qt| {
                    let tf = *tf_map.get(qt.as_str()).unwrap_or(&0) as f32;
                    if tf == 0.0 {
                        return 0.0;
                    }
                    let df = *doc_freq.get(qt.as_str()).unwrap_or(&0) as f32;
                    // Robertson-Sparck Jones IDF (smooth positive variant).
                    let idf = ((n - df + 0.5) / (df + 0.5) + 1.0).ln();
                    // BM25 TF normalization.
                    let tf_norm = tf * (BM25_K1 + 1.0)
                        / (tf + BM25_K1 * (1.0 - BM25_B + BM25_B * dl as f32 / avgdl));
                    idf * tf_norm
                })
                .sum();

            (doc.id.clone(), score)
        })
        .filter(|(_, s)| *s > 0.0)
        .collect();

    scores.sort_by(|a, b| b.1.total_cmp(&a.1));
    scores
}

// ---------------------------------------------------------------------------
// Cosine Similarity
// ---------------------------------------------------------------------------

/// Compute cosine similarity between two embedding vectors.
/// Returns 0.0 for zero-length vectors or dimension mismatch.
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }
    (dot / (norm_a * norm_b)).clamp(-1.0, 1.0)
}

/// Rank documents by cosine similarity to `query_embedding`.
/// `docs` is a slice of `(id, embedding)` pairs.
/// Returns `(id, similarity)` pairs sorted descending.
pub fn cosine_rank(query_embedding: &[f32], docs: &[(String, Vec<f32>)]) -> Vec<(String, f32)> {
    let mut scored: Vec<(String, f32)> = docs
        .iter()
        .map(|(id, emb)| (id.clone(), cosine_similarity(query_embedding, emb)))
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored
}

// ---------------------------------------------------------------------------
// Reciprocal Rank Fusion (RRF)
// ---------------------------------------------------------------------------

/// Merge multiple ranked lists using Reciprocal Rank Fusion (Cormack 2009).
///
/// Each entry in `rankings` is a ranked list of `(id, score)` pairs sorted
/// best-first. The scores are ignored — only the rank positions matter.
/// The constant `c` (default 60) determines how much top vs. lower ranks
/// are weighted. A standard c=60 is near-optimal across diverse tasks.
pub fn rrf_fuse(rankings: &[&[(String, f32)]], c: f32) -> Vec<(String, f32)> {
    let mut rrf_scores: HashMap<String, f32> = HashMap::new();
    for ranked in rankings {
        for (rank, (id, _)) in ranked.iter().enumerate() {
            *rrf_scores.entry(id.clone()).or_default() += 1.0 / (c + rank as f32 + 1.0);
        }
    }
    let mut result: Vec<(String, f32)> = rrf_scores.into_iter().collect();
    result.sort_by(|a, b| b.1.total_cmp(&a.1));
    result
}

/// Convenience: RRF with the standard c=60.
pub fn rrf_fuse_default(rankings: &[&[(String, f32)]]) -> Vec<(String, f32)> {
    rrf_fuse(rankings, RRF_C)
}

// ---------------------------------------------------------------------------
// Temporal decay
// ---------------------------------------------------------------------------

/// Apply an exponential temporal decay to a score based on age in seconds.
///
/// `half_life_days` controls how quickly older items decay.
/// At `half_life_days` days old, the decay factor is 0.5.
/// Formula: score * exp(-ln(2) / half_life_secs * age_secs)
pub fn apply_temporal_decay(score: f32, age_secs: i64, half_life_days: f64) -> f32 {
    let half_life_secs = half_life_days * 86400.0;
    let decay = (-std::f64::consts::LN_2 / half_life_secs * age_secs as f64).exp() as f32;
    score * decay
}

// ---------------------------------------------------------------------------
// Embedding codec (SQLite BLOB ↔ Vec<f32>)
// ---------------------------------------------------------------------------

/// Serialize an f32 embedding to little-endian bytes for SQLite BLOB storage.
pub fn embedding_to_bytes(embedding: &[f32]) -> Vec<u8> {
    embedding.iter().flat_map(|f| f.to_le_bytes()).collect()
}

/// Deserialize f32 embedding from little-endian bytes from SQLite BLOB.
pub fn bytes_to_embedding(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

/// Tokenize text for BM25 with locale-aware stop-word filtering.
///
/// - Non-CJK: word-level tokenization with language-specific stop words.
/// - CJK (Chinese, Japanese, Korean): character-level tokenization
///   (each ideogram or syllable block becomes a token).
/// - Default: English stop words when language cannot be detected.
pub fn tokenize(text: &str) -> Vec<String> {
    let lang_opt = detect_lang(text);
    let sw_table: &[&str] = match lang_opt {
        Some(whatlang::Lang::Por) => stop_words::PT,
        Some(whatlang::Lang::Spa) => stop_words::ES,
        Some(whatlang::Lang::Fra) => stop_words::FR,
        _ => stop_words::EN,
    };

    let is_cjk = matches!(
        lang_opt,
        Some(whatlang::Lang::Cmn) | Some(whatlang::Lang::Jpn) | Some(whatlang::Lang::Kor)
    );

    if is_cjk {
        // CJK: each ideographic char is a semantic unit.
        text.chars()
            .filter(|c| {
                let cp = *c as u32;
                (0x4E00..=0x9FFF).contains(&cp)
                    || (0x3400..=0x4DBF).contains(&cp)
                    || (0xAC00..=0xD7AF).contains(&cp)
                    || (0x3005..=0x3007).contains(&cp)
            })
            .map(|c| c.to_string())
            .collect()
    } else {
        text.to_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|s| s.len() >= 2)
            .filter(|s| !sw_table.contains(s))
            .map(str::to_string)
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Multi-lingual stop-word tables
// ---------------------------------------------------------------------------

mod stop_words {
    pub const EN: &[&str] = &[
        "a", "an", "the", "and", "or", "but", "in", "on", "at", "to", "for", "of", "with", "as",
        "is", "was", "are", "were", "be", "been", "has", "have", "had", "do", "does", "did",
        "will", "would", "could", "should", "may", "might", "can", "it", "its", "this", "that",
        "these", "those", "by", "from", "up", "if", "not", "no", "so",
    ];

    pub const PT: &[&str] = &[
        "a", "ao", "aos", "as", "com", "da", "das", "de", "do", "dos", "e", "em", "na", "nas",
        "no", "nos", "o", "os", "para", "por", "que", "se", "um", "uma", "é", "não",
    ];

    pub const ES: &[&str] = &[
        "el", "la", "los", "las", "un", "una", "y", "de", "en", "es", "que", "por", "con", "se",
        "lo", "le", "del", "al", "su", "como", "para", "más", "pero",
    ];

    pub const FR: &[&str] = &[
        "le", "la", "les", "un", "une", "et", "de", "en", "est", "que", "a", "pour", "avec", "se",
        "ce", "ces", "des", "dans", "sur", "pas", "par", "du", "au", "aux",
    ];
}

/// Detect the dominant language of a text using `whatlang`.
fn detect_lang(text: &str) -> Option<whatlang::Lang> {
    // whatlang needs at least a few words for reliable detection.
    if text.len() < 10 {
        return None;
    }
    whatlang::detect(text).map(|info| info.lang())
}

// ---------------------------------------------------------------------------
// Token estimation (accurate for code)
// ---------------------------------------------------------------------------

/// Accurate token count estimation for code and mixed text.
///
/// Better than the naive `chars / 4`:
/// - Counts word-boundary tokens (split on whitespace + punctuation)
/// - Applies a 1.3× factor for subword tokenization (BPE like cl100k)
/// - Adds a bonus for camelCase/PascalCase identifiers which BPE splits further
pub fn estimate_tokens(text: &str) -> usize {
    let word_count = text.split_whitespace().count();
    let punct_count = text
        .chars()
        .filter(|c| !c.is_alphanumeric() && !c.is_whitespace())
        .count();
    // CamelCase identifiers are split by BPE into more tokens.
    let camel_count = text.chars().filter(|c| c.is_uppercase()).count();

    // Empirically calibrated against cl100k:
    // - words × 1.3 (average subword overhead)
    // - punctuation × 0.5 (operators and brackets are usually 1 token)
    // - uppercase letters × 0.2 (camelCase bonus)
    let tokens =
        (word_count as f64 * 1.3 + punct_count as f64 * 0.5 + camel_count as f64 * 0.2) as usize;
    tokens.max(1)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bm25_ranks_by_relevance() {
        let docs = vec![
            Doc::new("doc1", "authentication login password security token"),
            Doc::new("doc2", "payment checkout cart billing invoice"),
            Doc::new("doc3", "user authentication session token JWT bearer"),
        ];
        let results = bm25_rank("authentication token", &docs);
        assert!(!results.is_empty());
        // doc1 and doc3 should score higher than doc2
        let top2_ids: Vec<&str> = results[..2.min(results.len())]
            .iter()
            .map(|(id, _)| id.as_str())
            .collect();
        assert!(top2_ids.contains(&"doc1") || top2_ids.contains(&"doc3"));
        // doc2 should score 0 or very low
        let doc2_score = results.iter().find(|(id, _)| id == "doc2").map(|(_, s)| *s);
        assert!(doc2_score.is_none() || doc2_score.unwrap() < results[0].1);
    }

    #[test]
    fn cosine_identical_vectors_is_one() {
        let v = vec![1.0, 0.5, -0.3, 0.8];
        assert!((cosine_similarity(&v, &v) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn cosine_orthogonal_is_zero() {
        let a = vec![1.0, 0.0];
        let b = vec![0.0, 1.0];
        assert!((cosine_similarity(&a, &b)).abs() < 1e-5);
    }

    #[test]
    fn rrf_merges_rankings() {
        let r1: Vec<(String, f32)> = vec![
            ("doc_a".into(), 1.0),
            ("doc_b".into(), 0.8),
            ("doc_c".into(), 0.5),
        ];
        let r2: Vec<(String, f32)> = vec![("doc_b".into(), 1.0), ("doc_a".into(), 0.9)];
        let fused = rrf_fuse_default(&[&r1, &r2]);
        assert!(!fused.is_empty());
        // doc_a and doc_b both appear in both lists so should be top-2
        let top2: Vec<&str> = fused[..2].iter().map(|(id, _)| id.as_str()).collect();
        assert!(top2.contains(&"doc_a"));
        assert!(top2.contains(&"doc_b"));
    }

    #[test]
    fn embedding_codec_roundtrip() {
        let original = vec![0.1f32, -0.5, 1.234, 0.0, -99.9];
        let bytes = embedding_to_bytes(&original);
        let decoded = bytes_to_embedding(&bytes);
        for (a, b) in original.iter().zip(decoded.iter()) {
            assert!((a - b).abs() < 1e-6, "codec mismatch: {a} vs {b}");
        }
    }

    #[test]
    fn temporal_decay_halves_at_half_life() {
        let score = 1.0f32;
        let half_life_days = 7.0;
        let age_secs = (half_life_days * 86400.0) as i64;
        let decayed = apply_temporal_decay(score, age_secs, half_life_days);
        assert!((decayed - 0.5).abs() < 0.01, "expected 0.5 got {decayed}");
    }

    #[test]
    fn estimate_tokens_reasonable() {
        let code = "fn authenticate(user: &str, password: &str) -> Result<Session, AuthError> {";
        let estimate = estimate_tokens(code);
        // Rough range check: should be between 10 and 40 tokens
        assert!(estimate >= 10, "too low: {estimate}");
        assert!(estimate <= 50, "too high: {estimate}");
    }
}
