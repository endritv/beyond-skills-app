CREATE TABLE auth_password_resets (
    account_id UUID PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    digest BYTEA NOT NULL UNIQUE CHECK (octet_length(digest) = 32),
    expires_at TIMESTAMPTZ NOT NULL
);
