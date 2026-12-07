FROM rust:1-bookworm AS build
WORKDIR /app
COPY Cargo.* ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
COPY --from=build /app/target/release/proj3 /usr/local/bin/proj3
ENV STORAGE_DIR=/storage PORT=8080
WORKDIR /data
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/proj3"]
