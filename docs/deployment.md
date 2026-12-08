# Run and operate Switchyard

The account edition serves the map directory and private routes from one origin. Docker publishes the app on loopback port 3108 and keeps PostgreSQL on the internal network. For shared hosting, put a TLS reverse proxy in front of that port and set the exact public HTTPS origin. Never forward the offline edition.

| Setting | Where to set it | Purpose |
|---|---|---|
| `SWITCHYARD_ORIGIN` | App environment | Exact browser origin used to validate writes. HTTP is accepted only for loopback. HTTPS enables the secure host-only session cookie. |
| `SWITCHYARD_HTTP_PORT` | Compose environment | Local published port, 3108 by default. The helper derives the default origin from it. |
| `SWITCHYARD_ACCOUNT_ORIGIN` | Offline app environment, optional | Show a **Developer accounts** link to the configured account edition. Use HTTPS or a loopback HTTP origin. |
| `DATABASE_URL` | App environment or deployment secret | PostgreSQL connection string. Compose supplies a credential-free address. |
| `SWITCHYARD_DATABASE_PASSWORD_FILE` | App environment | Path to the database password mounted by the secret manager. Compose mounts it read-only. |
| `SWITCHYARD_BIND`, `SWITCHYARD_PORT` | App environment | HTTP listener inside the service. Compose binds the container interface and publishes only on host loopback. |
| `OLLAMA_HOST`, `OLLAMA_MODEL` | App environment | Address and tag of the model. Compose uses the host machine and port 11434 by default. Without a working model, the next exercise remains available. |
| `TEST_DATABASE_URL` | Test process | A disposable PostgreSQL database for Rust and browser tests. Browser fixtures register synthetic accounts. Keep this separate from learner data. |

## Credentials and backups

The Compose helper creates a random database password once. Its parent directory is private to the local user. The secret file is readable by the application and database container users through their individual mounts. PostgreSQL grants the application role ownership of its database and no cluster administration privileges.

Keep the secret and database backups outside the checkout. Use PostgreSQL tools such as `pg_dump` to take a logical backup and test restoration to a separate instance. Removing the named volume deletes saved accounts and progress. To rotate a database credential, update the role password and the mounted secret as one maintenance operation and restart the app. Changing the local file alone cannot change an initialized database role.

## Account security

Registration accepts a display name, email and password. Passwords are salted and hashed with Argon2id. Sign-in issues a random session token in an HttpOnly cookie. PostgreSQL stores the token digest and expiry. Sessions expire after seven days. Signing out revokes that browser session, and devices signed in independently retain their own sessions. Same-origin checks and a required request header protect browser writes. Authentication attempts and concurrent password hashes are bounded. [OWASP password storage](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html) · [OWASP sessions](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html)

## Password reset email

Local Compose sends reset messages to [your development inbox](http://127.0.0.1:8125). Use a made-up address, choose **Forgot password** on the sign-in form, then open the newest email addressed to that account. The link lasts an hour. Requesting another link replaces it. After setting a new password, sign in again on each device.

For a public deployment set `SWITCHYARD_ORIGIN` to the public HTTPS origin and `SWITCHYARD_MAIL_FROM` to an address your SMTP provider accepts. Mount the provider’s SMTP connection URL as a secret and point `SWITCHYARD_SMTP_URL_FILE` at its path inside the app container. The file takes precedence over `SWITCHYARD_SMTP_URL`. Use `smtps://` for implicit TLS or `smtp://` with `?tls=required` for STARTTLS. Percent-encode credentials in the URL. Deliver a trial reset to a mailbox you control before inviting learners.

The hosted coach accepts one active request and five admitted requests per rolling minute per account in each application process. An unavailable model still uses one request. A failed authorization check never calls the model.

## Dependency and release checks

Every push and pull request runs the PostgreSQL and offline tests, Chromium journeys and a Compose startup/restart job. A separate workflow runs RustSec against `Cargo.lock` and npm audit against the JavaScript lockfile. It runs weekly as well, since new advisories can appear after a release. Dependabot checks the Rust, JavaScript, container and Actions manifests. [RustSec](https://rustsec.org/) · [npm audit](https://docs.npmjs.com/cli/v11/commands/npm-audit/)

The security job scans Git history with a pinned Gitleaks image, read-only repository access, disabled container networking and redacted findings. [Gitleaks](https://github.com/gitleaks/gitleaks)
