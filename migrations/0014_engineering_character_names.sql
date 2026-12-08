UPDATE character_choices AS choice
SET archetype = names.display_name
FROM (VALUES
    ('Cartographer', 'Stack Tracer'),
    ('Mechanist', 'Bug Wrangler'),
    ('Signal Keeper', 'Pager Tamer'),
    ('Archivist', 'Git Archaeologist')
) AS names(previous_name, display_name)
WHERE choice.archetype = names.previous_name;
