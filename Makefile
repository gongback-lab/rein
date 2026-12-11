# Rein — everything runs through the official Stellar CLI (v30+).
SHELL := /bin/bash
PY ?= python3

.PHONY: help build test fmt lint deploy demo eval evidence clean

help:
	@echo "make build     build the Soroban contract (stellar contract build)"
	@echo "make test      run the contract unit tests"
	@echo "make deploy    deploy a fresh instance to Stellar testnet"
	@echo "make demo      run the 13-step demo against the deployed instance"
	@echo "make eval      run the 20-case evaluation set on a fresh instance"
	@echo "make evidence  regenerate docs/index.html from evidence/"

build:
	stellar contract build

test:
	cargo test

fmt:
	cargo fmt --all

lint:
	cargo clippy --all-targets -- -D warnings

deploy:
	$(PY) scripts/deploy.py

demo:
	$(PY) scripts/demo.py

eval:
	$(PY) scripts/eval.py

evidence:
	$(PY) -c "import sys; sys.path.insert(0,'scripts'); import render; print(render.write_page())"

clean:
	cargo clean
