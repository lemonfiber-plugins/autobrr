import json, os, pathlib, secrets, subprocess, sys, time
REPO = pathlib.Path(sys.argv[1]); IMAGE = "ghcr.io/autobrr/autobrr@sha256:f2349a4f6065a77123495195e1b6f4055817488f846b0515a749c5d2d5ead0a4"
ROOT = pathlib.Path("/tmp/probe-ab"); LIVE, DECIDER, OWN = ROOT / "live", ROOT / "decider", ROOT / "adapter"; failed = []
for d in (LIVE, DECIDER, OWN): d.mkdir(parents=True, exist_ok=True)
def check(what, held):
    print("CHECK", "ok" if held else "FAILED", what)
    if not held: failed.append(what)
def run(*a, stdin=None): return subprocess.run(a, input=stdin, capture_output=True, text=True)
for d, name in ((LIVE, "autobrr"), (DECIDER, "autobrr-decider")):
    for f in (REPO / "config" / name).iterdir(): (d / f.name).write_text(f.read_text())
USER, PW, TOKEN, PLUGIN = "probe", secrets.token_hex(24), secrets.token_hex(16), secrets.token_hex(24)
for f, text in (("lemonfiber.key", PLUGIN), ("upstream.json", json.dumps({"username": USER, "password": PW, "decided_token": TOKEN, "limit_token": secrets.token_hex(16)}))):
    (OWN / f).write_text(text); (OWN / f).chmod(0o600)
run("docker", "network", "create", "--internal", "probe"); me = ["--user", f"{os.getuid()}:{os.getgid()}"]
for name, d in (("autobrr", LIVE), ("autobrr-decider", DECIDER)):
    print(run("docker", "run", "-d", "--name", name, "--network", "probe", *me, "-v", f"{d}:/config", IMAGE).stderr[-300:])
print(run("docker", "run", "-d", "--name", "autobrr-adapter", "--network", "probe", *me, "--read-only", "--cap-drop", "ALL", "-v", f"{OWN}:/config", "-v", f"{LIVE}:/autobrr", "-v", f"{DECIDER}:/decider", "autobrr-adapter:pr").stderr[-300:])
def ask(url, method="GET", body=None, headers=(), jar=False):
    a = ["docker", "exec", "-i", "autobrr", "curl", "-s", "-m", "90", "-w", "\n%{http_code}", "-X", method, "-H", "Content-Type: application/json"]
    for h in headers: a += ["-H", h]
    if jar: a += ["-b", "/tmp/c", "-c", "/tmp/c"]
    if body is not None: a += ["--data-binary", "@-"]
    text, _, code = run(*a, url, stdin=None if body is None else json.dumps(body)).stdout.rpartition("\n")
    try: text = json.loads(text)
    except ValueError: pass
    return int(code or 0), text
for _ in range(60):
    if ask("http://127.0.0.1:7474/api/healthz/liveness")[0] == 200: break
    time.sleep(1)
who = {"username": USER, "password": PW}
print("onboard", ask("http://127.0.0.1:7474/api/auth/onboard", "POST", who, jar=True)[0], "login", ask("http://127.0.0.1:7474/api/auth/login", "POST", who, jar=True)[0])
def live(method, path, body=None): return ask("http://127.0.0.1:7474/api" + path, method, body, jar=True)
def adapter(op, **body):
    t = time.time(); c, b = ask(f"http://autobrr-adapter:8080/lemonfiber/release.announce/v1/{op}", "POST", body, [f"Authorization: Bearer {PLUGIN}"]); return c, b, round(time.time() - t, 2)
schema = [d for d in live("GET", "/indexer/schema")[1] if d.get("irc")]; print("definitions", len(schema)); servers = {}
first = None
for d in schema:
    c, made = live("POST", "/indexer", {"name": d["name"], "identifier": d["identifier"], "implementation": "irc", "enabled": True, "base_url": d["urls"][0], "settings": {s["name"]: "probe" for s in d.get("settings") or []}})
    if c not in (200, 201): print("indexer not made", d["identifier"], c, made); continue
    if d["identifier"] == "iptorrents" or first is None: first = made
    net = servers.setdefault(d["irc"]["server"].lower(), {**{k: d["irc"][k] for k in ("network", "server", "port", "tls")}, "channels": []})
    net["channels"] += [{"name": c["name"], "enabled": True} for c in d["irc"]["channels"]]
for net in servers.values():
    c, b = live("POST", "/irc", {"name": net["network"], "enabled": True, "server": net["server"], "port": net["port"], "tls": net["tls"], "nick": "probe", "auth": {"mechanism": "NONE"}, "use_bouncer": True, "bouncer_addr": "127.0.0.1:9", "channels": net["channels"]})
    if c not in (200, 201, 204): print("network not made", net["server"], c, b)
LISTS = ["announce_types", "origins", "except_origins", "resolutions", "codecs", "sources", "containers", "match_hdr", "except_hdr", "match_other", "except_other", "match_release_types", "formats", "quality", "media", "match_language", "except_language"]
whole = {**{l: [] for l in LISTS}, "name": "everything", "enabled": True, "match_releases": "*", "indexers": [{k: first[k] for k in ("id", "name", "identifier")}], "actions": [{"name": "t", "type": "TEST", "enabled": True}]}
c, f = live("POST", "/filters", whole); print("operator's filter", c, live("PUT", f"/filters/{f['id']}", {**whole, "id": f["id"]})[0], "indexers", [i["identifier"] for i in live("GET", f"/filters/{f['id']}")[1]["indexers"]])
caught = 0; other = []
for d in schema:
    c, b, took = adapter("test_line", tracker=d["name"])
    good = c == 200 and isinstance(b, dict) and b["decision"] == {"state": "caught", "filter": b["filter"]}
    caught += good
    if not good: other.append(d["name"]); print("NOT CAUGHT", d["name"], c, json.dumps(b)[:500], took)
print("caught", caught, "of", len(schema), "last took", took); check("every definition's own line is caught by the test's filter", not other)
line = first["irc"]["channels"][0]["parse"]["lines"][0]["tests"][0]["line"] if first.get("irc") else next(d for d in schema if d["identifier"] == first["identifier"])["irc"]["channels"][0]["parse"]["lines"][0]["tests"][0]["line"]
said = adapter("replay", replayed={"line": line, "tracker": first["name"], "filter": None}); print("replay", said)
check("the operator's filter, mirrored, catches a replay as before", said[0] == 200 and said[1] == {"state": "caught", "filter": "everything"})
check("the live instance grabbed nothing", not (live("GET", "/release?limit=10")[1].get("data") or []))
said = adapter("unparsed"); print("unparsed", said); check("every definition's patterns are read", said[0] == 200)
print("unknown tracker", adapter("test_line", tracker="nobody"))
for n in ("autobrr-adapter", "autobrr-decider"):
    r = run("docker", "logs", "--tail", "25", n); print("LOG", n, (r.stdout + r.stderr).replace(PW, "***").replace(TOKEN, "***")[-3500:])
print("FAILED" if failed else "ALL OK", failed); sys.exit(1 if failed else 0)
