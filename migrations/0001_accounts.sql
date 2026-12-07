CREATE TABLE accounts (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 60),
    email TEXT NOT NULL UNIQUE CHECK (email = lower(email) AND octet_length(email) <= 254),
    password_hash TEXT NOT NULL
);

CREATE TABLE auth_sessions (
    digest BYTEA PRIMARY KEY CHECK (octet_length(digest) = 32),
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ NOT NULL
);
CREATE INDEX auth_sessions_account ON auth_sessions(account_id);
CREATE INDEX auth_sessions_expiry ON auth_sessions(expires_at);
