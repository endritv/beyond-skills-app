CREATE TABLE learning_choice_practice (
    skill_id BIGINT NOT NULL REFERENCES learning_lessons(skill_id) ON DELETE CASCADE,
    choice_index SMALLINT NOT NULL CHECK (choice_index >= 0),
    question_prompt TEXT NOT NULL CHECK (btrim(question_prompt) <> ''),
    choice_text TEXT NOT NULL CHECK (btrim(choice_text) <> ''),
    topic TEXT NOT NULL CHECK (btrim(topic) <> ''),
    exercise TEXT NOT NULL CHECK (btrim(exercise) <> ''),
    success_check TEXT NOT NULL CHECK (btrim(success_check) <> ''),
    choice_key TEXT GENERATED ALWAYS AS (
        md5(choice_index::text || ':' || length(question_prompt)::text || ':' || question_prompt || choice_text)
    ) STORED,
    PRIMARY KEY (skill_id, choice_index),
    UNIQUE (skill_id, choice_key)
);

ALTER TABLE learning_evidence ADD COLUMN last_wrong_choice_key TEXT;
