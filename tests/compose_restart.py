"""Run against a disposable Compose project that is already healthy."""

import http.cookiejar
import json
import os
import secrets
import subprocess
import time
import urllib.error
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

    address = f"{uuid.uuid4().hex}@example.test"
    password = secrets.token_urlsafe(32)
    account = request("/auth/register", "POST", {
        "name": "Restart test",
        "email": address, "password": password, "password_confirmation": password,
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

    result = request("/auth/forgot-password", "POST", {"email": address})
    assert "message" in result
    inbox = os.environ.get("SWITCHYARD_INBOX_ORIGIN", "http://127.0.0.1:8125")

    def read_mail(path):
        with urllib.request.urlopen(inbox + "/api/v1/" + path, timeout=5) as response:
            return json.load(response)

    for _ in range(60):
        messages = read_mail("messages")["messages"]
        matches = [m for m in messages if any(to["Address"] == address for to in m["To"])]
        if matches:
            break
        time.sleep(0.5)
    assert matches, "The development inbox did not receive the password reset email."
    message = read_mail("message/" + matches[0]["ID"])
    prefix = origin + "/#reset-password="
    link = next(line.strip() for line in message["Text"].splitlines() if line.strip().startswith(prefix))
    replacement = secrets.token_urlsafe(32)
    payload = {"token": link[len(prefix):], "password": replacement, "password_confirmation": replacement}
    old_browser = browser
    browser = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
    request("/auth/reset-password", "POST", payload)
    browser = old_browser
    assert request("/auth/me")["user"] is None
    for endpoint, data, status in [
        ("/auth/reset-password", payload, 422),
        ("/auth/login", {"email": address, "password": password}, 401),
    ]:
        try:
            request(endpoint, "POST", data)
        except urllib.error.HTTPError as error:
            assert error.code == status
        else:
            raise AssertionError("Expected obsolete credentials to be rejected")
    assert request("/auth/login", "POST", {"email": address, "password": replacement})["user"]["id"] == account["id"]
    assert request(path) == updated
    print("Delivered email reset the password, revoked the old session and preserved the route.")


if __name__ == "__main__":
    main()
