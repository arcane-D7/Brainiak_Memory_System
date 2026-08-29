use async_trait::async_trait;
use brainiak_bench::{PinnedCorpus, retrieval_quality, summarize_latencies};
use brainiak_models::{
    EmbeddingProvider, EmbeddingRequest, EmbeddingResponse, RerankRequest, RerankResponse,
    RerankerProvider,
};
use brainiak_retrieval::{RetrievalCandidate, RetrievalPipeline};
use brainiak_search::Doc;
use brainiak_search::bm25_rank;
use brainiak_search::cosine_similarity;
use criterion::{Criterion, black_box, criterion_group, criterion_main};
use std::sync::Arc;
use std::time::Duration;

struct BenchmarkEmbeddingProvider;

#[async_trait]
impl EmbeddingProvider for BenchmarkEmbeddingProvider {
    async fn embed(&self, request: EmbeddingRequest) -> anyhow::Result<EmbeddingResponse> {
        Ok(EmbeddingResponse {
            embeddings: vec![vec![1.0; 384]; request.input.len()],
            model: request.model,
            ..Default::default()
        })
    }
}

struct BenchmarkRerankerProvider;

#[async_trait]
impl RerankerProvider for BenchmarkRerankerProvider {
    async fn rerank(&self, request: RerankRequest) -> anyhow::Result<RerankResponse> {
        Ok(RerankResponse {
            scores: request
                .candidates
                .iter()
                .enumerate()
                .map(|(index, _)| 1.0 - index as f32 / request.candidates.len().max(1) as f32)
                .collect(),
            model: "benchmark-reranker".to_string(),
        })
    }
}

fn benchmark_pipeline(with_reranker: bool) -> RetrievalPipeline {
    let embedding = Arc::new(
        brainiak_models::EmbeddingEngine::new(
            Arc::new(BenchmarkEmbeddingProvider),
            brainiak_models::EmbeddingIdentity {
                provider_id: "benchmark-provider".to_string(),
                provider_kind: "benchmark".to_string(),
                model_id: "benchmark-embedding".to_string(),
                model_revision: "fixture".to_string(),
                vector_space_id: "benchmark-space".to_string(),
            },
            1,
        )
        .expect("valid benchmark embedding identity"),
    );
    let reranker =
        with_reranker.then(|| Arc::new(BenchmarkRerankerProvider) as Arc<dyn RerankerProvider>);
    RetrievalPipeline::new(embedding, reranker, 100).expect("valid benchmark pipeline")
}

fn benchmark_candidates() -> Vec<RetrievalCandidate> {
    (0..100)
        .map(|index| RetrievalCandidate {
            id: format!("candidate-{index}"),
            text: format!("candidate document {index}"),
            embedding: vec![1.0; 384],
            score: 0.0,
        })
        .collect()
}

fn bench_bm25(c: &mut Criterion) {
    let docs = vec![
        Doc::new("1", "fn process_data(input: &str) -> Result<String>"),
        Doc::new(
            "2",
            "pub async fn handle_request(state: AppState) -> impl Responder",
        ),
        Doc::new("3", "fn calculate_total(items: &[Item]) -> f64"),
        Doc::new(
            "4",
            "async fn query_database(pool: &DbPool) -> Result<Vec<Row>>",
        ),
        Doc::new("5", "fn validate_input(data: &str) -> Result<bool>"),
    ];
    let query = "async fn handle request database";

    c.bench_function("bm25_rank_5_docs", |b| {
        b.iter(|| {
            let _ = bm25_rank(black_box(query), black_box(&docs));
        })
    });
}

fn bench_cosine_similarity(c: &mut Criterion) {
    let v1 = vec![0.1f32; 384];
    let v2 = vec![0.2f32; 384];

    c.bench_function("cosine_similarity_384d", |b| {
        b.iter(|| {
            let _ = cosine_similarity(black_box(&v1), black_box(&v2));
        })
    });
}

fn bench_retrieval_paths(c: &mut Criterion) {
    let runtime = tokio::runtime::Runtime::new().expect("benchmark runtime");
    let embedding_only = benchmark_pipeline(false);
    let embedding_plus_reranker = benchmark_pipeline(true);

    c.bench_function("retrieval_embedding_only_100_candidates", |b| {
        b.iter(|| {
            let candidates = benchmark_candidates();
            runtime.block_on(embedding_only.retrieve(
                black_box("authentication query"),
                candidates,
                false,
            ))
        })
    });
    c.bench_function("retrieval_embedding_plus_reranker_100_candidates", |b| {
        b.iter(|| {
            let candidates = benchmark_candidates();
            runtime.block_on(embedding_plus_reranker.retrieve(
                black_box("authentication query"),
                candidates,
                true,
            ))
        })
    });
}

fn bench_quality_metrics(c: &mut Criterion) {
    let corpus = PinnedCorpus::synthetic_smoke();
    let ranked = vec![
        "doc-cache".to_string(),
        "doc-auth".to_string(),
        "doc-storage".to_string(),
    ];
    let relevant = corpus.queries[0].relevant_ids.clone();
    let candidates = corpus.queries[0].candidate_ids.clone();
    c.bench_function("retrieval_quality_recall_mrr_ndcg", |b| {
        b.iter(|| {
            retrieval_quality(
                black_box(&ranked),
                black_box(&relevant),
                Some(black_box(&candidates)),
            )
        })
    });
}

fn bench_latency_summary(c: &mut Criterion) {
    let samples = (1..=20)
        .map(|value| Duration::from_micros(value * 100))
        .collect::<Vec<_>>();
    c.bench_function("latency_summary_p50_p95", |b| {
        b.iter(|| summarize_latencies(black_box(&samples)))
    });
}

criterion_group!(
    benches,
    bench_bm25,
    bench_cosine_similarity,
    bench_retrieval_paths,
    bench_quality_metrics,
    bench_latency_summary
);
criterion_main!(benches);
