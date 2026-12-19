#!/usr/bin/env python3
"""Record GitHub release download counts as an append-only daily history.

GitHub's API only reports cumulative download_count per asset, so this
script snapshots the totals once a day into history.jsonl (one JSON object
per line). Run it with no args to record today's snapshot, or with
--report to print a Markdown summary of the recorded history.

Uses GH_TOKEN/GITHUB_TOKEN when set; falls back to anonymous API access.
Repo comes from GITHUB_REPOSITORY (owner/repo) or SAMARCHY_REPO.
"""

import json
import os
import sys
import urllib.request
from collections import defaultdict
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).parent
HISTORY = HERE / "history.jsonl"
REPO = os.environ.get("GITHUB_REPOSITORY") or os.environ.get("SAMARCHY_REPO") or "SameerJain/samarchy"
TOKEN = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")


def fetch_releases():
    releases = []
    page = 1
    while True:
        url = f"https://api.github.com/repos/{REPO}/releases?per_page=100&page={page}"
        req = urllib.request.Request(url, headers={
            "Accept": "application/vnd.github+json",
            "X-GitHub-Api-Version": "2022-11-28",
            **({"Authorization": f"Bearer {TOKEN}"} if TOKEN else {}),
        })
        with urllib.request.urlopen(req) as res:
            batch = json.load(res)
        releases += batch
        if len(batch) < 100:
            return releases


def is_checksum(name):
    return name.endswith(".sha256")


def snapshot(releases):
    assets = defaultdict(int)
    per_release = {}
    for rel in releases:
        total = 0
        for asset in rel.get("assets", []):
            assets[asset["name"]] += asset["download_count"]
            total += asset["download_count"]
        per_release[rel["tag_name"]] = total
    total = sum(assets.values())
    return {
        "date": datetime.now(timezone.utc).strftime("%Y-%m-%d"),
        "total": total,
        "total_excluding_checksums": sum(n for name, n in assets.items() if not is_checksum(name)),
        "assets": dict(sorted(assets.items())),
        "releases": dict(sorted(per_release.items())),
    }


def recorded():
    if not HISTORY.exists():
        return []
    return [json.loads(line) for line in HISTORY.read_text(encoding="utf-8").splitlines() if line.strip()]


def record():
    snap = snapshot(fetch_releases())
    history = recorded()
    if history and history[-1]["date"] == snap["date"]:
        print(f"Already recorded for {snap['date']} ({snap['total']} downloads).")
        return
    with HISTORY.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(snap, sort_keys=True) + "\n")
    print(f"Recorded {snap['date']}: {snap['total_excluding_checksums']} downloads"
          f" (incl. checksum files: {snap['total']}).")


def report():
    history = recorded()
    if not history:
        print("No snapshots yet. Run without --report first.")
        return
    latest = history[-1]
    print(f"## Downloads for {REPO}\n")
    print(f"- Total (excluding .sha256 checksum downloads): **{latest['total_excluding_checksums']}**")
    print(f"- Total including checksum files: {latest['total']}")
    print(f"- Snapshots: {len(history)} ({history[0]['date']} to {latest['date']})")
    if len(history) > 1:
        gained = latest["total_excluding_checksums"] - history[0]["total_excluding_checksums"]
        print(f"- Gained since first snapshot: {gained}")
    print("\n### By asset (all releases, latest snapshot)\n")
    print("| Asset | Downloads |\n| --- | ---: |")
    for name, count in sorted(latest["assets"].items(), key=lambda kv: -kv[1]):
        print(f"| {name} | {count} |")
    print("\n### By release (latest snapshot)\n")
    print("| Release | Downloads |\n| --- | ---: |")
    for tag, count in sorted(latest["releases"].items(), key=lambda kv: -kv[1]):
        print(f"| {tag} | {count} |")


if __name__ == "__main__":
    if "--report" in sys.argv:
        report()
    else:
        record()
