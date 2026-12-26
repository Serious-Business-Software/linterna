# Linterna store: the HTTP protocol

A server that speaks this protocol backs `store_http::HttpStore`, giving desktop and cross-platform builds a [`StoreBackend`](../crates/store/src/lib.rs) without tying the engine to any single payment provider. The engine's `StoreService` and `Ledger` own exactly-once delivery, local persistence, and retry; the server owns product pricing, checkout execution, entitlements, and unfinished transaction tracking.

## Basics

- Every endpoint lives under a base URL such as `https://store.example.com` (trailing `/` stripped). Production servers MUST serve HTTPS; plain `http://` is supported for local development and automated tests.
- Clients follow no redirects (`max_redirects = 0`), ignore proxy environment variables, and cap response bodies (1 MiB) so bearer tokens cannot be rerouted and malformed servers cannot exhaust memory.
- Authenticated requests send `Authorization: Bearer <token>`. A missing, wrong, or revoked token answers `401` or `403`. Tokens MUST NOT appear in client identifiers (`StoreBackend::id`) or error messages (`StoreAnswer::Unavailable`).
- `game` is 1 to 64 ASCII characters of `[A-Za-z0-9_-]`. A server answers `400` to any other value.
- Request and response bodies are UTF-8 JSON (`Content-Type: application/json`). Unknown JSON fields are ignored by clients for forward compatibility.

## Endpoints

| Request | Body | Success answer |
|---|---|---|
| `GET /v1/store/products?game=<game>` | none | `200 {"products": [{"product", "title", "price"}]}` |
| `GET /v1/store/owned?game=<game>` | none | `200 {"owned": [...], "pending": [{"product", "transaction", "quantity"}]}` |
| `POST /v1/store/checkout` | `{"game", "product"}` | `200 {"outcome", "transaction", "quantity"}` |
| `POST /v1/store/finish` | `{"game", "transaction"}` | `200` or `204` |
| `POST /v1/store/restore` | `{"game"}` | `200 {"owned": [...], "pending": [...]}` |
| `POST /v1/store/manage` | `{"game"}` | `200` or `204` |

### `GET /v1/store/products?game=<game>`

Returns the products currently sold for `game`, formatted for the player's locale and currency:

```json
{
  "products": [
    {"product": "full_game", "title": "Full Game", "price": "$4.99"},
    {"product": "gems_100", "title": "100 Gems", "price": "$1.99"}
  ]
}
```

Any product omitted or given an empty `price` cannot be bought.

### `GET /v1/store/owned?game=<game>`

Returns the player's currently owned unlocks and active subscriptions (`owned`), plus every paid transaction the client has not yet finished (`pending`):

```json
{
  "owned": ["full_game"],
  "pending": [
    {"product": "full_game", "transaction": "tx-42", "quantity": 1}
  ]
}
```

`pending` defaults to `[]` if omitted; `quantity` defaults to `1` if omitted. The client emits `StoreAnswer::Owned(owned)` followed by one `StoreAnswer::Bought` per entry in `pending`.

### `POST /v1/store/checkout`

Starts or completes a purchase of `product` for `game`:

```json
{"game": "garden", "product": "full_game"}
```

Response:

```json
{"outcome": "purchased", "transaction": "tx-42", "quantity": 1}
```

Valid `outcome` values:

| `outcome` | `transaction` / `quantity` | Client answer |
|---|---|---|
| `"purchased"` | non-empty `transaction` required; `quantity` optional (default `1`) | `StoreAnswer::Bought { product, transaction, quantity }` |
| `"cancelled"` | optional / `null` | `StoreAnswer::Ended { product: Some(product), outcome: Cancelled }` |
| `"pending"` | optional / `null` | `StoreAnswer::Ended { product: Some(product), outcome: Pending }` |
| `"failed"` | optional / `null` | `StoreAnswer::Ended { product: Some(product), outcome: Failed }` |

If `"purchased"` arrives with a missing or empty `transaction`, the client treats it as `Ended { product: Some(product), outcome: Failed }`.

### `POST /v1/store/finish`

Acknowledges that the client recorded `transaction` in its local ledger:

```json
{"game": "garden", "transaction": "tx-42"}
```

Returns `200` or `204`. The client emits `StoreAnswer::Finished(transaction)`.

### `POST /v1/store/restore`

Refreshes ownership and unfinished transactions for `game`:

```json
{"game": "garden"}
```

Returns the same JSON shape as `GET /v1/store/owned`: `{"owned": [...], "pending": [...]}`. The client emits `StoreAnswer::Owned(owned)`, one `StoreAnswer::Bought` for each entry in `pending`, and `StoreAnswer::Ended { product: None, outcome: Purchased }`.

### `POST /v1/store/manage`

Best-effort request to initiate subscription or purchase management for `game`:

```json
{"game": "garden"}
```

Returns `200` or `204` on success, or `404` if the server does not support subscription management.

## Idempotency and redelivery

- Every paid purchase MUST receive a stable, unique `transaction` identifier. The same purchase delivered again across restarts MUST carry the exact same `transaction` string.
- Until the client calls `POST /v1/store/finish` for a transaction, the server MUST continue listing it in `pending` on `GET /v1/store/owned` and `POST /v1/store/restore`, so a crash before local persistence never loses a paid purchase.
- `POST /v1/store/finish` MUST be idempotent: finishing an already-finished transaction MUST still return `2xx` (never `404` or `409`). Once finished, the transaction MUST NOT appear in `pending` again.

## Error semantics

Error responses may carry JSON such as `{"error": "unauthorized"}`; clients do not expose raw server error bodies to players or logs.

| Condition | `Buy` (`POST /v1/store/checkout`) | `Products`, `Refresh`, `Finish`, `Restore`, `Manage` |
|---|---|---|
| `401` / `403` (unauthorized) | `Ended { product: Some(p), outcome: Failed }` | `Unavailable(...)` |
| `404` (not found / unsupported) | `Ended { product: Some(p), outcome: Failed }` | `Unavailable(...)` |
| `408`, `429`, `5xx`, or other non-`2xx` | `Ended { product: Some(p), outcome: Failed }` | `Unavailable(...)` |
| Network error, timeout, or invalid JSON | `Ended { product: Some(p), outcome: Failed }` | `Unavailable(...)` |

## Checking a server

`store::conformance::check` exercises every rule a store backend must keep: catalog pricing, cancelled purchases, paid purchases, redelivery of unfinished transactions across restarts with identical transaction ids, idempotent finishing, ownership persistence, and restore. Running it against `store_http::HttpStore` pointed at a test account validates a server end to end.
