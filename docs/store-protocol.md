# Linterna store: the HTTP protocol

A server that speaks this protocol sells a game's products to players who downloaded the game directly. `store_http::HttpStore` is the client, a `StoreBackend` like the App Store's and Google Play's. The server talks to the payment provider, whichever it is, and holds every key; the game knows neither. The design and its rules are in the [services contract](superpowers/specs/2026-12-21-services-store-accounts-contract.md).

This is for native desktop builds. A game in a browser cannot use this client; its adapter is separate work that has not been done.

## Basics

This extends the [cloud saves protocol](cloud-protocol.md): one server can speak both, with the same players, tokens and error style.

- Every address is under a base URL such as `https://store.example.com`. Clients refuse plain `http://` except to the same machine, follow no redirects, and ignore proxy environment variables. They read at most 1 MiB of an answer.
- `Authorization: Bearer <token>` says who the player is: a device token from `POST /v1/players` or `POST /v1/devices`. Every request needs one, except that a server may list products to anyone. A missing, wrong or revoked token is `401`.
- `:game` is 1 to 64 characters of `[A-Za-z0-9_-]`. A server answers `400` to any other.
- Errors are JSON, `{"error": "<code>", ...}`. Clients ignore fields they do not know.

| Request | Answer |
|---|---|
| `GET /v1/games/:game/products` | `200 {"products": [...]}`: what is sold, and for how much |
| `GET /v1/games/:game/entitlements` | `200 {"owned": [...], "unfinished": [...]}`: what the player has |
| `POST /v1/games/:game/finish` with `{"transaction"}` | any `2xx`: the game has recorded this purchase |

The contract also plans `checkout` (the next step here), `transactions`, `spent`, `identities` and player deletion. This client does not use them yet. `finish` is what the contract's "the server records it" became.

## Products

```json
{"products": [{"product": "full_game", "title": "Full Game", "price": "$4.99"}]}
```

`product` is the id in the game's `Game::products`. `title` and `price` are shown as they are, so the server writes them in the player's language and currency. A product that is missing or has an empty price cannot be bought.

## Entitlements

```json
{
  "owned": ["full_game"],
  "unfinished": [{"product": "full_game", "transaction": "tx-42", "quantity": 1}]
}
```

- `owned`: every unlock the player owns and every subscription active now, from every store. It replaces what the game knew, so a refunded unlock or a subscription that ended is left out.
- `unfinished`: every paid purchase no `finish` has named yet. `quantity` is 1 if left out. A server MUST list a purchase with the same `transaction` until it is finished, across restarts and devices, and never again after that: this is what makes a paid purchase arrive exactly once, even if the game stops at the wrong moment.

`owned` is required; the client asks at the start, whenever the game comes back to the foreground and for Restore.

## Finishing

`finish` is sent when the purchase is written to the player's device, and again until it is answered with a `2xx`. It MUST be idempotent: finishing a finished transaction is also a `2xx`.

## When something fails

| What happens | What the game hears |
|---|---|
| `401`, `403`, `408`, `429`, `5xx`, no connection, or an answer that is not as above | The store is unavailable, with the reason in the developer's log; it is tried again every 30 seconds |

## Checking a server

`store::conformance::check` runs what every store must keep to, through an `HttpStore` pointed at a test player who has bought nothing yet: prices, a cancelled and a paid purchase, delivery again after a restart under the same transaction, finishing twice, ownership and restore. It needs a checkout, so it cannot run yet.
