# Security policy

This source tree is an incomplete development release. No independent security
audit, production certification or supported release series exists yet.

Do not publish passwords, session cookies, tokens, databases, private keys,
full journal exports or exploit details in public issues. If the repository is
published with GitHub private vulnerability reporting enabled, use that channel.
Otherwise contact the actual repository maintainer privately before sending
sensitive details; this repository does not invent a security email address.

Include affected versions/commit, platform, minimum reproduction, impact and a
proposed mitigation. Keep destructive reproductions in disposable systems.

The API must never run as root. Sign-in uses Linux accounts through PAM, and only
members of `sudo` can turn on administrative access, with their password. Keep
that group and the helper's service allowlist small, and retain an independent
SSH/console recovery path. Use TLS or a private tunnel for remote access. The
helper's limited operation set does not make a compromised API harmless: it sees
passwords as they are typed and can use administrative sessions that are open.

See [security model](docs/security-model.md) for the implemented boundaries,
assumptions and unresolved work, and IMPLEMENTATION_STATUS.md for feature limits.
