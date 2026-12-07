CREATE TABLE profiles (
    id UUID PRIMARY KEY,
    owner_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    version BIGINT NOT NULL CHECK (version > 0),
    profile JSONB NOT NULL,
    completed JSONB NOT NULL,
    UNIQUE (id, owner_id)
);

CREATE INDEX profiles_owner ON profiles (owner_id);
CREATE INDEX profiles_public_map ON profiles ((profile ->> 'goal_id'), owner_id);

CREATE TABLE profile_activity (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    profile_id UUID NOT NULL,
    owner_id UUID NOT NULL,
    at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    event JSONB NOT NULL,
    FOREIGN KEY (profile_id, owner_id) REFERENCES profiles(id, owner_id) ON DELETE CASCADE
);

CREATE INDEX profile_activity_recent ON profile_activity (profile_id, owner_id, id DESC);
