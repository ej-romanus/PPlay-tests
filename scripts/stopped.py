"""Where the app was when it stopped by itself, from the Mac's own reports. Each is only told once."""
import glob, json, os
for path in sorted(glob.glob(os.path.expanduser("~/Library/Logs/DiagnosticReports/**/PPlay*.ips"), recursive=True), key=os.path.getmtime)[-6:]:
    try: found = json.loads(open(path, errors="replace").read().split("\n", 1)[1])
    except ValueError: continue
    images = found.get("usedImages", [])
    print("RESULT stopped:", found.get("exception", {}).get("signal"), found.get("termination", {}).get("indicator"), json.dumps(found.get("asi", {}))[:600])
    crashed = next((each for each in found.get("threads", []) if each.get("triggered")), {})
    for number, frame in enumerate(crashed.get("frames", [])[:28]):
        image = images[frame["imageIndex"]].get("name", "?") if frame.get("imageIndex", len(images)) < len(images) else "?"
        print(f"RESULT stopped {number:02}", image, frame.get("symbol", hex(frame.get("imageOffset", 0))), frame.get("sourceFile", ""), frame.get("sourceLine", ""))
    os.remove(path)
