-- Preserve existing account evidence and credential progress. Their IDs remain stable.
CREATE TABLE learning_lessons (
    skill_id BIGINT PRIMARY KEY CHECK (skill_id BETWEEN 1 AND 4294967295),
    publisher TEXT NOT NULL CHECK (publisher <> ''),
    title TEXT NOT NULL CHECK (title <> ''),
    url TEXT NOT NULL CHECK (url LIKE 'https://%'),
    question_prompt TEXT,
    choices TEXT[],
    correct_choice SMALLINT,
    explanation TEXT,
    CHECK (
        (question_prompt IS NULL AND choices IS NULL AND correct_choice IS NULL AND explanation IS NULL)
        OR (
            question_prompt IS NOT NULL AND choices IS NOT NULL AND correct_choice IS NOT NULL AND explanation IS NOT NULL
            AND cardinality(choices) >= 2 AND array_ndims(choices) = 1
            AND array_position(choices, NULL) IS NULL
            AND correct_choice >= 0 AND correct_choice < cardinality(choices)
        )
    )
);

INSERT INTO learning_lessons
    (skill_id, publisher, title, url, question_prompt, choices, correct_choice, explanation)
VALUES
    (1, 'PHP', 'Validate data with PHP filters', 'https://www.php.net/manual/en/book.filter.php', NULL, NULL, NULL, NULL),
    (4, 'Laravel', 'Request validation', 'https://laravel.com/docs/12.x/validation', 'Where should an inventory create request reject a negative quantity?', ARRAY['In validation with a minimum of zero before saving', 'In a view after the record is saved', 'In the route name'], 0, 'Validation protects persistence by rejecting invalid input before saving.'),
    (5, 'Oracle MySQL', 'Using EXPLAIN', 'https://dev.mysql.com/doc/refman/8.4/en/using-explain.html', NULL, NULL, NULL, NULL),
    (7, 'MDN', 'Filter an array', 'https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Array/filter', NULL, NULL, NULL, NULL),
    (9, 'React', 'Update arrays in state', 'https://react.dev/learn/updating-arrays-in-state', NULL, NULL, NULL, NULL),
    (10, 'Vue', 'Computed properties', 'https://vuejs.org/guide/essentials/computed.html', 'When does Vue reevaluate a cached computed list derived from a reactive search term?', ARRAY['On every call regardless of previous state', 'When a tracked reactive dependency changes', 'Only when the page is reloaded'], 1, 'Computed values are cached until their tracked reactive dependencies change.'),
    (13, 'Docker', 'Dockerfile overview', 'https://docs.docker.com/build/concepts/dockerfile/', NULL, NULL, NULL, NULL),
    (14, 'PostgreSQL', 'Tutorial on transactions', 'https://www.postgresql.org/docs/current/tutorial-transactions.html', 'Which command abandons all changes made since BEGIN in the current PostgreSQL transaction?', ARRAY['SAVEPOINT', 'ROLLBACK', 'COMMIT'], 1, 'ROLLBACK ends the transaction without applying its changes.'),
    (21, 'MDN', 'Accessibility on the web', 'https://developer.mozilla.org/en-US/docs/Learn_web_development/Core/Accessibility', 'Which markup gives a product search input a persistent accessible name?', ARRAY['A placeholder with the search text', 'A visible label whose for attribute matches the input id', 'An empty title attribute'], 1, 'A matching label and input ID associate the name with the control.'),
    (22, 'MDN', 'CSS Grid layout fundamentals', 'https://developer.mozilla.org/en-US/docs/Web/CSS/Guides/Grid_layout/Basic_concepts', NULL, NULL, NULL, NULL),
    (26, 'TypeScript', 'Everyday types', 'https://www.typescriptlang.org/docs/handbook/2/everyday-types.html', 'What happens when typed code passes ''5'' to a parameter declared quantity: number?', ARRAY['The type checker reports an argument type error', 'The compiler automatically converts the string', 'The type checker only warns at runtime'], 0, 'A string does not match the number parameter, so the checker reports the mismatch.'),
    (33, 'Node.js', 'File system promises', 'https://nodejs.org/api/fs.html#promises-api', NULL, NULL, NULL, NULL),
    (42, 'Flutter', 'Store simple data locally', 'https://docs.flutter.dev/cookbook/persistence/key-value', 'Which approach can restore a favorite after restarting a Flutter app?', ARRAY['Save its ID in a local key-value store', 'Keep the ID only in a widget State field', 'Keep the ID in the build method''s local variable'], 0, 'Local key-value storage persists simple values beyond the widget and app lifecycle.'),
    (49, 'Express', 'Error handling', 'https://expressjs.com/en/guide/error-handling/', 'Which Express middleware signature identifies an error handler?', ARRAY['(req, res)', '(req, res, next)', '(err, req, res, next)'], 2, 'Express uses the four-parameter signature to recognize error middleware.'),
    (52, 'Go', 'Test HTTP handlers with httptest', 'https://pkg.go.dev/net/http/httptest', 'Which type captures a Go handler response in an in-process test?', ARRAY['http.Transport', 'httptest.ResponseRecorder', 'http.Client'], 1, 'ResponseRecorder implements ResponseWriter and records status, headers and body for inspection.'),
    (56, 'Oracle', 'Java record classes', 'https://dev.java/learn/records/', NULL, NULL, NULL, NULL),
    (57, 'Django Software Foundation', 'Models and migrations', 'https://docs.djangoproject.com/en/6.0/intro/tutorial02/', 'After adding a field to a Django model, which command applies migration files to the database?', ARRAY['manage.py runserver', 'manage.py migrate', 'manage.py makemigrations'], 1, 'makemigrations writes migration files. migrate applies their changes to the database.'),
    (68, 'Microsoft Learn', 'ROLLBACK TRANSACTION in Transact-SQL', 'https://learn.microsoft.com/en-us/sql/t-sql/language-elements/rollback-transaction-transact-sql', NULL, NULL, NULL, NULL),
    (74, 'Postman', 'Write assertions in scripts', 'https://learning.postman.com/docs/tests-and-scripts/write-scripts/test-examples/', NULL, NULL, NULL, NULL),
    (75, 'Python', 'Read and write CSV files', 'https://docs.python.org/3/library/csv.html', NULL, NULL, NULL, NULL),
    (80, 'Spring', 'Building a RESTful web service', 'https://spring.io/guides/gs/rest-service', 'A Spring MVC GET endpoint returns a record. Which controller annotation lets Spring serialize that record into the response body?', ARRAY['@Entity', '@Configuration', '@RestController'], 2, '@RestController marks the class as a controller that writes return values into response bodies.'),
    (88, 'Kubernetes', 'Pod lifecycle and probes', 'https://kubernetes.io/docs/concepts/workloads/pods/pod-lifecycle/', 'Which probe lets Kubernetes delay sending service traffic to a starting container without restarting it for a failed check?', ARRAY['Liveness probe', 'Startup probe', 'Readiness probe'], 2, 'A failed readiness probe marks the Pod unready for traffic. Liveness failures trigger restarts.'),
    (91, 'Microsoft Learn', 'Get started with LINQ', 'https://learn.microsoft.com/en-us/dotnet/articles/csharp/programming-guide/concepts/linq/introduction-to-linq-queries', NULL, NULL, NULL, NULL),
    (92, 'PostgreSQL', 'Join tables in SQL', 'https://www.postgresql.org/docs/current/tutorial-join.html', NULL, NULL, NULL, NULL),
    (104, 'Microsoft Learn', 'Organize .NET projects with solutions', 'https://learn.microsoft.com/en-us/dotnet/core/tools/dotnet-sln', NULL, NULL, NULL, NULL),
    (110, 'Android Developers', 'The activity lifecycle', 'https://developer.android.com/guide/components/activities/activity-lifecycle', NULL, NULL, NULL, NULL),
    (113, 'Vercel', 'Next.js Server and Client Components', 'https://nextjs.org/docs/app/getting-started/server-and-client-components', 'Where should a search input''s onChange handler live in the Next.js App Router?', ARRAY['In a Client Component', 'In a Server Component that reads the database', 'In a static metadata export'], 0, 'Interactive React event handlers require a Client Component.'),
    (124, 'Android Developers', 'ViewModel saved state', 'https://developer.android.com/topic/libraries/architecture/viewmodel/viewmodel-savedstate', 'Which ViewModel facility can restore a small search query after system-initiated process recreation?', ARRAY['A private in-memory field', 'SavedStateHandle', 'An input hint'], 1, 'SavedStateHandle restores small values from saved instance state when Android recreates the process.'),
    (129, 'Tailwind CSS', 'Responsive design', 'https://tailwindcss.com/docs/responsive-design', NULL, NULL, NULL, NULL),
    (152, 'HashiCorp', 'Terraform plan', 'https://developer.hashicorp.com/terraform/cli/commands/plan', NULL, NULL, NULL, NULL),
    (156, 'Microsoft Learn', 'ASP.NET Core minimal APIs', 'https://learn.microsoft.com/en-us/aspnet/core/fundamentals/minimal-apis', 'Which minimal API registration maps a stock lookup to the GET method?', ARRAY['app.Run()', 'app.UseHttpsRedirection()', 'app.MapGet(''/stock/{sku}'', handler)'], 2, 'MapGet associates a route pattern and handler with the GET method.'),
    (167, 'NumPy', 'Absolute basics for beginners', 'https://numpy.org/doc/stable/user/absolute_beginners.html', NULL, NULL, NULL, NULL),
    (173, 'pandas', 'Calculate summary statistics', 'https://pandas.pydata.org/docs/getting_started/intro_tutorials/06_calculate_statistics.html', 'Which expression gives one summed quantity per SKU?', ARRAY['df.sort_values(''sku'')[''qty'']', 'df[''qty''].sum()', 'df.groupby(''sku'')[''qty''].sum()'], 2, 'Group by the SKU, then aggregate each group''s quantity values.'),
    (177, 'GitHub', 'Understand GitHub Actions workflows', 'https://docs.github.com/en/actions/get-started/understand-github-actions', NULL, NULL, NULL, NULL),
    (186, 'Dart', 'Encode and decode JSON', 'https://dart.dev/libraries/dart-convert', NULL, NULL, NULL, NULL),
    (204, 'The Linux man-pages project', 'Sending signals to processes', 'https://man7.org/linux/man-pages/man1/kill.1.html', NULL, NULL, NULL, NULL),
    (221, 'MDN', 'Overview of HTTP', 'https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/Overview', NULL, NULL, NULL, NULL),
    (256, 'MDN', 'Working with JSON', 'https://developer.mozilla.org/en-US/docs/Learn_web_development/Core/Scripting/JSON', NULL, NULL, NULL, NULL),
    (277, 'SQLite', 'SELECT syntax and examples', 'https://sqlite.org/lang_select.html', NULL, NULL, NULL, NULL),
    (315, 'pandas', 'Group data and interpret aggregations', 'https://pandas.pydata.org/docs/user_guide/groupby.html', NULL, NULL, NULL, NULL),
    (377, 'MDN', 'HTTP request methods', 'https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Methods', NULL, NULL, NULL, NULL),
    (386, 'Playwright', 'Test best practices', 'https://playwright.dev/docs/best-practices', NULL, NULL, NULL, NULL),
    (388, 'Android Developers', 'Design for different screen sizes', 'https://developer.android.com/develop/ui/compose/layouts/adaptive/support-different-display-sizes', NULL, NULL, NULL, NULL),
    (414, 'Playwright', 'Writing tests', 'https://playwright.dev/docs/writing-tests', NULL, NULL, NULL, NULL),
    (430, 'FastAPI', 'Request body models', 'https://fastapi.tiangolo.com/tutorial/body/', 'What lets FastAPI validate a JSON request body against a stock record schema?', ARRAY['A route parameter annotated with a Pydantic model', 'A return value annotated as str', 'A comment describing the intended payload'], 0, 'A Pydantic model parameter tells FastAPI to parse and validate the request body.'),
    (452, 'Jest', 'Getting started', 'https://jestjs.io/docs/getting-started', NULL, NULL, NULL, NULL),
    (521, 'Playwright', 'Web-first assertions', 'https://playwright.dev/docs/test-assertions', 'Which check retries while waiting for a filtered list to reach three items?', ARRAY['Read count once and use a plain equality comparison', 'await expect(items).toHaveCount(3)', 'Wait one fixed second and assume it passed'], 1, 'The locator assertion retries until the expected count is found or its timeout expires.'),
    (1159, 'Vite', 'Getting started', 'https://vite.dev/guide/', NULL, NULL, NULL, NULL),
    (1183, 'GitHub', 'Quickstart for GitHub Actions', 'https://docs.github.com/en/actions/get-started/quickstart', NULL, NULL, NULL, NULL),
    (1000000, 'The Rust Project', 'Recoverable errors with Result', 'https://doc.rust-lang.org/book/ch09-02-recoverable-errors-with-result.html', NULL, NULL, NULL, NULL),
    (1000001, 'Axum', 'Extract data from requests', 'https://docs.rs/axum/latest/axum/extract/index.html', 'A handler accepts Path and Json extractors. Which parameter must come last?', ARRAY['Json, because it consumes the request body', 'Path, because it reads the URI', 'Their order is always interchangeable'], 0, 'Parts extractors run first. The extractor that consumes the body is the last handler parameter.');

CREATE TABLE learning_credentials (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    issuer TEXT NOT NULL,
    url TEXT NOT NULL CHECK (url LIKE 'https://%'),
    goal_ids TEXT[] NOT NULL,
    milestones JSONB NOT NULL CHECK (jsonb_typeof(milestones) = 'array'),
    sort_order INTEGER NOT NULL UNIQUE
);

INSERT INTO learning_credentials (id, name, issuer, url, goal_ids, milestones, sort_order)
VALUES
    ('cka', 'Certified Kubernetes Administrator', 'CNCF and The Linux Foundation', 'https://www.cncf.io/training/certification/cka/', ARRAY['platform-engineer', 'site-reliability-engineer'], '[{"id":"review","label":"Review the official exam domains."},{"id":"lab","label":"Practice deployments, services, storage and troubleshooting in a local cluster."},{"id":"practice","label":"Complete a timed cluster administration practice session."}]', 0),
    ('az-900', 'Microsoft Certified: Azure Fundamentals', 'Microsoft', 'https://learn.microsoft.com/en-us/credentials/certifications/azure-fundamentals/', ARRAY['platform-engineer', 'csharp-dotnet', 'site-reliability-engineer'], '[{"id":"review","label":"Review the official AZ-900 skills outline."},{"id":"learn","label":"Finish the Microsoft Learn paths on cloud concepts, services and governance."},{"id":"practice","label":"Take an official practice assessment and revisit weak topics."}]', 1);
