"""The filters lemonfiber keeps, held in the pinned autobrr by the adapter, both as they run.

    python3 -I tests/pinned/filters.py <the plugin's directory> <the adapter's image>

A Radarr that only notes what it is pushed stands in for the destination. Nothing here
leaves this machine: the network has no way out, and autobrr's IRC networks connect nowhere.
"""
import json, os, pathlib, secrets, subprocess, sys, tempfile, time, tomllib

REPO, ADAPTER = pathlib.Path(sys.argv[1]), sys.argv[2]
SERVICES = {s["id"]: s for s in tomllib.loads((REPO / "plugin.toml").read_text())["service"]}
AUTOBRR = f"{SERVICES['autobrr']['image']}@{SERVICES['autobrr']['digest']}"
PYTHON = "python:3.14-alpine@sha256:9d944bbbe74e157fd2489f44c5217fdf29c5edde90a11f1a99626570ae0ce193"
NET = "filters-pinned"
ROOT = pathlib.Path(tempfile.mkdtemp(prefix="filters-pinned-"))
LIVE, DECIDER, OWN, RADARR = (ROOT / one for one in ("live", "decider", "adapter", "radarr"))
USER, PASSWORD, PLUGIN = "pinned", secrets.token_hex(24), secrets.token_hex(24)
DECIDED, LIMIT = secrets.token_hex(16), secrets.token_hex(16)
DIFFERS = {"enabled", "updated_at"}
LINE = "[Movies/XviD] {} 2010 1080p BluRay x264-{} - http://www.iptorrents.com/details.php?id={:06} - 7.63 GB"
STAND_IN = '''
import http.server, json, pathlib
AT = pathlib.Path("/state")
class Radarr(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        pushed = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or "{}")
        mode = (AT / "mode").read_text()
        with (AT / "pushed").open("a") as noted: noted.write(json.dumps([mode, pushed.get("title")]) + "\\n")
        refused = mode == "refuse"
        body = json.dumps([{"approved": not refused, "rejected": refused, "temporarilyRejected": False, "rejections": ["not wanted"] if refused else []}]).encode()
        self.send_response(500 if mode == "fail" else 200)
        self.send_header("Content-Type", "application/json"); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        self.send_response(200); self.send_header("Content-Length", "2"); self.end_headers(); self.wfile.write(b"{}")
    def log_message(self, *_): pass
http.server.ThreadingHTTPServer(("", 7878), Radarr).serve_forever()
'''
failed = []


def check(what, held, said=""):
    print("ok     " if held else "FAILED ", what, "" if held else said, flush=True)
    if not held:
        failed.append(what)


def run(*command, stdin=None):
    return subprocess.run(command, input=stdin, capture_output=True, text=True)


def started(name, *arguments):
    made = run("docker", "run", "-d", "--name", name, "--network", NET, "--user", f"{os.getuid()}:{os.getgid()}", *arguments)
    if made.returncode:
        sys.exit(made.stderr)


def ask(url, method="GET", body=None, headers=(), session=False):
    command = ["docker", "exec", "-i", "autobrr", "curl", "-s", "-m", "150", "-w", "\n%{http_code}", "-X", method, "-H", "Content-Type: application/json"]
    for header in headers:
        command += ["-H", header]
    if session:
        command += ["-b", "/tmp/session", "-c", "/tmp/session"]
    if body is not None:
        command += ["--data-binary", "@-"]
    text, _, code = run(*command, url, stdin=None if body is None else json.dumps(body)).stdout.rpartition("\n")
    try:
        text = json.loads(text)
    except ValueError:
        pass
    return int(code or 0), text


def live(method, path, body=None):
    return ask("http://127.0.0.1:7474/api" + path, method, body, session=True)


def adapter(operation, **body):
    return ask(f"http://autobrr-adapter:8080/lemonfiber/release.announce/v1/{operation}", "POST", body, [f"Authorization: Bearer {PLUGIN}"])


def until(what, looked, most=60):
    for _ in range(most * 2):
        if looked():
            return True
        time.sleep(0.5)
    check(what, False, "not in time")
    return False


def pushed():
    noted = RADARR / "pushed"
    return [json.loads(line) for line in noted.read_text().splitlines()] if noted.exists() else []


def mode(named):
    (RADARR / "mode").write_text(named)


def announced(title, times=1):
    """Announce `title` so many times at one moment, and answer what was pushed of it."""
    before = len(pushed())
    for at in range(times):
        body = json.dumps({"msg": LINE.format(title, "GROUP", at)})
        run("docker", "exec", "-i", "autobrr", "sh", "-c", f"cat > /tmp/line{at}", stdin=body)
    url = f"http://127.0.0.1:7474/api/irc/network/{NETWORK}/channel/{CHANNEL}/announce/process"
    script = f"i=0; while [ $i -lt {times} ]; do curl -s -o /dev/null -b /tmp/session -X POST -H 'Content-Type: application/json' --data-binary @/tmp/line$i {url} & i=$((i+1)); done; wait"
    run("docker", "exec", "autobrr", "sh", "-c", script)
    settled, seen = 0, -1
    while settled < 6:
        time.sleep(1)
        now = len(pushed())
        settled, seen = (settled + 1, now) if now == seen else (0, now)
    return pushed()[before:]


def rule(id, title, grabs, **more):
    return {"id": id, "name": f"lemonfiber's {title}", "enabled": True, "trackers": [TRACKER], "destination": "Films",
            "cap": {"grabs": grabs, "per": "day"}, "wants": {"words": [title]}, "priority": 10, **more}


def handed(*rules, dry_run=False):
    code, settled = adapter("use_filters", given={"dry_run": dry_run, "filters": list(rules)})
    if code != 200:
        return {"refused": (code, settled)}
    return {one["id"]: one["came_to"]["state"] for one in settled}


def by_name(name):
    listed = [one for one in live("GET", "/filters")[1] if one["name"] == name]
    return live("GET", f"/filters/{listed[0]['id']}")[1] if listed else None


def places(id):
    return len((json.loads((OWN / "limits.json").read_text()).get(id, {}).get("counted") or {"places": []})["places"])


def differing(one, other):
    return {name for name in one.keys() | other.keys() if one.get(name) != other.get(name)}


def adapter_answers():
    return adapter("choices")[0] == 200


try:
    for one in (LIVE, DECIDER, OWN, RADARR):
        one.mkdir()
    for directory, name in ((LIVE, "autobrr"), (DECIDER, "autobrr-decider")):
        for file in (REPO / "config" / name).iterdir():
            (directory / file.name).write_text(file.read_text())
    account = {"username": USER, "password": PASSWORD}
    for file, text in (("lemonfiber.key", PLUGIN), ("upstream.json", json.dumps({**account, "decided_token": DECIDED, "limit_token": LIMIT}))):
        (OWN / file).write_text(text)
        (OWN / file).chmod(0o600)
    mode("take")
    (RADARR / "serve.py").write_text(STAND_IN)
    run("docker", "network", "create", "--internal", NET)
    started("autobrr", "-v", f"{LIVE}:/config", AUTOBRR)
    started("autobrr-decider", "-v", f"{DECIDER}:/config", AUTOBRR)
    started("radarr", "-v", f"{RADARR}:/state", PYTHON, "python3", "-I", "/state/serve.py")
    started("autobrr-adapter", "--read-only", "--cap-drop", "ALL", "-v", f"{OWN}:/config", "-v", f"{LIVE}:/autobrr", "-v", f"{DECIDER}:/decider", ADAPTER)
    until("autobrr answers", lambda: ask("http://127.0.0.1:7474/api/healthz/liveness")[0] == 200)
    live("POST", "/auth/onboard", account)
    check("the operator signs in", live("POST", "/auth/login", account)[0] in (200, 204))
    definition = next(d for d in live("GET", "/indexer/schema")[1] if d["identifier"] == "ipt")
    TRACKER, irc = definition["name"], definition["irc"]
    CHANNEL = irc["channels"][0]["name"].lstrip("#")
    code, indexer = live("POST", "/indexer", {"name": TRACKER, "identifier": definition["identifier"], "implementation": "irc", "enabled": True,
                                              "base_url": definition["urls"][0], "settings": {s["name"]: "pinned" for s in definition.get("settings") or []}})
    check("the tracker is set up", code in (200, 201), indexer)
    live("POST", "/irc", {"name": irc["network"], "enabled": True, "server": irc["server"], "port": irc["port"], "tls": irc["tls"], "nick": "pinned",
                          "auth": {"mechanism": "NONE"}, "use_bouncer": True, "bouncer_addr": "127.0.0.1:9",
                          "channels": [{"name": c["name"], "enabled": True} for c in irc["channels"]]})
    NETWORK = live("GET", "/irc")[1][0]["id"]
    destination = {"name": "Films", "protocol": "servarr", "host": "radarr", "port": 7878, "credential": {"api-key": "pinned"}, "media_type": "movies"}
    said = adapter("use_destinations", given={"dry_run": False, "destinations": [destination]})
    check("the destination is handed over", said[0] == 200, said)

    # A filter somebody made in autobrr's own screen, with settings lemonfiber has no field for.
    LISTS = ["announce_types", "origins", "except_origins", "resolutions", "codecs", "sources", "containers", "match_hdr", "except_hdr", "match_other",
             "except_other", "match_release_types", "formats", "quality", "media", "match_language", "except_language"]
    films = live("GET", "/downloaders")[1][0]
    whole = {**{one: [] for one in LISTS}, "name": "by hand", "enabled": True, "priority": 5, "match_releases": "Handmade", "containers": ["mkv"],
             "tags": "a tag", "min_size": "1GB", "max_size": "20GB", "years": "2010-2012", "max_downloads": 0, "smart_episode": False,
             "indexers": [{k: indexer[k] for k in ("id", "name", "identifier")}],
             "actions": [{"name": "to films", "type": "RADARR", "enabled": True, "client_id": films["id"]}]}
    code, made = live("POST", "/filters", whole)
    live("PUT", f"/filters/{made['id']}", {**whole, "id": made["id"]})
    ORIGINAL = made["id"]
    before = live("GET", f"/filters/{ORIGINAL}")[1]
    time.sleep(1.5)

    code, choices = adapter("choices")
    check("the choices name the tracker and the destination", code == 200 and choices["trackers"] == [TRACKER]
          and choices["destinations"] == [{"name": "Films", "curates": True}], choices)
    code, read = adapter("filters")
    check("its settings without a field are counted and it is nobody's but the operator's", code == 200 and read[0]["set"]["made_as"] is None
          and read[0]["set"]["beyond"] == 3 and read[0]["set"]["id"] == str(ORIGINAL), read)

    unlimited = rule("f0", "Unlimited", 1)
    del unlimited["cap"]
    said = handed(unlimited)
    check("a filter without a limit is not made", "refused" in said and by_name("lemonfiber's Unlimited") is None, said)

    one = rule("f1", "Alpha", 1)
    said = handed(one)
    check("a filter is made", said == {"f1": "made"}, said)
    held = by_name("lemonfiber's Alpha") or {}
    calls, actions = held.get("external") or [], held.get("actions") or []
    check("it carries one call, to the adapter alone, and one delivery", len(calls) == len(actions) == 1 and calls[0]["type"] == "WEBHOOK"
          and calls[0]["webhook_host"].startswith("http://autobrr-adapter:8080/") and calls[0]["on_error"] == "REJECT" and actions[0]["type"] == "RADARR"
          and not any(k.startswith("exec") for entry in calls + actions for k in entry), json.dumps(held)[:900].replace(LIMIT, "***"))
    said = handed(one)
    check("handed over again it is as it was written", said == {"f1": "unchanged"}, (said, json.dumps(by_name("lemonfiber's Alpha"))[:1500].replace(LIMIT, "***")))
    came = announced("Alpha", 20)
    check("of 20 at once under a cap of 1 exactly one is grabbed", len(came) == 1, came)
    check("and its place was given by the adapter first", places("f1") == 1)

    wide = rule("f2", "Beta", 50)
    check("a second filter is made beside it", handed(one, wide) == {"f1": "unchanged", "f2": "made"})
    came = announced("Beta", 3)
    check("every download was asked of the adapter", len(came) == 3 and places("f2") == 3, (came, places("f2")))
    run("docker", "stop", "-t", "20", "autobrr-adapter")
    check("none is grabbed while the adapter does not run", announced("Beta", 5) == [])
    run("docker", "start", "autobrr-adapter")
    until("the adapter answers again", adapter_answers)
    check("the count outlived the restart", announced("Alpha", 5) == [])
    check("and grabbing goes on", len(announced("Beta")) == 1)

    run("docker", "stop", "-t", "20", "autobrr-adapter")
    kept = json.loads((OWN / "kept.json").read_text())
    check("the adapter kept which filters it made", sorted(kept.pop("filters", {})) == ["f1", "f2"])
    (OWN / "kept.json").write_text(json.dumps(kept))
    (OWN / "limits.json").unlink()
    standing = len(live("GET", "/filters")[1])
    run("docker", "start", "autobrr-adapter")
    until("the adapter answers again", adapter_answers)
    check("its record gone, it knows its filters by their call and makes none twice", handed(one, wide) == {"f1": "unchanged", "f2": "unchanged"} and len(live("GET", "/filters")[1]) == standing)
    check("and the count is taken from autobrr's own log", announced("Alpha", 5) == [])

    refused, broken = rule("f3", "Gamma", 1), rule("f4", "Delta", 1)
    said = handed(one, wide, refused, broken)
    check("two more are made", said.get("f3") == said.get("f4") == "made", said)
    mode("refuse")
    check("the destination turns the first down", len(announced("Gamma")) == 1)
    mode("take")
    check("its place is given back, once", [len(announced("Gamma")), len(announced("Gamma"))] == [1, 0])
    mode("fail")
    tried = len(announced("Delta"))
    mode("take")
    check("no place is given back for a delivery that failed", tried >= 1 and announced("Delta") == [], tried)

    held = by_name("lemonfiber's Beta")
    live("PUT", f"/filters/{held['id']}", {**{one: [] for one in LISTS}, **held, "external": [], "max_downloads": 0})
    check("somebody took the call out", not by_name("lemonfiber's Beta").get("external"))
    check("it is back within a minute", until("put back", lambda: len(by_name("lemonfiber's Beta").get("external") or []) == 1, 70))
    said = handed(one, wide, refused, broken)
    check("and that is said, once", said.get("f2") == "put-back" and handed(one, wide, refused, broken).get("f2") == "unchanged", said)

    copy = rule("f5", "Handmade", 1, name="by hand")
    off = adapter("switch_original", given={"id": str(ORIGINAL), "enabled": False, "made_into": "f5"})
    check("the original is switched off", off == (200, {"there": True, "enabled": False}), off)
    after = live("GET", f"/filters/{ORIGINAL}")[1]
    print("        differs in", sorted(differing(before, after)))
    check("only enabled and updated_at differ, and nothing else of it", "enabled" in differing(before, after) and differing(before, after) <= DIFFERS, differing(before, after))
    check("the copy is handed over", handed(one, wide, refused, broken, copy).get("f5") == "made")
    came = announced("Handmade", 4)
    check("the copy alone grabs, under its cap", len(came) == 1 and places("f5") == 1, came)
    said = adapter("switch_original", given={"id": str(ORIGINAL), "enabled": True, "made_into": "f5"})
    check("the original stays off while the copy is there", said[0] != 200 and live("GET", f"/filters/{ORIGINAL}")[1]["enabled"] is False, said)
    check("the copy goes", handed(one, wide, refused, broken).get("f5") == "removed"
          and [one["id"] for one in live("GET", "/filters")[1] if one["name"] == "by hand"] == [ORIGINAL])
    said = adapter("switch_original", given={"id": str(ORIGINAL), "enabled": True, "made_into": "f5"})
    after = live("GET", f"/filters/{ORIGINAL}")[1]
    print("        differs in", sorted(differing(before, after)))
    check("the original is on again and only updated_at differs", said == (200, {"there": True, "enabled": True}) and differing(before, after) <= {"updated_at"}, differing(before, after))
    check("with no filter kept, only what the operator made is left", set(handed()) == {"f1", "f2", "f3", "f4"}
          and [one["name"] for one in live("GET", "/filters")[1]] == ["by hand"], live("GET", "/filters")[1])
finally:
    if failed:
        for name in ("autobrr-adapter", "autobrr"):
            said = run("docker", "logs", "--tail", "40", name)
            text = said.stdout + said.stderr
            for secret in (PASSWORD, PLUGIN, DECIDED, LIMIT):
                text = text.replace(secret, "***")
            print("LOG", name, text[-5000:])
    for name in ("autobrr-adapter", "autobrr-decider", "autobrr", "radarr"):
        run("docker", "rm", "-fv", name)
    run("docker", "network", "rm", NET)
print("FAILED" if failed else "ALL OK", failed)
sys.exit(1 if failed else 0)
