CREATE TABLE catalog_seed_releases (
    version INTEGER PRIMARY KEY CHECK (version > 0)
);

CREATE TABLE catalog_skills (
    id BIGINT PRIMARY KEY CHECK (id BETWEEN 1 AND 4294967295),
    name TEXT NOT NULL CHECK (btrim(name) <> ''),
    parent_id BIGINT REFERENCES catalog_skills(id) DEFERRABLE INITIALLY DEFERRED,
    position INTEGER NOT NULL UNIQUE CHECK (position > 0)
);

CREATE TABLE catalog_goals (
    id TEXT PRIMARY KEY CHECK (id ~ '^[a-z0-9]+(-[a-z0-9]+)*$'),
    name TEXT NOT NULL CHECK (btrim(name) <> ''),
    category TEXT NOT NULL CHECK (category IN ('Role', 'Project', 'Stack')),
    description TEXT NOT NULL CHECK (btrim(description) <> ''),
    position INTEGER NOT NULL UNIQUE CHECK (position > 0)
);

CREATE TABLE catalog_goal_targets (
    goal_id TEXT NOT NULL REFERENCES catalog_goals(id) ON DELETE CASCADE,
    skill_id BIGINT NOT NULL REFERENCES catalog_skills(id),
    position INTEGER NOT NULL CHECK (position > 0),
    PRIMARY KEY (goal_id, skill_id),
    UNIQUE (goal_id, position)
);

CREATE TABLE catalog_practice (
    skill_id BIGINT PRIMARY KEY REFERENCES catalog_skills(id),
    exercise TEXT NOT NULL CHECK (btrim(exercise) <> ''),
    minutes BIGINT NOT NULL CHECK (minutes BETWEEN 1 AND 4294967295)
);
