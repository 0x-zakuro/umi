# Security Policy

## Reporting a Vulnerability

Please **do not open a public issue** for security vulnerabilities.

Instead, report security issues privately through GitHub's Security Advisories tab (`Security → Report a vulnerability`). Include:

- Umi version and build source
- Minimal steps to reproduce
- Potential impact

We will acknowledge and respond as quickly as possible.

---

## Supported Versions

Only the latest release receives security fixes.

---

## Security Boundaries

Because Umi runs with the privileges of the logged-in user and mediates desktop access, the highest-priority areas are:

- **D-Bus Interfaces** — Sender authorization on `org.umi.Shell1` and `org.freedesktop.impl.portal.*`
- **Lock Screen & Authentication** — `ext-session-lock` fail-closed behavior, PAM integration, and polkit agent
- **Screen Capture & File Portals** — Permission enforcement and isolation from sandboxed apps (Flatpak, Snap)
- **Untrusted File Parsing** — Archive extraction, images, PDFs, and desktop entries
