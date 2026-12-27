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
| `GET /v1/games/:game/entitlements` | `200 {"owned": [...], "unfinished": [...], "checkouts": [...]}`: what the player has |
| `POST /v1/games/:game/checkout` with `{"product"}` | `200 {"checkout", "url"}`: a page to pay on |
| `POST /v1/games/:game/finish` with `{"transaction"}` | any `2xx`: the game has recorded this purchase |
| `POST /v1/games/:game/manage` with `{}` | `200 {"url"}`: the provider's page for changing or cancelling a subscription; `404` if there is none |

The contract also plans `transactions`, `spent`, `identities` and player deletion. This client does not use them yet. `finish` and `manage` are what the contract's "the server records it" and "the provider's customer page" became.

## Products

```json
{"products": [{"product": "full_game", "title": "Full Game", "price": "$4.99"}]}
```

`product` is the id in the game's `Game::products`. `title` and `price` are shown as they are, so the server writes them in the player's language and currency. A product that is missing or has an empty price cannot be bought.

## Entitlements

```json
{
  "owned": ["full_game"],
  "unfinished": [{"product": "full_game", "transaction": "tx-42", "quantity": 1, "checkout": "co-7"}],
  "checkouts": [{"checkout": "co-8", "state": "cancelled"}]
}
```

- `owned`: every unlock the player owns and every subscription active now, from every store. It replaces what the game knew, so a refunded unlock or a subscription that ended is left out.
- `unfinished`: every paid purchase no `finish` has named yet. `quantity` is 1 if left out. `checkout` names the checkout it was paid in and must be there if there was one. A server MUST list a purchase with the same `transaction` until it is finished, across restarts and devices, and never again after that: this is what makes a paid purchase arrive exactly once, even if the game stops at the wrong moment.
- `checkouts`: how the player's recent checkouts ended when nothing was paid: `cancelled` (the player left, or the page ran out of time), `failed` (the payment was refused) or `pending` (the provider waits for something, such as a bank transfer; it is listed as `unfinished` if it is paid later). It may be left out. One that is not listed is still open.

`owned` is required; the client asks at the start, whenever the game comes back to the foreground, for Restore, and while a checkout is open.

## Checkout

1. The player presses Buy. The client sends `POST .../checkout` with `{"product": "full_game"}`. The server starts a checkout for that player and product with its payment provider, at its own price, and answers:

   ```json
   {"checkout": "co-7", "url": "https://pay.example.com/c/co-7"}
   ```

   `checkout` is the server's name for it, never used again. `url` is the page to pay on. If the product cannot be sold (unknown, or already owned) the server answers `409` or another `4xx`, and the purchase ends as failed.
2. The client opens `url` in the player's browser. It opens only `https://` addresses (and `http://` on this machine), without a user name, made only of the characters an address may hold: anything else must be percent-encoded. The game shows a note over itself with the buttons "Open the page again" and "Cancel".
3. The payment provider tells the server when it is paid, by its webhook. The server checks that, then lists the purchase under `owned` and `unfinished`. It MUST NOT take the word of the game, or of the page the player comes back to, for it.
4. The client asks for the entitlements every three seconds until this checkout is among `unfinished` (the game delivers the purchase) or `checkouts` (the purchase ends that way). A request that fails is tried again.

After about ten minutes the client stops waiting and the purchase ends as failed; "Cancel" ends it at once. Neither closes the page, so the player may still pay there. That is not lost: the purchase is under `unfinished` the next time the game asks.

## Finishing

`finish` is sent when the purchase is written to the player's device, and again until it is answered with a `2xx`. It MUST be idempotent: finishing a finished transaction is also a `2xx`.

## When something fails

| What happens | What the game hears |
|---|---|
| `401`, `403`, `408`, `429`, `5xx`, no connection, or an answer that is not as above | The store is unavailable, with the reason in the developer's log; it is tried again every 30 seconds |
| Any other `4xx` to `checkout` | This purchase failed |
| `404` to `manage` | Nothing |
| An address the client will not open, or no browser | The store is unavailable, with the reason in the log |

## Checking a server

`store::conformance::check` runs what every store must keep to, through an `HttpStore` pointed at a test player who has bought nothing yet: prices, a cancelled and a paid purchase, delivery again after a restart under the same transaction, finishing twice, ownership and restore. `HttpStore::opening_with` hands the page's address to the check instead of a browser.
