# Build stage
FROM rust:1.85-slim AS builder

WORKDIR /app

# Install build dependencies
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

# Copy source
COPY . .

# Build release binaries
RUN cargo build --release -p brainiak-cli -p brainiak-terminal

# Runtime stage
FROM debian:bookworm-slim

# Install runtime dependencies
RUN apt-get update && apt-get install -y \
    ca-certificates \
    curl \
    libsqlite3-0 \
    libssl3 \
    && rm -rf /var/lib/apt/lists/*

# Copy binaries
COPY --from=builder /app/target/release/brainiak /usr/local/bin/brainiak
COPY --from=builder /app/target/release/brainiak-terminal /usr/local/bin/brainiak-terminal

# Create data directory
RUN mkdir -p /data
VOLUME ["/data"]

# Set environment
ENV BRAINIAK_DATA_DIR=/data
ENV RUST_LOG=info
EXPOSE 7747

# Health check — uses the HTTP endpoint since there is no CLI health subcommand
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl --fail http://localhost:7747/api/v1/health || exit 1

# Run the API server
CMD ["brainiak", "api", "--addr", "0.0.0.0:7747"]