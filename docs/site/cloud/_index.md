---
title: "Cloud saves"
weight: 60
description: "The cloud save HTTP protocol."
engine_version: "%%ENGINE_VERSION%%"
---

The cloud save HTTP protocol.

- [Cloud saves: the HTTP protocol](protocol.md): The HTTP protocol between the engine's cloud save client (cloud_http::HttpBackend) and a server that stores players' save slots: endpoints, headers, fields, status codes, limits and the client's known gaps.
- [Online play: the relay protocol and the Cloudflare adapter](netplay-relay.md): The lobby and relay protocol that online play speaks (WebSocket rooms, join codes, frames, limits, errors) and the Cloudflare Worker adapter that implements it: what it forwards, its abuse limits and how to deploy it.
