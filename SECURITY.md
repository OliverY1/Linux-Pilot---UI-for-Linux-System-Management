# Security policy

This source tree is an incomplete development release. No independent security
audit, production certification or supported release series exists yet.

Do not publish passwords, session cookies, setup tokens, databases, private keys,
full journal exports or exploit details in public issues. If the repository is
published with GitHub private vulnerability reporting enabled, use that channel.
Otherwise contact the actual repository maintainer privately before sending
sensitive details; this repository does not invent a security email address.

Include affected versions/commit, platform, minimum reproduction, impact and a
proposed mitigation. Keep destructive reproductions in disposable systems.

The API must never run as root. Installation grants no helper permissions. Keep
both application roles and root-owned helper grants minimal, and retain an
independent SSH/console recovery path. Use TLS or a private tunnel for remote
access. The helper's limited operation set and account protections do not make
a compromised API harmless: installed actor grants remain usable by that service.

See [security model](docs/security-model.md) for the implemented boundaries,
assumptions and unresolved work, and IMPLEMENTATION_STATUS.md for feature limits.
