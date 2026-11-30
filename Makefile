# Registry Manager.
#
# `make static` builds the SPA and a static musl binary, `make up` starts
# Postgres plus the binary (API + SPA on one port). `make help` lists targets.
# Environment is read from `.env` when present (see .env.sample).
ifneq (,$(wildcard .env))
include .env
export
endif

WEB_DIR       := web-ui
MUSL_TARGET   := x86_64-unknown-linux-musl
STAGED_BINARY := target/registry-manager
TEST_DB_URL   ?= postgres://reg:reg@localhost:55432/reg

.DEFAULT_GOAL := help
.PHONY: help static build-rust-static up down destroy logs ps \
        test test-db fmt clippy lint check web-install web-build web-lint web-test

help:
	@echo "Targets:"
	@echo "  static       Build the SPA and the static (musl) server binary"
	@echo "  up           Build artifacts and start the stack (http://localhost:8080)"
	@echo "  down         Stop the stack (keeps data)"
	@echo "  destroy      Stop the stack and delete the Postgres volume"
	@echo "  logs         Follow the app logs"
	@echo "  test         Rust tests (database tests skip without TEST_DATABASE_URL)"
	@echo "  test-db      Rust tests against a throwaway Postgres on port 55432"
	@echo "  lint         fmt check + clippy -D warnings + web lint"
	@echo "  check        test + lint + web test + web build"

static: web-build build-rust-static

build-rust-static:
	cargo build --release --target $(MUSL_TARGET) -p app
	cp target/$(MUSL_TARGET)/release/registry-manager $(STAGED_BINARY)
	@echo "staged $(STAGED_BINARY)"

up: static
	docker compose up -d --build

down:
	docker compose down

destroy:
	docker compose down -v --remove-orphans

logs:
	docker compose logs -f app

ps:
	docker compose ps

test:
	cargo test --workspace

# Database tests share one schema, so they run one at a time.
test-db:
	@docker start regmgr-test-pg >/dev/null 2>&1 || docker run -d --rm --name regmgr-test-pg \
		-e POSTGRES_USER=reg -e POSTGRES_PASSWORD=reg -e POSTGRES_DB=reg -p 55432:5432 postgres:17-alpine >/dev/null
	@until docker exec regmgr-test-pg pg_isready -U reg -d reg >/dev/null 2>&1; do sleep 1; done
	TEST_DATABASE_URL=$(TEST_DB_URL) cargo test --workspace -- --test-threads=1

fmt:
	cargo fmt --all

clippy:
	cargo clippy --workspace --all-targets -- -D warnings

lint:
	cargo fmt --all -- --check
	$(MAKE) clippy
	$(MAKE) web-lint

web-install:
	cd $(WEB_DIR) && npm ci

web-build:
	cd $(WEB_DIR) && npm run build

web-lint:
	cd $(WEB_DIR) && npm run lint

web-test:
	cd $(WEB_DIR) && npm test

check: test lint web-test web-build
	@echo "all checks passed"
