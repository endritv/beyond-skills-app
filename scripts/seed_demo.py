"""Prepare a local Switchyard recording take. Running it again keeps any progress."""

import argparse
import fcntl
import http.cookiejar
import json
import os
from pathlib import Path
import re
import secrets
import urllib.error
import urllib.request


ORIGIN = "http://127.0.0.1:3108"


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def seed(take):
    state = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state")
    folder = state / "switchyard" / "demo-logins"
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    credentials = folder / (take + ".json")
    browser = urllib.request.build_opener(
        urllib.request.ProxyHandler({}), NoRedirect(),
        urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()),
    )

    def api(path, data=None, method=None):
        request = urllib.request.Request(
            ORIGIN + "/api/" + path,
            data=None if data is None else json.dumps(data).encode(),
            headers={"Content-Type": "application/json", "Origin": ORIGIN, "X-Switchyard-Request": "1"},
            method=method,
        )
        with browser.open(request, timeout=15) as response:
            return json.load(response)

    with (folder / (take + ".lock")).open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if not credentials.exists():
            login = {
                "email": f"mira.{take}.{secrets.token_hex(5)}@example.test",
                "password": secrets.token_urlsafe(24),
            }
            with open(credentials, "x", opener=private_file) as output:
                json.dump(login, output, indent=2)
                output.write("\n")
        login = json.loads(credentials.read_text())
        try:
            api("auth/login", login)
        except urllib.error.HTTPError as error:
            if error.code != 401:
                raise
            api("auth/register", {**login, "name": "Mira Chen", "password_confirmation": login["password"]})

        if api("character")["selected_id"] is None:
            api("character", {"character_id": "mechanist-female"}, "PUT")
        routes = api("profiles")["profiles"]
        existing = next((route for route in routes if route["goal_id"] == "inventory-api"), None)
        if existing:
            route = api("profiles/" + existing["id"])
        else:
            python = next(skill for skill in api("catalog")["skills"] if skill["name"] == "Python")
            route = api("profiles", {
                "goal_id": "inventory-api", "experience_years": 2,
                "skills": [{"id": python["id"], "level": 2}], "added": [], "excluded": [],
            })
        remaining = sum(step["minutes"] for step in route["steps"] if not step["done"])
        print(f"{take}: {len(route['steps'])} stations, {remaining} min remaining. Login file: {credentials}")


def private_file(path, flags):
    return os.open(path, flags, 0o600)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("take", help="a local take name, such as rehearsal or take-1")
    name = parser.parse_args().take
    if not re.fullmatch(r"[a-z][a-z0-9-]{0,39}", name):
        parser.error("use a lowercase take name with letters, digits or hyphens")
    seed(name)
