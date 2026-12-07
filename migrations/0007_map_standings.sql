CREATE TABLE map_standings (
    owner_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    goal_id TEXT NOT NULL REFERENCES catalog_goals(id) ON DELETE CASCADE,
    PRIMARY KEY (owner_id, goal_id)
);

CREATE INDEX map_standings_by_goal ON map_standings (goal_id, owner_id);
