#!/usr/bin/env bash
# Deploy the registry to Stellar testnet and walk a full credit lifecycle:
# accredit -> register -> verify -> issue -> list -> buy -> retire.
#
# Requires the stellar CLI (cargo install --locked stellar-cli) and funded
# identities:
#
#   for k in admin verifier developer buyer; do
#     stellar keys generate --network testnet --fund "$k"
#   done
set -euo pipefail

NETWORK=${NETWORK:-testnet}
ADMIN=${ADMIN:-cbadmin}
VERIFIER=${VERIFIER:-cbverifier}
DEVELOPER=${DEVELOPER:-cbdev}
BUYER=${BUYER:-cbbuyer}
WASM=target/wasm32v1-none/release/carbon_registry.wasm

echo "==> building"
cargo build --release --target wasm32v1-none

echo "==> deploying"
CONTRACT=$(stellar contract deploy --wasm "$WASM" --source "$ADMIN" --network "$NETWORK")
echo "    registry: $CONTRACT"

# The settlement asset. Swap for the Circle-issued USDC contract on mainnet.
USDC=${USDC_ID:?set USDC_ID to the settlement asset contract address}

inv() { local src=$1; shift; stellar contract invoke --id "$CONTRACT" --source "$src" --network "$NETWORK" -- "$@"; }
addr() { stellar keys address "$1"; }

inv "$ADMIN"     initialize --admin "$(addr "$ADMIN")" --token "$USDC"
inv "$ADMIN"     accredit_verifier --verifier "$(addr "$VERIFIER")"
inv "$DEVELOPER" register_project --developer "$(addr "$DEVELOPER")" \
                   --name "Rio Verde Reforestation" \
                   --methodology "VM0047 Afforestation Reforestation" --country BR
inv "$VERIFIER"  verify_project --verifier "$(addr "$VERIFIER")" --project_id 0 --ceiling 50000
inv "$VERIFIER"  issue --verifier "$(addr "$VERIFIER")" --project_id 0 --vintage 2024 --amount 12000

# 14 USDC per tonne, 7 decimals.
inv "$DEVELOPER" list_for_sale --seller "$(addr "$DEVELOPER")" --batch_id 0 \
                   --amount 5000 --price_per_tonne 140000000
inv "$BUYER"     buy --buyer "$(addr "$BUYER")" --offer_id 0 --amount 3200
inv "$BUYER"     retire --holder "$(addr "$BUYER")" --batch_id 0 --amount 2000 \
                   --beneficiary "Aurora Logistics S.A." \
                   --reason "FY2026 Scope 1 fleet emissions"

echo "==> retirement certificate"
inv "$ADMIN" get_retirement --id 0
