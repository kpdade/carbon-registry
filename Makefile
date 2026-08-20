TARGET := wasm32v1-none
WASM   := target/$(TARGET)/release/carbon_registry.wasm

.PHONY: help
help: ## Show this help
	@grep -E '^[a-z-]+:.*##' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  \033[36m%-12s\033[0m %s\n", $$1, $$2}'

.PHONY: test
test: ## Run the test suite
	cargo test

.PHONY: build
build: ## Build the deployable wasm
	cargo build --release --target $(TARGET)
	@ls -l $(WASM) | awk '{print "  " $$5 " bytes  " $$9}'

.PHONY: check
check: ## Format check, clippy, and tests — what CI would run
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings
	cargo test

.PHONY: fmt
fmt: ## Format the code
	cargo fmt

.PHONY: clean
clean: ## Remove build artifacts
	cargo clean
