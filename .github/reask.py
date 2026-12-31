"""The catalogue in assets/plugins with each named plugin's asks as its pull request has them, pinned again."""
import hashlib, pathlib, re, subprocess, sys, urllib.request

catalogue = pathlib.Path("assets/plugins")
pins = catalogue / "bundle/bundle.toml"
text = pins.read_text()
for one, branch in {"cross-seed": "fix/reaches-what-it-was-handed", "autobrr": "main", "unpackerr": "main"}.items():
    new = urllib.request.urlopen(f"https://raw.githubusercontent.com/lemonfiber-plugins/{one}/refs/heads/{branch}/plugin.toml").read().decode()
    asks = re.findall(r"\[\[ask\]\]\n(?:.+\n)+", new)
    assert asks, one
    tree = catalogue / "bundle/plugins" / one
    at = tree / "plugin.toml"
    at.write_text(at.read_text().rstrip("\n") + "\n\n" + "\n".join(asks))
    said = subprocess.run([sys.executable, "registry/tree.py", str(tree.resolve())], cwd=catalogue, capture_output=True, text=True)
    assert said.returncode == 0, said.stderr + said.stdout
    digests = {"manifest": "sha256:" + hashlib.sha256(at.read_bytes()).hexdigest(), "tree": re.findall(r"sha256:[0-9a-f]{64}", said.stdout)[-1]}
    start = re.search(rf'(?m)^id +"?= *"{one}"$|^id\s+=\s+"{one}"$', text).start()
    for field, digest in digests.items():
        text = text[:start] + re.sub(rf'(?m)^({field}\s+=\s+)"sha256:[0-9a-f]{{64}}"$', rf'\1"{digest}"', text[start:], count=1)
    print(one, digests)
pins.write_text(text)
