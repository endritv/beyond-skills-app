CREATE TABLE character_choices (
    id TEXT PRIMARY KEY,
    archetype TEXT NOT NULL,
    variant TEXT NOT NULL CHECK (variant IN ('Male', 'Female')),
    portrait TEXT NOT NULL,
    veteran_portrait TEXT GENERATED ALWAYS AS ('/characters/' || id || '-veteran.webp') STORED,
    position SMALLINT NOT NULL UNIQUE CHECK (position > 0),
    UNIQUE (archetype, variant)
);

INSERT INTO character_choices (id, archetype, variant, portrait, position) VALUES
    ('cartographer-male', 'Cartographer', 'Male', '/characters/cartographer-male.webp', 1),
    ('cartographer-female', 'Cartographer', 'Female', '/characters/cartographer-female.webp', 2),
    ('mechanist-male', 'Mechanist', 'Male', '/characters/mechanist-male.webp', 3),
    ('mechanist-female', 'Mechanist', 'Female', '/characters/mechanist-female.webp', 4),
    ('signal-keeper-male', 'Signal Keeper', 'Male', '/characters/signal-keeper-male.webp', 5),
    ('signal-keeper-female', 'Signal Keeper', 'Female', '/characters/signal-keeper-female.webp', 6),
    ('archivist-male', 'Archivist', 'Male', '/characters/archivist-male.webp', 7),
    ('archivist-female', 'Archivist', 'Female', '/characters/archivist-female.webp', 8);

ALTER TABLE accounts ADD COLUMN character_id TEXT REFERENCES character_choices(id);
