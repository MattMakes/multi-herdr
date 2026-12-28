import json
import subprocess
from datetime import datetime, timezone

from workflow_spec import Cli

POOL = "claude"


def claude_hold(cli: Cli, spec: dict, limit: float) -> str:
    routes = claude_routes(cli, spec)
    now = datetime.now(timezone.utc)
    windows = claude_windows(cli, routes) if routes else []
    moved = [f"{persona}: {route['line']}" for persona, route in routes.items() if leaves_the_pool(route)]
    if not moved and all(pace_of(window, now) <= limit for window in windows):
        return ""
    numbers = "; ".join(shown(window, now) for window in windows) or "no reading"
    return " ".join([f"Claude pool: {numbers}. Pace limit of the fire: {limit}x.", *moved])


def claude_routes(cli: Cli, spec: dict) -> dict:
    personas = sorted({phase["primary"] for phase in spec["phases"] if phase["active"] and phase.get("primary")})
    routes = {persona: answer(cli, "route", persona) for persona in personas}
    return {persona: route for persona, route in routes.items() if route["pools"][0]["pool"] == POOL}


def claude_windows(cli: Cli, routes: dict) -> list:
    models = " ".join(route["model"] for route in routes.values())
    windows = answer(cli, "quota")["pools"].get(POOL, {}).get("windows", [])
    return [window for window in windows if (window.get("scope_model") or "") in models]


def answer(cli: Cli, *args: str) -> dict:
    done = subprocess.run([str(cli.horch), *args, "--json"], env=cli.env, capture_output=True, text=True)
    if not done.stdout.strip():
        raise SystemExit(f"FAIL horch {' '.join(args)}: {done.stderr.strip()}")
    return json.loads(done.stdout)


def leaves_the_pool(route: dict) -> bool:
    if route["decision"] == "substitute":
        return not route["model"].startswith(f"{POOL} ")
    return route["decision"] == "refuse"


def pace_of(window: dict, now: datetime) -> float:
    resets = window.get("resets_at")
    left = (datetime.fromisoformat(resets.replace("Z", "+00:00")) - now).total_seconds() / 60 if resets else 0
    if left <= 0:
        return 0.0
    elapsed = min(max(1 - left / window["minutes"], 0.01), 1.0)
    return window["used"] / elapsed


def shown(window: dict, now: datetime) -> str:
    scope = f":{window['scope_model']}" if window.get("scope_model") else ""
    return f"{window['name']}{scope} used {window['used']:.0%}, pace {pace_of(window, now):.1f}x"
