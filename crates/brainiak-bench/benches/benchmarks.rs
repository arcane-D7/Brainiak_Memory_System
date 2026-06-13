use brainiak_search::Doc;
use brainiak_search::bm25_rank;
use brainiak_search::cosine_similarity;
use criterion::{Criterion, black_box, criterion_group, criterion_main};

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

criterion_group!(benches, bench_bm25, bench_cosine_similarity);
criterion_main!(benches);
