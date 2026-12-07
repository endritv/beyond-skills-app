"""Run against a disposable Compose project that is already healthy."""

import http.cookiejar
import json
import os
import secrets
import subprocess
import urllib.request
import uuid


def main():
    origin = os.environ["SWITCHYARD_ORIGIN"]
    browser = urllib.request.build_opener(
        urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar())
    )

    def request(path, method="GET", payload=None):
        body = None if payload is None else json.dumps(payload).encode()
        call = urllib.request.Request(origin + "/api" + path, data=body, method=method)
        if method != "GET":
            call.add_header("Content-Type", "application/json")
            call.add_header("Origin", origin)
            call.add_header("X-Switchyard-Request", "1")
        with browser.open(call, timeout=15) as response:
            return json.load(response)

    account = request("/auth/register", "POST", {
        "name": "Restart test",
        "email": f"{uuid.uuid4().hex}@example.test",
        "password": secrets.token_urlsafe(32),
    })["user"]
    saved = request("/profiles", "POST", {
        "goal_id": "inventory-api", "experience_years": 1,
        "skills": [], "added": [], "excluded": [],
    })
    path = "/profiles/" + saved["id"]
    updated = request(path + "/progress", "PUT", {
        "version": saved["version"], "skill_id": saved["next_id"], "done": True,
    })
    subprocess.run(["scripts/compose", "restart", "db"], check=True)
    subprocess.run(["scripts/compose", "up", "--detach", "--wait"], check=True)
    subprocess.run(["scripts/compose", "restart", "app"], check=True)
    subprocess.run(["scripts/compose", "up", "--detach", "--wait"], check=True)
    assert request("/auth/me")["user"]["id"] == account["id"]
    assert request(path) == updated
    journal = request(path + "/journal")
    assert journal["version"] == updated["version"]
    assert saved["next_id"] in journal["completed_ids"]
    print("The session, saved route, completed skill and journal survived both restarts.")


if __name__ == "__main__":
    main()
