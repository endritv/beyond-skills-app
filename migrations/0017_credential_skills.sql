ALTER TABLE learning_credentials
    ADD COLUMN skill_ids BIGINT[] NOT NULL DEFAULT '{}';

-- Attach existing tracks only when the issuer identity still matches the original seed.
UPDATE learning_credentials AS credential
SET skill_ids = ARRAY[original.skill_id]::BIGINT[]
FROM (VALUES
    ('cka', 'Certified Kubernetes Administrator', 'CNCF and The Linux Foundation', 'https://www.cncf.io/training/certification/cka/', 88),
    ('az-900', 'Microsoft Certified: Azure Fundamentals', 'Microsoft', 'https://learn.microsoft.com/en-us/credentials/certifications/azure-fundamentals/', 103)
) AS original(id, name, issuer, url, skill_id)
WHERE (credential.id, credential.name, credential.issuer, credential.url) =
      (original.id, original.name, original.issuer, original.url);

WITH seed(position, id, name, issuer, url, skill_id, exercise, practice) AS (VALUES
    (1, 'pcep', 'PCEP – Certified Entry-Level Python Programmer', 'Python Institute', 'https://pythoninstitute.org/pcep', 75,
        'Write a function that counts words in a list using a dictionary.',
        'Handle an empty list and a missing dictionary key, then try timed questions from the official syllabus.'),
    (2, 'sql-basic', 'SQL (Basic)', 'HackerRank', 'https://www.hackerrank.com/skills-verification/sql_basic', 92,
        'Query a sample orders table for totals per customer and use HAVING to filter the totals.',
        'Join orders to customers and check the result against a small hand-calculated dataset.'),
    (3, 'javascript-basic', 'JavaScript (Basic)', 'HackerRank', 'https://www.hackerrank.com/skills-verification/javascript_basic', 7,
        'Build a counter with a closure and confirm that two counters keep independent state.',
        'Create a small promise chain and check the output when a promise resolves and when it rejects.'),
    (4, 'pced', 'PCED – Certified Entry-Level Data Analyst with Python', 'Python Institute', 'https://pythoninstitute.org/pced', 315,
        'Clean a CSV with missing and duplicate rows and record which rows you changed.',
        'Compute and interpret grouped statistics, then check one result against the raw rows.'),
    (5, 'react-basic', 'React (Basic)', 'HackerRank', 'https://www.hackerrank.com/skills-verification/react_basic', 9,
        'Render a filtered list in React using props, component state and stable item keys.',
        'Use an event handler to update the list and verify the component also handles an empty result.'),
    (6, 'java-basic', 'Java (Basic)', 'HackerRank', 'https://www.hackerrank.com/skills-verification/java_basic', 56,
        'Model a small inventory item in a Java class and store several instances in a collection.',
        'Parse an input string and handle an invalid value with an exception.'),
    (7, 'golang-basic', 'Go (Basic)', 'HackerRank', 'https://www.hackerrank.com/skills-verification/golang_basic', 52,
        'Use a Go map to count repeated values from a slice and verify the counts with a test.',
        'Write a function that returns an error for invalid input and test the error path.'),
    (8, 'csharp-basic', 'C# (Basic)', 'HackerRank', 'https://www.hackerrank.com/skills-verification/c_sharp_basic', 91,
        'Create a C# class and populate a typed collection with several instances.',
        'Query the collection with LINQ and test the expected output for matching and empty inputs.'),
    (9, 'github-actions', 'GitHub Actions', 'GitHub', 'https://learn.microsoft.com/en-us/credentials/certifications/github-actions/', 1183,
        'Configure a workflow that runs tests on pull requests and publishes an artifact.',
        'Introduce a failing test and trace the failure to its step using the workflow logs.'),
    (10, 'terraform-associate', 'HashiCorp Certified: Terraform Associate', 'HashiCorp', 'https://developer.hashicorp.com/certifications/terraform-associate', 152,
        'Use a temporary Terraform project to plan and apply a change to a local file resource.',
        'Inspect the resulting state, change an input variable and review the new plan before destroying the resource.'),
    (11, 'zend-php', 'Zend Certified PHP Engineer', 'Zend', 'https://www.zend.com/training/php-certification-exam', 1,
        'Write a typed PHP function that normalizes rows containing optional fields.',
        'Exercise the function with an empty row and invalid values, then review input handling in the exam guide.'),
    (12, 'flutter-pathway-badge', 'Build Apps with Flutter (pathway badge)', 'Google Developer Program', 'https://developers.google.com/profile/badges/playlists/intro-to-flutter', 42,
        'Build a Flutter screen with a button that changes a widget when tapped.',
        'Complete the Build Apps with Flutter pathway and its quiz to earn the badge.'),
    (13, 'kotlin-fundamentals-badge', 'Kotlin Fundamentals (pathway badge)', 'Google Developer Program', 'https://developers.google.com/profile/badges/playlists/android/android-basics-compose-unit-2-pathway-1', 124,
        'Model an inventory item as a Kotlin class and use a lambda to filter a list of items.',
        'Complete the Kotlin Fundamentals pathway and its quiz to earn the badge.')
),
available AS (
    SELECT candidate AS sort_order, row_number() OVER (ORDER BY candidate) AS position
    FROM generate_series(0, (SELECT count(*)::INTEGER FROM learning_credentials) +
                            (SELECT count(*)::INTEGER FROM seed) - 1) AS slots(candidate)
    WHERE NOT EXISTS (SELECT 1 FROM learning_credentials WHERE sort_order = candidate)
)
INSERT INTO learning_credentials (id, name, issuer, url, goal_ids, skill_ids, milestones, sort_order)
SELECT seed.id, seed.name, seed.issuer, seed.url, ARRAY[]::TEXT[], ARRAY[seed.skill_id]::BIGINT[],
       jsonb_build_array(
           jsonb_build_object('id', 'review', 'label', 'Review the topics and requirements on the issuer''s page.'),
           jsonb_build_object('id', 'lab', 'label', seed.exercise),
           jsonb_build_object('id', 'practice', 'label', seed.practice)
       ),
       available.sort_order
FROM seed
JOIN available USING (position)
ON CONFLICT (id) DO NOTHING;
