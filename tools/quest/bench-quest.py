"""Per-stage GPU numbers from a headset log taken by bench-quest.ps1.

    python bench-quest.py quest.log

Reads the compositor's once-a-second `VrApi` lines and the game's `bench: stage <n> <name>`
markers; the first 3 seconds of each stage (pipeline compiles, settling clocks) are skipped.
App GPU is the GPU time of one frame of the game (both eyes); 72 Hz leaves 13.9 ms.
"""
import re, statistics, sys

SKIP_SECONDS = 3
stage = "start"
rows = []
since_stage = 0
for line in open(sys.argv[1], encoding="utf-8", errors="replace"):
    marker = re.search(r"bench: stage (\d+) (\S+)", line)
    if marker:
        stage, since_stage = f"{marker.group(1)} {marker.group(2)}", 0
        continue
    if "VrApi" not in line or "FPS=" not in line:
        continue
    since_stage += 1
    values = {}
    for key, pattern in {
        "fps": r"FPS=(\d+)/",
        "stale": r"Stale=(\d+)",
        "app_gpu": r"App=([\d.]+)ms",
        "cpu_gpu": r"CPU&GPU=([\d.]+)ms",
        "gpu_busy": r"GPU%=([\d.]+)",
        "gpu_level": r"CPU4/GPU=\d+/(\d+)",
        "gpu_mhz": r",\d+/(\d+)MHz",
    }.items():
        m = re.search(pattern, line)
        values[key] = float(m.group(1)) if m else None
    if since_stage > SKIP_SECONDS and values["app_gpu"]:
        rows.append((stage, values))

print(f"{'stage':18}{'s':>4}{'fps':>7}{'stale':>7}{'GPU ms':>9}{'GPU max':>9}{'busy%':>7}{'lvl':>5}{'MHz':>6}")
for name in dict.fromkeys(stage for stage, _ in rows):
    group = [v for s, v in rows if s == name]
    med = lambda key: statistics.median(v[key] for v in group if v[key] is not None)
    print(f"{name:18}{len(group):4}{med('fps'):7.1f}{med('stale'):7.1f}{med('app_gpu'):9.2f}"
          f"{max(v['app_gpu'] for v in group):9.2f}{med('gpu_busy') * 100:7.0f}{med('gpu_level'):5.0f}{med('gpu_mhz'):6.0f}")
