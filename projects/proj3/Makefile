.PHONY: all test docker clean

all:
	cargo build --release

test:
	cargo test

docker:
	docker build -t isbd-mimuw-db:latest .

clean:
	cargo clean
