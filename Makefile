# DayPlan developer entry points. Works with GNU Make 3.81 (macOS default) and newer.
# Run `make help`. Workflow: docs/development-workflow.md.
.DEFAULT_GOAL := help

# Raspberry Pi integration host (override on the command line, e.g. `make pi-test PI_BUILD_JOBS=3`).
# Optional remote validation host (override via env or ~/.config/dayplan/deploy.env).
PI_HOST ?= your-server
PI_REPO ?= /opt/dayplan
PI_BRANCH ?= dev
PI_BUILD_JOBS ?= 2
PI_NICE ?= 10
export PI_HOST PI_REPO PI_BRANCH PI_BUILD_JOBS PI_NICE

PNPM := pnpm --dir web
CARGO_LOCKED := --locked
RUST_VERSION := $(shell sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)
NODE_MAJOR := $(shell tr -d '[:space:]' < .node-version)
IMAGE ?= dayplan:dev

# Stamp files let make skip work whose inputs did not change (no repeat installs/rebuilds).
WEB_DEPS := web/node_modules/.stamp
WEB_DIST := web/dist/index.html
WEB_SRC := $(shell find web/src web/public -type f 2>/dev/null) web/index.html web/vite.config.ts web/tsconfig.app.json web/tsconfig.node.json web/tsconfig.json

.PHONY: help setup dev dev-backend dev-frontend fmt fmt-check lint test check web-build build smoke \
	test-e2e benchmark docker-build docker-run clean release-check release-manual \
	e2e-smoke secrets-check pi-info pi-sync pi-check pi-test pi-build pi-docker pi-run pi-stop pi-logs pi-bench pi-validate \
	prod-deploy prod-update prod-start prod-stop prod-restart prod-status prod-logs prod-backup prod-rollback prod-restore

help: ## Show this help
	@awk -F ':.*## ' '/^[a-zA-Z0-9_-]+:.*## /{printf "  %-14s %s\n", $$1, $$2}' $(MAKEFILE_LIST)

$(WEB_DEPS): web/package.json web/pnpm-lock.yaml
	$(PNPM) install --frozen-lockfile
	@touch $@

setup: $(WEB_DEPS) ## Install frontend dependencies (idempotent)

# ---- Native development (Mac or Linux): local filesystem storage, no Docker ----
dev: $(WEB_DEPS) ## Backend + Vite hot reload together (UI at http://localhost:5173)
	$(MAKE) -j2 dev-backend dev-frontend

dev-backend: ## Run the server on 127.0.0.1:8080 (debug build)
	DAYPLAN_BIND=127.0.0.1:8080 cargo run -p dayplan-server

dev-frontend: $(WEB_DEPS) ## Run the Vite dev server (proxies /api and /healthz to :8080)
	$(PNPM) dev

# ---- Quality gates ----
fmt: $(WEB_DEPS) ## Format Rust and frontend code
	cargo fmt --all
	$(PNPM) format

fmt-check: $(WEB_DEPS)
	cargo fmt --all --check
	$(PNPM) format:check

lint: $(WEB_DEPS) ## clippy (-D warnings), eslint (type-aware), tsc
	cargo clippy --workspace --all-targets $(CARGO_LOCKED) -- -D warnings
	$(PNPM) lint
	$(PNPM) typecheck

test: $(WEB_DEPS) ## Rust and frontend unit/integration tests
	cargo test --workspace $(CARGO_LOCKED)
	$(PNPM) test

secrets-check: ## Scan tracked files, staged changes, history and .dockerignore (redacted output)
	scripts/secrets-check.sh

check: fmt-check lint test secrets-check ## Full local gate (run before every push)

# ---- Build ----
$(WEB_DIST): $(WEB_DEPS) $(WEB_SRC)
	$(PNPM) build
	@touch $@

web-build: $(WEB_DIST) ## Build the frontend into web/dist

build: $(WEB_DIST) ## Production binary with the UI embedded
	cargo build --release $(CARGO_LOCKED) -p dayplan-server

smoke: build ## Start the release binary, verify endpoints, print RSS/startup
	scripts/smoke.sh target/release/dayplan-server

test-e2e: build ## Real-browser E2E (Chrome + virtual passkey authenticator; see tests/e2e/README.md)
	cd tests/e2e && pnpm install --frozen-lockfile && node e2e.mjs

e2e-smoke: build ## Fresh-install end-to-end smoke of the release binary (SPA, PWA files, auth wall)
	scripts/e2e-smoke.sh target/release/dayplan-server

# ---- Not yet available: fail loudly instead of passing silently ----
benchmark: ## Performance benchmarks (not available until M6)
	@echo "make benchmark: NOT IMPLEMENTED - benchmark suite arrives with M6 (see benchmarks/README.md)" >&2
	@exit 1

# ---- Docker (production-like; not needed for ordinary development) ----
docker-build: ## Build the production image for the host architecture
	DOCKER_BUILDKIT=1 docker build --build-arg RUST_VERSION=$(RUST_VERSION) --build-arg NODE_MAJOR=$(NODE_MAJOR) --build-arg CARGO_BUILD_JOBS=$(PI_BUILD_JOBS) -t $(IMAGE) .

docker-run: ## Run the image on 127.0.0.1:8080 with a throwaway /data (foreground, Ctrl-C to stop)
	docker run --rm --name dayplan-dev --read-only --cap-drop ALL --security-opt no-new-privileges \
		--tmpfs /data:rw,uid=65532,gid=65532,mode=700,size=64m \
		-e DAYPLAN_STORAGE=local -e DAYPLAN_RP_ID=localhost -e DAYPLAN_ORIGIN=http://localhost:8080 \
		-p 127.0.0.1:8080:8080 $(IMAGE)

clean: ## Remove build outputs (forces full rebuilds; rarely needed)
	cargo clean
	rm -rf web/dist web/node_modules/.stamp

# ---- Raspberry Pi (Linux ARM64) integration; see docs/development-workflow.md ----
pi-info: ## Pi connectivity, repo state, architecture, resources, tooling
	scripts/pi.sh info

pi-sync: ## Fast-forward the Pi checkout to the pushed local HEAD (never destructive)
	scripts/pi.sh sync

pi-check: ## Linux ARM64 static checks on the Pi (fmt, clippy, eslint, tsc)
	scripts/pi.sh check

pi-test: ## Linux ARM64 tests on the Pi
	scripts/pi.sh test

pi-build: ## Release build + binary smoke test on the Pi
	scripts/pi.sh build

pi-docker: ## Build and smoke-test an isolated ARM64 image on the Pi
	scripts/pi.sh docker

pi-run: ## Build the image at the synced SHA and (re)start the persistent integration container (127.0.0.1:18480 on the Pi)
	scripts/pi.sh run

pi-stop: ## Stop and remove the integration container (keeps its dayplan-it-data volume)
	scripts/pi.sh stop

pi-logs: ## Last 100 log lines of the integration container (incl. the one-time setup code)
	scripts/pi.sh logs

pi-bench: ## M1 storage latency baseline + cold build time on the Pi (not part of validate)
	scripts/pi.sh bench

pi-validate: ## pi-sync, verify SHA, then check + test + build on the Pi
	scripts/pi.sh validate

# ---- Production (private, remote host): separate from pi-*; configure via ~/.config/dayplan/deploy.env ----
prod-deploy: ## Deploy the pushed HEAD (or SHA=<sha>) to production: fast-forward checkout, build, backup, start, health gate
	scripts/prod.sh deploy $(SHA)

prod-update: prod-deploy ## Alias of prod-deploy (update = deploy a newer pushed commit)

prod-start: ## Start the production container
	scripts/prod.sh start

prod-stop: ## Stop the production container (data and images kept)
	scripts/prod.sh stop

prod-restart: ## Restart the production container
	scripts/prod.sh restart

prod-status: ## Production status: SHA, container, health, resources, local and HTTPS checks, certificate, backups
	scripts/prod.sh status

prod-logs: ## Last 100 production log lines (N=<lines>); first run also shows the one-time setup code
	scripts/prod.sh logs $(N)

prod-backup: ## Verified tar.gz backup of task data + credentials (mode 600, newest 14 kept)
	scripts/prod.sh backup

prod-rollback: ## Switch to the previously deployed image (takes a backup first; data is not rolled back)
	scripts/prod.sh rollback

prod-restore: ## Restore a backup: make prod-restore FILE=dayplan-prod-<ts>-<sha>.tar.gz
	scripts/prod.sh restore $(FILE)

# ---- Release ----
release-manual:
	@echo "Manual release checks that no command can replace (docs/implementation-plan.md, M7):"
	@echo "  - real iPhone Safari + installed-PWA passkey registration and sign-in"
	@echo "  - macOS Safari and iPad Safari spot checks"
	@echo "  - conditional-write behaviour verified against real Nextcloud in an approved test namespace"
	@echo "  - production relying-party config reviewed (origin/RP ID), approved by the owner"

release-check: release-manual check build smoke docker-build test-e2e benchmark pi-validate ## All applicable release gates (fails until M7 gates exist)
	@echo "release-check: all automated gates passed; complete the manual checks above"
