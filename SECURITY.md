# Security

Please report a security problem privately, not in a public issue: email support@linterna.dev, or open the repository's *Security* tab and choose *Report a vulnerability*. Only the maintainers can read either. Include what you found, how to reproduce it and which commit or version you used.

We will acknowledge the report, work on a fix in private and credit you in the release notes unless you ask us not to.

Areas where a report is most useful: the cloud saves client and protocol (`crates/cloud_http`, `docs/cloud-protocol.md`), the netplay wire format (`crates/netplay/src/wire`), loading replays, configs and saves from untrusted files, and the `linterna mcp` server's file access (it refuses paths outside its root).
