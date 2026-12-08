# Record the Switchyard demo

Aim to finish at 2:40. Record the app window with both tabs visible. This walkthrough uses Mira Chen, a fictional developer with two years of experience and a working knowledge of Python. Her goal is to build an Inventory API.

## Before you press Record

1. Open the [live-coach app](http://127.0.0.1:3108) and the [offline-coach app](http://127.0.0.1:3109) in two tabs of the same browser window. Both use the same local PostgreSQL database. Only the first app can reach Ollama.
2. Sign in on the first tab using the email and password from the private `take-1.json` file. The seed script prints its location. Reload the second tab. On each tab choose **Open Inventory API** under your saved maps. If a route is already open, leave it open. The starting state is six stations, zero complete.
3. Leave tab two on the **API** station with the quiz in view. On tab one, scroll to **Starting point** so **Experience: 2 years** and **Known skills: Python (working)** are visible. Close the login file before recording.
4. To warm the local model on this setup, run the following before recording. A warmed model returned the first exercise in about four seconds in rehearsal.

   ```sh
   curl -fsS http://127.0.0.1:11435/api/generate \
     -d '{"model":"qwen2.5:3b","keep_alive":"15m"}' >/dev/null
   ```

## Clicks and narration

| Time | What to do on screen | What to say |
|---|---|---|
| 0:00–0:17 | Start on tab one at **Starting point**. Show Mira’s experience and Python level, then scroll to **Your route** and the Inventory API destination. | “I built Switchyard in Rust. This is Mira. She has two years of experience, she can work in Python, and she wants to build an inventory API. Those are the starting skills and goal saved on her profile.” |
| 0:17–0:38 | Show the six stations. Point out **API**, **REST API** and **FastAPI**. Click **API** and show its 25-minute practice task. | “Python already meets the requirement, so Mira skips it. She still needs API fundamentals before REST API. Here’s her first task: describe how a stock lookup should respond when the product exists and when it’s missing. This station takes about 25 minutes.” |
| 0:38–1:05 | On the API quiz choose **The request method**, then **Check answer**. Click **Get practice for this check**. Hold on the **Coached practice** heading and the check underneath. | “What tells the client whether the item was found? I’ll choose the request method. The coach picks up on that particular mistake. Here Ollama asks me to use GET twice and compare the results. The method stays the same. The status changes.” |
| 1:05–1:30 | Switch to tab two. Choose **The response Content-Type header**, then **Check answer** and **Get practice for this check**. Point to **Built-in practice** and **How to check your work**. | “This copy of the app can’t reach Ollama. I’ll make a different mistake on the same question. The built-in exercise asks me to compare two JSON responses. Both have the same content type, but one returns 200 and the other 404.” |
| 1:30–1:55 | Stay on tab two. Choose **The response status code** → **Check answer**. Pause on **Passed**. Click **Record practice completion**. Show **25 XP** and **REST API** as the next station. | “The status code tells me whether the lookup worked. Passing the check goes in my journal. I’ll record the practice as done separately. That earns 25 XP, and REST API is next.” |
| 1:55–2:25 | Scroll to **Starting point** → **Edit starting point**. In **Search skills**, type `Git` and click **Add to route** on the exact **Git** row. Replace the search with `Docker` and click **Exclude** on the exact **Docker** row. Click **Preview changes**. | “Mira’s team wants her to practise Git. They already handle the containers, so she can drop Docker from this route. Before saving, she can see what moves. She’s down from 240 minutes to 220, and the API work she finished stays complete.” |
| 2:25–2:40 | Click **Rebuild route**, then reload tab two. Show the completed **API** station, **25 XP**, and **Git** on the saved map. End on the route. | “I’ll save that and reopen it. Git is here, Docker is gone, and Mira can pick up at REST API with her progress intact.” |

The first two scenes show the skill profile, gap analysis and ordered learning path. The two coaching scenes show model success and failure. The last two show completion, the next step, and what happens when the path changes. The live model can vary its example product names. Describe the result visible on screen.

## Another take

Use `practice.json` for a dry run and keep `take-2.json` for a clean backup. A passed quiz stays passed on that account, even across new routes. For a fresh take, run this from the repository and sign into the new account before recording.

```sh
python3 scripts/seed_demo.py take-3
```

The script uses the running local app on port 3108 and stores generated logins in `~/.local/state/switchyard/demo-logins/` (or under `XDG_STATE_HOME` when set). Reusing a take name keeps its saved work.

If Docker restarts, start the main Compose app with its local Ollama address and start the existing offline container. If the offline container has been removed, recreate it with the final command below.

```sh
OLLAMA_HOST=http://host.docker.internal:11435 scripts/compose up --detach --wait
docker start switchyard-demo-offline
# Only if the container is missing
scripts/compose run --detach --no-deps --name switchyard-demo-offline \
  --publish 127.0.0.1:3109:3000 -e SWITCHYARD_ORIGIN=http://127.0.0.1:3109 \
  -e OLLAMA_HOST=http://127.0.0.1:1 app
```
