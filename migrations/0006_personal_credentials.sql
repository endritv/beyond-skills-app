CREATE TABLE learning_personal_credentials (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120),
    issuer TEXT NOT NULL CHECK (char_length(issuer) BETWEEN 1 AND 120),
    url TEXT NOT NULL CHECK (url LIKE 'https://%' AND char_length(url) <= 2048),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    milestones JSONB NOT NULL DEFAULT '[
        {"id":"review","label":"Review the issuer’s requirements and assessment format."},
        {"id":"practice","label":"Complete a practice activity aligned with the requirements."},
        {"id":"assess","label":"Take the assessment or submit the required work."}
    ]'::JSONB CHECK (jsonb_typeof(milestones) = 'array')
);

CREATE INDEX learning_personal_credentials_account
    ON learning_personal_credentials (account_id, created_at, id);
