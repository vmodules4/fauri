"""Writes a developer's work folder's .cargo/config.toml (docs/repo-split-plan.md, 3.2): one target
folder for every workspace below it, and the engine's and the editor's crates from the clones
beside the games instead of their git tags.

    python engine/tools/work_folder.py <work folder> <engine repository URL> <editor repository URL> [<folder>=<URL>...]

The work folder holds the clones as engine/, editor/ and games/<game>/. A plugin's clone is
named with its repository: plugins/eos=https://github.com/me/fauri-eos.git.
"""
import json, os, subprocess, sys

work, fauri_url, editor_url = sys.argv[1:4]
plugins = [tuple(reversed(pair.split("=", 1))) for pair in sys.argv[4:]]

def members(ws):
    out = subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps", "--manifest-path", os.path.join(work, ws, "Cargo.toml")], capture_output=True, text=True, check=True).stdout
    return [(p["name"], os.path.relpath(os.path.dirname(p["manifest_path"]), work).replace("\\", "/")) for p in json.loads(out)["packages"]]

text = """# A developer's work folder: the engine, the editor and the games cloned side by side. Cargo reads
# this file for every workspace below it: one target folder for all of them, and the engine's and
# the editor's crates from the clones here instead of their git tags, so a change to the engine
# shows in a game at once. Without this folder each repository builds alone, by tag.
# A game's Cargo.lock changes here (patched sources): commit a lock built without this folder.
[build]
target-dir = "target"

"""
for url, ws in [(fauri_url, "engine"), (editor_url, "editor")] + plugins:
    text += f'[patch."{url}"]\n' + "".join(f'{name} = {{ path = "{path}" }}\n' for name, path in members(ws)) + "\n"
os.makedirs(os.path.join(work, ".cargo"), exist_ok=True)
open(os.path.join(work, ".cargo", "config.toml"), "w", newline="\n").write(text)
print(f"{work}/.cargo/config.toml written")
