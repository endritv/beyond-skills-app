ALTER TABLE learning_lessons ADD COLUMN wrong_choice_feedback TEXT[];

ALTER TABLE learning_lessons ADD CONSTRAINT learning_lessons_wrong_choice_feedback_shape CHECK (
    wrong_choice_feedback IS NULL OR (
        question_prompt IS NOT NULL
        AND array_ndims(wrong_choice_feedback) = 1
        AND array_lower(wrong_choice_feedback, 1) = 1
        AND cardinality(wrong_choice_feedback) = cardinality(choices)
        AND array_positions(wrong_choice_feedback, NULL) = ARRAY[correct_choice + 1]
        AND array_position(wrong_choice_feedback, '') IS NULL
    )
);

-- These arrays follow the zero-based answer order, with NULL in the correct slot.
UPDATE learning_lessons AS lesson SET wrong_choice_feedback = hints.feedback
FROM (VALUES
    (4, ARRAY[NULL,
        'A view displays the result after the write has happened. Find the stage that can stop invalid data from reaching storage.',
        'The route name identifies a route. It does not inspect the submitted quantity.']),
    (7, ARRAY[
        'The method does not mutate the input array. What matters here is what its return value contains.',
        NULL,
        'An empty set of matches is still a result. Check the return type of filter.']),
    (10, ARRAY[
        'Computed values are cached. Compare a read with unchanged state to a read after the search term changes.',
        NULL,
        'A reactive search term can change during the same page visit. A reload is not needed to observe it.']),
    (13, ARRAY[
        'An image name identifies what to start. It does not create a connection between the host and the container.',
        'Building produces an image. Think about when a running container actually gets a host port.',
        NULL]),
    (14, ARRAY[
        'A savepoint marks a position inside an open transaction. Creating one does not undo changes or end the transaction.',
        NULL,
        'Committing applies the transaction changes. Look for the action that abandons them instead.']),
    (21, ARRAY[
        'A placeholder can disappear when someone types. Look for a label that stays associated with the field.',
        NULL,
        'An empty title provides no text for the input name. Think about what a person can still read after typing.']),
    (26, ARRAY[NULL,
        'A type annotation does not add a conversion. Ask whether the quoted value already has the required type.',
        'The type checker analyzes the code before it runs. A runtime warning would come too late for that check.']),
    (42, ARRAY[NULL,
        'Widget state lives in memory. A fresh app process starts without that instance.',
        'A build-local variable is even shorter-lived than the widget. It will not survive an app restart.']),
    (49, ARRAY[
        'The request and response are also available to ordinary handlers. This signature does not distinguish an error handler.',
        'Ordinary middleware can receive next. Look for the extra parameter that carries the reported error.',
        NULL]),
    (52, ARRAY[
        'A transport sends client requests. This test calls the handler directly and needs something to record what it writes.',
        NULL,
        'A client makes HTTP requests. An in-process handler test can inspect its response without sending a network request.']),
    (57, ARRAY[
        'Starting the development server serves the application. It does not apply pending schema changes.',
        NULL,
        'Generating migration files describes the changes. The database has not been updated at that point.']),
    (75, ARRAY[NULL,
        'The field arrives as numeric-looking text. Default CSV reading does not infer a number type.',
        'Those are the header names. Think about how the data row supplies a value for each name.']),
    (80, ARRAY[
        'This marks a persistence entity. It does not tell Spring MVC where to put a handler return value.',
        'A configuration class defines application setup. It does not make a route return its record as a response body.',
        NULL]),
    (88, ARRAY[
        'Repeated liveness failures can restart a container. The goal here is to keep it running while withholding traffic.',
        'A startup probe gates the other probes during startup. The question is about the signal used to decide whether to send service traffic.',
        NULL]),
    (92, ARRAY[
        'An inner join drops rows without a match. Trace what happens to a product whose SKU is absent from stock.',
        NULL,
        'A cross join pairs every product with every stock row. It does not associate stock with the matching product SKU.']),
    (113, ARRAY[NULL,
        'Server data can supply the product list. The input event happens in the browser after the server has rendered the page.',
        'Static metadata describes the page. It cannot respond when the user changes an input.']),
    (124, ARRAY[
        'The field belongs to a particular view-model instance. If the system recreates the process, that in-memory instance is gone.',
        NULL,
        'An input hint is placeholder text. It does not store a query previously typed by the user.']),
    (156, ARRAY[
        'Starting the app does not associate a path and HTTP verb with a specific handler.',
        'HTTPS redirection changes the scheme for a request. It does not register a stock lookup route.',
        NULL]),
    (173, ARRAY[
        'Sorting places similar rows together. It leaves each quantity as a separate value.',
        'A sum over the whole column returns one total. Decide which column separates the totals you need.',
        NULL]),
    (221, ARRAY[
        'The method describes what the client asks the server to do. The result comes back in the response.',
        'Content-Type describes how to interpret the response body. A JSON response can carry either a found item or an error.',
        NULL]),
    (377, ARRAY[NULL,
        'This method asks the server to process the request and can create or change state. Look for the retrieval method.',
        'This method requests removal of a resource. The client only wants to read an existing item.']),
    (430, ARRAY[NULL,
        'The return annotation describes what the handler produces. Incoming JSON needs a schema on the input side.',
        'A comment can explain the expected structure to a reader. It cannot validate an incoming request.']),
    (521, ARRAY[
        'A single count can snapshot the list before it has updated. Look for a check that reevaluates the rendered count.',
        NULL,
        'A fixed sleep waits without verifying that the rows arrived. Its duration may be too short or longer than needed.']),
    (1000001, ARRAY[NULL,
        'The route path comes from the request metadata. Reading it does not consume the body.',
        'Extractor order matters when one consumes the body. Put metadata readers before the body reader.'])
) AS hints(skill_id, feedback)
WHERE lesson.skill_id = hints.skill_id;
