UPDATE learning_lessons AS lesson
SET question_prompt = checks.prompt,
    choices = checks.choices,
    correct_choice = checks.correct_choice,
    explanation = checks.explanation
FROM (VALUES
    (7, 'What does products.filter(product => product.qty > 0) return when none of the products have stock?',
        ARRAY['The input array unchanged', 'A new empty array', 'The value undefined'], 1,
        'filter creates a new array containing only elements that pass the predicate. With no matches it returns an empty array.'),
    (13, 'An image declares EXPOSE 8000. What is still needed to reach the service on localhost:8080 from the Docker host?',
        ARRAY['Rename the image to localhost:8080', 'Run docker build with -p 8080:8000', 'Start the container with -p 127.0.0.1:8080:8000'], 2,
        'EXPOSE documents a container port. The -p flag on docker run publishes a mapping from a host address and port to the container port.'),
    (75, 'A CSV starts with sku,qty and its first record is A,7. What does csv.DictReader return for that record when reading the file normally?',
        ARRAY['{"sku": "A", "qty": "7"}', '{"sku": "A", "qty": 7}', '["sku", "qty"]'], 0,
        'DictReader uses the header as field names, and the default CSV reader does not convert numeric text to integers.'),
    (92, 'Which join preserves every product when some products have no matching stock row?',
        ARRAY['FROM products INNER JOIN stock ON stock.sku = products.sku', 'FROM products LEFT JOIN stock ON stock.sku = products.sku', 'FROM products CROSS JOIN stock'], 1,
        'A left join retains each row from products. Stock columns are NULL for products with no matching row.'),
    (221, 'An HTTP client requests an inventory item. Which part of the response tells the client whether the server found it?',
        ARRAY['The request method', 'The response Content-Type header', 'The response status code'], 2,
        'The status code describes the outcome. For example, 200 means success and 404 means the requested resource was not found.'),
    (377, 'Which request should retrieve an existing stock item without asking the server to change it?',
        ARRAY['GET /stock/A-17', 'POST /stock/A-17', 'DELETE /stock/A-17'], 0,
        'GET requests a representation of an existing resource. It is a safe HTTP method, so its requested semantics are read-only.')
) AS checks(skill_id, prompt, choices, correct_choice, explanation)
WHERE lesson.skill_id = checks.skill_id;

INSERT INTO learning_check_practice (skill_id, topic, exercise, success_check) VALUES
    (7, 'Filtering a JavaScript array', 'Filter a three-item stock list for positive quantities. Run the same filter on a list containing only zero quantities.', 'The first result contains only in-stock products. The second result is an empty array, and the inputs have the same entries they started with.'),
    (13, 'Publishing a container port', 'Run a local container whose service listens on port 8000. Publish the container port on host loopback at port 8080 and request its health endpoint.', 'A request to 127.0.0.1:8080 succeeds with the mapping. Running the same image without publishing the port leaves that host address unavailable.'),
    (75, 'Reading inventory CSV records', 'Read a small CSV with sku and qty columns using csv.DictReader. Convert quantity values to integers before adding them.', 'Print the first record to confirm the expected field names and check that quantities 7 and 12 add to 19.'),
    (92, 'Keeping unmatched rows in a SQL join', 'Create product and stock tables. Give two of three products a stock row, then join stock to products to show inventory for all three.', 'The result contains three products. The product without stock has NULL stock fields.'),
    (221, 'Reading HTTP status codes', 'Write a simple client that asks a local inventory API for a known SKU and then a missing SKU. Log each response status.', 'The known response shows 200, the missing response shows 404, and the client handles the two outcomes separately.'),
    (377, 'Selecting an HTTP method for a resource', 'Design a read-only stock endpoint and a POST endpoint for creating a stock item. Send two identical requests to the read endpoint.', 'Both read requests return the same representation without changing storage. The separate creation request changes storage.');

UPDATE learning_lessons
SET title = 'Publish a container port',
    url = 'https://docs.docker.com/engine/network/port-publishing/'
WHERE skill_id = 13;
