use super::{AXUM, Goal, GoalCategory, RUST, Skill, WORKING};

pub(super) fn destinations() -> Vec<Goal> {
    vec![
        Goal {
            id: "frontend-developer",
            name: "Frontend Developer",
            category: GoalCategory::Role,
            description: "Build accessible interfaces and verify key interactions in the browser.",
            targets: &[21, 22, 26, 9, 521],
        },
        Goal {
            id: "inventory-api",
            name: "Inventory API",
            category: GoalCategory::Project,
            description: "Store product stock in PostgreSQL and expose it through a containerized FastAPI service.",
            targets: &[377, 430, 14, 13],
        },
        Goal {
            id: "python-data-stack",
            name: "Python Data Stack",
            category: GoalCategory::Stack,
            description: "Turn raw CSV data into a repeatable analysis with SQLite, NumPy and pandas.",
            targets: &[75, 277, 167, 173, 315],
        },
        Goal {
            id: "react-typescript",
            name: "React and TypeScript",
            category: GoalCategory::Stack,
            description: "Build and test a typed component app with React, Vite and Jest.",
            targets: &[26, 9, 1159, 452],
        },
        Goal {
            id: "node-express",
            name: "Node.js and Express",
            category: GoalCategory::Stack,
            description: "Build a JavaScript API with Express routes, JSON responses and explicit error handling.",
            targets: &[33, 377, 49, 256],
        },
        Goal {
            id: "nextjs",
            name: "Next.js",
            category: GoalCategory::Stack,
            description: "Build a typed React app with server-rendered product pages and a missing-product state.",
            targets: &[26, 9, 113],
        },
        Goal {
            id: "vue",
            name: "Vue.js",
            category: GoalCategory::Stack,
            description: "Build a responsive Vue catalog with computed data, Tailwind and Vite.",
            targets: &[10, 129, 1159],
        },
        Goal {
            id: "python-django",
            name: "Python and Django",
            category: GoalCategory::Stack,
            description: "Model inventory in Django and persist it in SQLite while exposing a small JSON API.",
            targets: &[75, 277, 377, 57],
        },
        Goal {
            id: "java-spring",
            name: "Java and Spring Boot",
            category: GoalCategory::Stack,
            description: "Build a Spring Boot service with typed inputs and durable PostgreSQL records.",
            targets: &[56, 377, 80, 14],
        },
        Goal {
            id: "php-laravel",
            name: "PHP and Laravel",
            category: GoalCategory::Stack,
            description: "Build a small Laravel application with request validation and MySQL persistence.",
            targets: &[1, 5, 4],
        },
        Goal {
            id: "go-service",
            name: "Go HTTP Service",
            category: GoalCategory::Project,
            description: "Ship a small Go service with JSON responses and a container health check.",
            targets: &[52, 377, 256, 13],
        },
        Goal {
            id: "csharp-dotnet",
            name: "C# and .NET",
            category: GoalCategory::Stack,
            description: "Use C# and .NET to build an API backed by SQL Server.",
            targets: &[91, 377, 156, 68],
        },
        Goal {
            id: "flutter-dart",
            name: "Flutter and Dart",
            category: GoalCategory::Stack,
            description: "Build a mobile flow in Dart with Flutter widgets and a saved favorite.",
            targets: &[388, 186, 42],
        },
        Goal {
            id: "kotlin-android",
            name: "Kotlin for Android",
            category: GoalCategory::Stack,
            description: "Build an Android screen and preserve its state across recreation with Kotlin.",
            targets: &[388, 110, 124],
        },
        Goal {
            id: "platform-engineer",
            name: "Platform Engineer",
            category: GoalCategory::Role,
            description: "Build a reproducible container delivery workflow with CI and Kubernetes rollout checks.",
            targets: &[204, 13, 1183, 88, 152],
        },
        Goal {
            id: "rust-web-api",
            name: "Rust Web API",
            category: GoalCategory::Project,
            description: "Build a local API with Rust, Axum and SQLite.",
            targets: &[RUST, 377, AXUM, 277],
        },
        Goal {
            id: "quality-engineer",
            name: "Quality Engineer",
            category: GoalCategory::Role,
            description: "Turn a test plan into repeatable API and browser checks that run on every push.",
            targets: &[386, 74, 521, 1183],
        },
    ]
}

pub(super) fn practice(skill: &Skill, required: u8) -> (String, u32) {
    let (exercise, minutes) = match skill.id {
        1 => (
            "Write a PHP function that reads a quantity from a form payload. Verify that it returns an integer for valid input and a clear error for a negative quantity.",
            35,
        ),
        4 => (
            "Create a Laravel product migration and a controller that saves validated stock. Submit one valid and one invalid request, then inspect the database.",
            65,
        ),
        5 => (
            "Create a products table and load five rows into MySQL. Add an index on the SKU column and use EXPLAIN to check a SKU lookup.",
            45,
        ),
        7 => (
            "Filter an array of product objects by stock count. Verify that an empty array returns no results.",
            25,
        ),
        9 => (
            "Build a React product list with a search input and an empty-results state. Verify that changing the query updates the list.",
            55,
        ),
        10 => (
            "Build a Vue product filter using a computed property. Check that the count updates when the query changes.",
            45,
        ),
        13 => (
            "Package a small API in a Docker image. Run a fresh container and verify that its health endpoint responds through a mapped port.",
            50,
        ),
        14 => (
            "Create PostgreSQL product and stock tables with a foreign key. Roll back a stock update and verify that the original quantity survives.",
            55,
        ),
        21 => (
            "Build a product filter form with a visible label, a search field and a submit button. Verify that every control works by keyboard.",
            35,
        ),
        22 => (
            "Style a product list as a responsive grid. Check that it fits a narrow phone viewport without horizontal scrolling.",
            40,
        ),
        26 => (
            "Type an inventory record and a function that updates its quantity. Run the type checker against valid input and an invalid string quantity.",
            45,
        ),
        33 => (
            "Write a Node.js script that loads a stock file asynchronously and prints a total. Run it against a valid file and a missing file.",
            35,
        ),
        42 => (
            "Build a Flutter item list with a favorite toggle and store the selected item locally. Restart the app and confirm the favorite is restored.",
            60,
        ),
        49 => (
            "Build an Express route that looks up a product by SKU. Check that the route returns distinct responses for known and missing SKUs.",
            45,
        ),
        52 => (
            "Write a Go net/http handler that serializes an inventory item as JSON. Use httptest to verify its response status and body for a found and missing SKU.",
            55,
        ),
        56 => (
            "Implement an inventory reservation method with Java records and collections. Run unit tests for a successful reservation and insufficient stock.",
            45,
        ),
        57 => (
            "Create a Django Product model and migrate a SQLite database. Add a JSON view for one product and test the returned data and a missing SKU with Django's test client.",
            65,
        ),
        68 => (
            "In a local SQL Server database, write a transaction that updates stock and captures the prior value. Roll it back and query the original row to verify recovery.",
            55,
        ),
        70 => (
            "Define a GraphQL product type and add a query to look up a product by SKU. Run the query requesting a subset of its fields.",
            45,
        ),
        74 => (
            "Create a Postman collection for inventory lookup. Add an assertion for a product response and a second assertion for a missing SKU.",
            35,
        ),
        75 => (
            "Read inventory counts from a CSV file and total them by product. Add a test for a row with a missing quantity.",
            35,
        ),
        80 => (
            "Create a Spring Boot stock endpoint with DTO validation and a PostgreSQL repository. Test that a posted item is retrievable and a negative quantity is rejected.",
            65,
        ),
        88 => (
            "Deploy a small service to a local Kubernetes cluster with a readiness probe. Change its image, follow the rollout and verify that the service still responds.",
            65,
        ),
        91 => (
            "Model inventory items as C# records and use LINQ to find stock below a threshold. Add tests for a below-threshold item and one at the threshold.",
            40,
        ),
        92 => (
            "Create two small related tables and join them to find inventory totals. Verify that a product with no stock rows still appears.",
            30,
        ),
        104 => (
            "Create a .NET solution with a class library and a test project. Run the tests and confirm that a changed expected value produces a clear failing assertion.",
            35,
        ),
        110 => (
            "Create an Android screen that displays a stock count. Rotate the emulator and record how the screen and its state behave during recreation.",
            40,
        ),
        113 => (
            "Build a Next.js route that renders a product by SKU. Verify that an unknown SKU shows the page's missing-product state.",
            55,
        ),
        124 => (
            "Store a product search query in a Kotlin ViewModel with saved state. Recreate the Android activity and verify that the restored query still filters the list.",
            55,
        ),
        129 => (
            "Build a responsive product grid with Tailwind utilities. Verify the number of columns at two breakpoints and the keyboard focus style.",
            40,
        ),
        152 => (
            "Declare a local file resource in Terraform and inspect its plan. Apply the plan, run it again and verify that the second plan reports no changes.",
            45,
        ),
        156 => (
            "Build an ASP.NET Core minimal API that loads a stock record from SQL Server. Verify a found record, a missing SKU and a canceled request.",
            60,
        ),
        167 => (
            "Represent seven days of stock changes in a NumPy array. Compute running totals and verify the result against a hand-calculated example.",
            40,
        ),
        173 => (
            "Load a CSV into pandas, clean missing quantities and group sales by product. Compare the three highest totals with a manual calculation.",
            50,
        ),
        177 => (
            "Write a repeatable build checklist for a small service. Include a health check and verify your recovery steps after a simulated failed deployment.",
            30,
        ),
        186 => (
            "Parse an item JSON object into a typed Dart class. Test a valid object and a malformed object with the quantity missing.",
            35,
        ),
        204 => (
            "Run a small service on Linux, identify its listening port and send a termination signal. Check that the service exits and releases the port.",
            35,
        ),
        221 => (
            "Describe a stock lookup request and its expected response in JSON. Include an example with a missing product and check both examples against the contract.",
            25,
        ),
        233 => (
            "Create a branch and make two focused commits. Merge the branch and inspect the resulting history to verify the changes landed.",
            30,
        ),
        256 => (
            "Write a JSON example of an inventory response with nested products. Parse it, change a quantity and verify that the serialized result parses again.",
            25,
        ),
        277 => (
            "Import sample inventory rows into a SQLite database and write a query that reports products below a reorder threshold. Check the boundary case.",
            45,
        ),
        315 => (
            "Write a stockout metric, calculate it for two sample weeks and explain which products contributed most to the change.",
            45,
        ),
        377 => (
            "Design GET and POST endpoints for an inventory API. Write example responses for a created record, an invalid quantity and a missing product.",
            45,
        ),
        386 => (
            "Write a test checklist for a product search form. Include no matches, inconsistent casing and whitespace, then record expected and actual results.",
            25,
        ),
        388 => (
            "Sketch a mobile item detail flow with loading, empty and error states. Walk through it at phone size and verify each state gives a clear next action.",
            30,
        ),
        414 => (
            "Automate repeatable tests for a product search, including a query with no matches. Confirm the suite detects an intentionally incorrect result.",
            35,
        ),
        430 => (
            "Build a FastAPI endpoint with typed stock input. Test that valid input creates a record and that malformed input returns a validation error.",
            60,
        ),
        452 => (
            "Write Jest tests for a stock adjustment function. Cover a valid change and a change that would reduce stock below zero.",
            35,
        ),
        521 => (
            "Write a Playwright test that filters a product list by typing into its labeled search field. Assert on the result count and the no-results message.",
            50,
        ),
        1159 => (
            "Create a Vite app with a product list and run its production build. Preview the build and verify that the product list renders.",
            35,
        ),
        1183 => (
            "Set up a GitHub Actions workflow to run a sample app's tests on push. Verify a passing run and a run with a deliberately failing test.",
            45,
        ),
        RUST => (
            "Write a Rust function that parses stock quantities into a Result. Test valid input, invalid input and a quantity outside the allowed range.",
            45,
        ),
        AXUM => (
            "Build an Axum router with an inventory endpoint backed by SQLite. Use an in-process router test to verify JSON output and the status for a missing SKU.",
            65,
        ),
        _ => {
            let exercise = format!(
                "Use a documented {} example to build a small demo. Change one input, predict the result and record how the actual result compares.",
                skill.name
            );
            return (exercise, if required == WORKING { 40 } else { 25 });
        }
    };
    (exercise.into(), minutes)
}
