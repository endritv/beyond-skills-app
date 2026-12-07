CREATE TABLE learning_evidence (
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    skill_id BIGINT NOT NULL CHECK (skill_id BETWEEN 1 AND 4294967295),
    attempts BIGINT NOT NULL CHECK (attempts > 0),
    passed_at TIMESTAMPTZ,
    PRIMARY KEY (account_id, skill_id)
);

CREATE TABLE learning_credential_progress (
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    credential_id TEXT NOT NULL,
    item_id TEXT NOT NULL,
    PRIMARY KEY (account_id, credential_id, item_id)
);
