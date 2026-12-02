import argparse
import hashlib
import json
import math
import re
import sys

METHOD = "seeded-tone-ramps"
METHOD_VERSION = "2"
BUILD_ID = "palette.py-2"
RECEIPT_SCHEMA = 1

DEFAULT_STOPS = list(range(0, 101, 5))
ID_PATTERN = re.compile(r"^[a-z][a-z0-9-]*$")
HEX_PATTERN = re.compile(r"^#?([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$")
TINTS = {"none": (0.0, 0.0), "warm": (0.018, 75.0), "cool": (0.018, 250.0)}
STATUS_ROLES = {"danger": "destructive", "success": "success", "warning": "warning", "info": "info"}
ROLE_IDS = {"accent", *STATUS_ROLES}
SURFACES = ("background", "surface", "card")
STATUS_TINTS = {intent + "-muted" for intent in STATUS_ROLES.values()}
ACCENT_TOKENS = {"primary", "primary-foreground", "primary-text", "accent-foreground"}
FIXED_NEUTRALS = {
    "primary-icon": (0, 100),
    "disabled-text": (60, 35),
    "disabled-icon": (60, 35),
    "strong-border": (85, 35),
    "skeleton": (85, 35),
    "content-on-dark": (100, 100),
    "content-on-light": (5, 5),
}


class PaletteError(ValueError):
    pass


def to_linear(c):
    c = c / 255.0
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def from_linear(c):
    c = max(0.0, c)
    c = c * 12.92 if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055
    return min(255, max(0, round(c * 255)))


def normalize_hex(value):
    m = HEX_PATTERN.match(str(value).strip())
    if not m:
        raise PaletteError("not a hex colour: %r" % (value,))
    digits = m.group(1).lower()
    if len(digits) == 3:
        digits = "".join(ch * 2 for ch in digits)
    return "#" + digits


def hex_to_rgb(value):
    h = normalize_hex(value)
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))


def rgb_to_hex(rgb):
    return "#%02x%02x%02x" % tuple(rgb)


def hex_to_linear(value):
    return tuple(to_linear(c) for c in hex_to_rgb(value))


def luminance(value):
    r, g, b = hex_to_linear(value)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast_ratio(a, b):
    hi, lo = sorted((luminance(a), luminance(b)), reverse=True)
    return (hi + 0.05) / (lo + 0.05)


def truncate_ratio(ratio):
    return math.floor(ratio * 100 + 1e-9) / 100


def composite(top, alpha, under):
    t = hex_to_rgb(top)
    u = hex_to_rgb(under)
    return rgb_to_hex([max(0, min(255, round(t[i] * alpha + u[i] * (1 - alpha)))) for i in range(3)])


def linear_to_oklab(r, g, b):
    l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b
    m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b
    s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b
    l_, m_, s_ = (math.copysign(abs(x) ** (1 / 3), x) for x in (l, m, s))
    return (
        0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
    )


def oklab_to_linear(L, a, b):
    l_ = L + 0.3963377774 * a + 0.2158037573 * b
    m_ = L - 0.1055613458 * a - 0.0638541728 * b
    s_ = L - 0.0894841775 * a - 1.2914855480 * b
    l, m, s = l_ ** 3, m_ ** 3, s_ ** 3
    return (
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    )


def oklch_to_linear(L, C, h):
    return oklab_to_linear(*oklch_to_oklab(L, C, h))


def oklch_to_oklab(L, C, h):
    rad = math.radians(h)
    return L, C * math.cos(rad), C * math.sin(rad)


def hex_to_oklch(value):
    return oklab_to_oklch(*linear_to_oklab(*hex_to_linear(value)))


def oklab_to_oklch(L, a, b):
    C = math.hypot(a, b)
    h = math.degrees(math.atan2(b, a)) % 360 if C > 1e-9 else 0.0
    return L, C, h


def oklch_to_hex(L, C, h):
    lin = oklch_to_linear(L, C, h)
    return rgb_to_hex([from_linear(c) for c in lin])


def in_gamut(lin):
    return all(-0.001 <= c <= 1.001 for c in lin)


def max_chroma(L, h):
    lo, hi = 0.0, 0.4
    if in_gamut(oklch_to_linear(L, hi, h)):
        return hi
    for _ in range(20):
        mid = (lo + hi) / 2
        if in_gamut(oklch_to_linear(L, mid, h)):
            lo = mid
        else:
            hi = mid
    return lo


def delta_e(a, b):
    la = linear_to_oklab(*hex_to_linear(a))
    lb = linear_to_oklab(*hex_to_linear(b))
    return 100 * math.dist(la, lb)


def smoothstep(x):
    x = min(1.0, max(0.0, x))
    return x * x * (3 - 2 * x)


def tone_lightness(t):
    if t <= 0:
        return 0.0
    if t >= 100:
        return 1.0
    y = ((t + 16) / 116) ** 3 if t > 8 else t / 903.3
    return y ** (1 / 3)


def vividness_factor(v):
    if v <= 25:
        return 0.72 * v / 25
    if v <= 50:
        return 0.72 + 0.28 * (v - 25) / 25
    return 1 + 0.0096 * (v - 50)


def stop_hue(hs, t):
    if 40 <= hs < 70 and t < 50:
        return hs - 8 * math.sqrt(min(1.0, (50 - t) / 40))
    return hs


def balance_factor(h):
    if 70 <= h < 115:
        return 0.94
    if 115 <= h < 175:
        return 0.78
    if 175 <= h < 230:
        return 0.82
    if 285 <= h < 340:
        return 0.90
    return 1.0


def pale_factor(h, t):
    if t <= 60:
        return 1.0
    k = smoothstep((t - 60) / 35)
    if 115 <= h < 175:
        return 1 - 0.28 * k
    if 175 <= h < 200:
        return 1 - 0.40 * k
    return 1.0


def tone_envelope(t):
    return 0.18 + 0.82 * math.sqrt(max(0.0, math.sin(math.pi * t / 100)))


def mute_multiplier(t, mute):
    keep, lo, hi = mute["keep"], mute["full_until"], mute["recover_at"]
    if t <= lo:
        return keep
    if t >= hi:
        return 1.0
    return keep + (1 - keep) * smoothstep((t - lo) / (hi - lo))


def family_source(seed, kind, tint):
    L, C, h = hex_to_oklch(seed)
    if kind == "neutral":
        if tint == "from-seed":
            return C, h
        return TINTS[tint]
    return C, h


def stop_color(seed, mode, tone, vividness=50, kind="chromatic", tint="none", mute=None, source=None):
    seed = normalize_hex(seed)
    if tone <= 0:
        return {"L": 0.0, "C": 0.0, "h": 0.0, "mapped": False, "hex": "#000000"}
    if tone >= 100:
        return {"L": 1.0, "C": 0.0, "h": 0.0, "mapped": False, "hex": "#ffffff"}
    Cs, hs = family_source(seed, kind, tint) if source is None else source[1:]
    L = tone_lightness(tone)
    h = stop_hue(hs, tone)
    base = Cs if kind == "neutral" else 0.35 * Cs + 0.117
    wanted = (
        base
        * vividness_factor(vividness)
        * balance_factor(h)
        * pale_factor(h, tone)
        * tone_envelope(tone)
        * (1.0 if mode == "light" else 0.85)
    )
    cmax = max_chroma(L, h)
    mapped = wanted > cmax and not in_gamut(oklch_to_linear(L, wanted, h))
    C = cmax if mapped else wanted
    if mute and mode == "dark" and kind == "chromatic":
        C = min(wanted, cmax) * mute_multiplier(tone, mute)
    return {"L": L, "C": C, "h": h, "mapped": mapped, "hex": oklch_to_hex(L, C, h)}


def normalize_pin(pin, stops):
    mode, stop, policy = pin.get("mode"), pin.get("stop"), pin.get("policy")
    if mode not in ("light", "dark") or stop not in stops:
        raise PaletteError("pin must name light or dark and a stop in the stop list")
    color = normalize_hex(pin.get("hex", ""))
    endpoint = {0: "#000000", 100: "#ffffff"}.get(stop)
    if endpoint and color != endpoint:
        raise PaletteError("pin at stop %s must be %s" % (stop, endpoint))
    normalized = {"mode": mode, "stop": stops[stops.index(stop)], "hex": color, "policy": policy}
    if policy == "pin-near":
        limit = pin.get("max_delta_e")
        if not isinstance(limit, (int, float)) or not math.isfinite(limit) or limit < 0:
            raise PaletteError("pin-near requires a non-negative max_delta_e")
        normalized["max_delta_e"] = limit
    elif policy not in ("pin-exact", "pin-pull") or "max_delta_e" in pin:
        raise PaletteError("invalid pin policy or max_delta_e on a pin other than pin-near")
    return normalized


def normalize_pins(pins, stops, fid):
    by_position = {}
    for raw in pins:
        pin = normalize_pin(raw, stops)
        key = (pin["mode"], pin["stop"])
        if key in by_position:
            raise PaletteError("duplicate pin for %s %s stop %s" % (fid, *key))
        by_position[key] = pin
    return [by_position[key] for key in sorted(by_position)]


def normalize_request(req):
    families = req.get("families") or []
    if not families:
        raise PaletteError("the family list is empty")
    seen = set()
    out_families = []
    for fam in families:
        fid = fam.get("id", "")
        if not ID_PATTERN.match(fid) or fid in ("black", "white"):
            raise PaletteError("bad family id: %r" % (fid,))
        if fid in seen:
            raise PaletteError("duplicate family id: %s" % fid)
        seen.add(fid)
        kind = fam.get("kind", "chromatic")
        if kind not in ("chromatic", "neutral"):
            raise PaletteError("bad kind for %s: %r" % (fid, kind))
        if kind == "neutral" and fid in ROLE_IDS:
            raise PaletteError("neutral family cannot use role id %s" % fid)
        out_families.append({"id": fid, "seed": normalize_hex(fam.get("seed", "")), "kind": kind, "name": fam.get("name", fid)})
    vividness = req.get("vividness", 50)
    if not isinstance(vividness, (int, float)) or not 0 <= vividness <= 100:
        raise PaletteError("vividness must be in [0, 100]")
    tint = req.get("gray_tint", "none")
    if tint not in ("none", "warm", "cool", "from-seed"):
        raise PaletteError("bad gray tint: %r" % (tint,))
    modes = req.get("modes") or ["light", "dark"]
    if any(m not in ("light", "dark") for m in modes):
        raise PaletteError("modes must be light or dark")
    stops = req.get("stops") or DEFAULT_STOPS
    if any(not isinstance(s, (int, float)) or not 0 <= s <= 100 for s in stops):
        raise PaletteError("a stop is outside [0, 100]")
    if any(b <= a for a, b in zip(stops, stops[1:])):
        raise PaletteError("stops must be strictly increasing")
    if len(stops) < 2:
        raise PaletteError("at least two stops are required")
    if seen & ROLE_IDS and not any(0 < s < 100 for s in stops):
        raise PaletteError("role families require an inner stop")
    for raw, family in zip(families, out_families):
        if raw.get("pins"):
            family["pins"] = normalize_pins(raw["pins"], stops, family["id"])
    mute = req.get("mute")
    if mute is not None:
        allowed = {"keep", "full_until", "recover_at", "families"}
        if set(mute) - allowed:
            raise PaletteError("unknown mute field")
        if not 0 <= mute["keep"] <= 1:
            raise PaletteError("mute keep must be in [0, 1]")
        if mute["full_until"] not in stops or mute["recover_at"] not in stops:
            raise PaletteError("mute stops must be in the stop list")
        if mute["recover_at"] <= mute["full_until"]:
            raise PaletteError("recover_at must be after full_until")
        by_id = {f["id"]: f for f in out_families}
        for fid in mute.get("families", {}):
            if fid not in by_id:
                raise PaletteError("mute names unknown family: %s" % fid)
            if by_id[fid]["kind"] == "neutral":
                raise PaletteError("mute names neutral family: %s" % fid)
    return {
        "families": out_families,
        "vividness": vividness,
        "gray_tint": tint,
        "modes": [m for m in ("light", "dark") if m in modes],
        "mute": mute,
        "stops": list(stops),
    }


def family_mute(req, fid):
    mute = req["mute"]
    if not mute:
        return None
    keep = mute.get("families", {}).get(fid, mute["keep"])
    return {"keep": keep, "full_until": mute["full_until"], "recover_at": mute["recover_at"]}


def build_ramp(req, fam, mode):
    ramp, mapped = {}, []
    for t in req["stops"]:
        col = stop_color(
            fam["seed"], mode, t, req["vividness"], fam["kind"], fam.get("tint", req["gray_tint"]), family_mute(req, fam["id"])
        )
        ramp[str(t)] = col["hex"]
        if col["mapped"]:
            mapped.append(t)
    return ramp, mapped


def hue_diff(a, b):
    return (a - b + 180) % 360 - 180


def lerp(a, b, amount):
    return tuple(x + (y - x) * amount for x, y in zip(a, b))


def mix_oklch(a, b, amount):
    L, C = lerp(a[:2], b[:2], amount)
    ah, bh = a[2], b[2]
    if a[1] < 1e-7:
        ah = bh
    if b[1] < 1e-7:
        bh = ah
    return L, C, (ah + amount * hue_diff(bh, ah)) % 360


def pin_interval(points, stop):
    left = right = points[0]
    for point in points:
        right = point
        if stop <= right:
            break
        left = right
    amount = 0 if left == right else (stop - left) / (right - left)
    return left, right, amount


def mapped_color(L, C, h):
    L = min(1.0, max(0.0, L))
    if in_gamut(oklch_to_linear(L, C, h)):
        return (L, C, h), False
    return (L, max_chroma(L, h), h), True


def near_enough(pin, target, candidate, limit):
    distance = math.dist(oklch_to_oklab(*target), oklch_to_oklab(*candidate)) * 100
    return distance <= limit and delta_e(pin, oklch_to_hex(*candidate)) <= limit


def near_color(pin, generated, limit):
    target = hex_to_oklch(pin)
    if near_enough(pin, target, generated, limit):
        return generated, False
    low, high = 0.0, 1.0
    chosen = target, False
    for _ in range(18):
        mid = (low + high) / 2
        mixed, mapped = mapped_color(*mix_oklch(target, generated, mid))
        if near_enough(pin, target, mixed, limit):
            low, chosen = mid, (mixed, mapped)
        else:
            high = mid
    return chosen


def pin_result(pin, generated):
    color = pin["hex"]
    policy = pin["policy"]
    if policy == "pin-pull" and pin["stop"] not in (0, 100):
        return mapped_color(*mix_oklch(generated, hex_to_oklch(color), 0.35))
    if policy == "pin-near":
        return near_color(color, generated, pin["max_delta_e"])
    return hex_to_oklch(color), False


def spread_delta(stop, points, deltas):
    left, right, amount = pin_interval(points, stop)
    if left == right:
        return lerp((0, 0, 0), deltas[left], smoothstep(1 - abs(stop - left) / 25))
    return lerp(deltas[left], deltas[right], smoothstep(amount))


def pinned_base(req, fam, mode, sources):
    points = sorted(sources)
    mute = family_mute(req, fam["id"])
    for stop in req["stops"]:
        left, right, amount = pin_interval(points, stop)
        source = mix_oklch(sources[left], sources[right], amount)
        yield stop, stop_color(fam["seed"], mode, stop, req["vividness"], fam["kind"], mute=mute, source=source)


def spread_pin_colors(base, results, deltas):
    points = sorted(deltas)
    ramp, mapped = {}, []
    for stop, color in base.items():
        if stop in results:
            lch, changed = results[stop]
            hex_color = oklch_to_hex(*lch)
        elif stop in (0, 100):
            hex_color, changed = color["hex"], False
        else:
            lab = oklch_to_oklab(*stop_components(color))
            adjusted = tuple(a + b for a, b in zip(lab, spread_delta(stop, points, deltas)))
            gamut_color, changed = mapped_color(*oklab_to_oklch(*adjusted))
            hex_color = oklch_to_hex(*gamut_color)
        ramp[str(stop)] = hex_color
        if changed or color["mapped"]:
            mapped.append(stop)
    return ramp, mapped


def stop_components(color):
    return color["L"], color["C"], color["h"]


def build_pinned_ramp(req, fam, mode, pins):
    sources = {pin["stop"]: hex_to_oklch(pin["hex"]) for pin in pins}
    base = dict(pinned_base(req, fam, mode, sources))
    results = {pin["stop"]: pin_result(pin, stop_components(base[pin["stop"]])) for pin in pins}
    deltas = {}
    for stop, (color, _) in results.items():
        original = oklch_to_oklab(*stop_components(base[stop]))
        received = oklch_to_oklab(*color)
        deltas[stop] = tuple(b - a for a, b in zip(original, received))
    return spread_pin_colors(base, results, deltas)


def ramp_diagnostics(ramp, mapped, stops):
    lums = [luminance(ramp[str(t)]) for t in stops]
    monotonic = all(b >= a - 1e-6 for a, b in zip(lums, lums[1:]))
    steps = [delta_e(ramp[str(a)], ramp[str(b)]) for a, b in zip(stops, stops[1:])]
    ref = min(stops, key=lambda t: abs(t - 50))
    ref_h = hex_to_oklch(ramp[str(ref)])[2]
    drift, risks = 0.0, []
    for t in stops:
        L, C, h = hex_to_oklch(ramp[str(t)])
        if C < 0.015:
            continue
        d = hue_diff(h, ref_h)
        drift = max(drift, abs(d))
        if 230 <= ref_h < 285 and d > 12 and "blue-to-purple" not in risks:
            risks.append("blue-to-purple")
        if 70 <= ref_h < 115 and d < -12 and "yellow-to-brown" not in risks:
            risks.append("yellow-to-brown")
    return {
        "monotonic": monotonic,
        "min_delta_e": round(min(steps), 2),
        "max_delta_e": round(max(steps), 2),
        "max_hue_drift": round(drift, 2),
        "risks": risks,
        "mapped_stops": mapped,
    }


def balance_report(ramps, req, mode):
    ref = min(req["stops"], key=lambda t: abs(t - 50))
    chroma = {
        f["id"]: hex_to_oklch(ramps[f["id"]][mode][str(ref)])
        for f in req["families"]
        if f["kind"] == "chromatic"
    }
    ids = sorted(chroma)
    if len(ids) < 2:
        return None
    pairs = [
        (round(delta_e(ramps[a][mode][str(ref)], ramps[b][mode][str(ref)]), 2), a, b)
        for i, a in enumerate(ids)
        for b in ids[i + 1:]
    ]
    closest = min(pairs)
    most = max(ids, key=lambda i: chroma[i][1])
    least = min(ids, key=lambda i: chroma[i][1])
    ratio = chroma[most][1] / chroma[least][1] if chroma[least][1] > 1e-9 else None
    return {
        "closest_pair": [closest[1], closest[2]],
        "closest_delta_e": closest[0],
        "most_chromatic": most,
        "least_chromatic": least,
        "chroma_ratio": None if ratio is None else round(ratio, 2),
    }


def nearest_stop(stops, tone, inner=False):
    pool = [s for s in stops if 0 < s < 100] if inner else stops
    return min(pool, key=lambda s: (abs(s - tone), abs(s - 50)))


def seed_stop(req, fam):
    L, C, h = hex_to_oklch(fam["seed"])
    best, best_de = None, None
    for t in req["stops"]:
        if t <= 0 or t >= 100:
            continue
        col = stop_color(fam["seed"], "light", t, req["vividness"], fam["kind"], fam.get("tint", req["gray_tint"]))
        de = delta_e(col["hex"], fam["seed"])
        if best_de is None or de < best_de:
            best, best_de = t, de
    return best


class RoleBuilder:
    def __init__(self, req, ramps, mode, neutral_id, seed_stops):
        self.req = req
        self.ramps = ramps
        self.mode = mode
        self.stops = req["stops"]
        self.neutral = ramps[neutral_id][mode]
        self.seed_stops = seed_stops
        self.warnings = []
        self.checks = []
        self.pick = self.pick_mode

    def pick_mode(self, light, dark):
        return light if self.mode == "light" else dark

    def n(self, light, dark=None):
        tone = self.pick_mode(light, light if dark is None else dark)
        return self.neutral[str(nearest_stop(self.stops, tone))]

    def surfaces(self):
        return {
            "background": self.n(95, 10),
            "surface": self.n(100, 15),
            "card": self.n(100, 10),
        }

    def grounds_for(self, extra=None):
        base = list(self.surfaces().values())
        if extra is None:
            return base
        return [composite(extra[0], extra[1], g) if extra[1] < 1 else extra[0] for g in base]

    def search(self, ramp, start_tone, need, grounds, token):
        order = sorted(
            self.stops,
            key=lambda s: (abs(s - start_tone), 0 if (s < start_tone) == (self.mode == "light") else 1),
        )
        best, best_ratio = None, -1.0
        for s in order:
            ratio = min(contrast_ratio(ramp[str(s)], g) for g in grounds)
            if ratio > best_ratio:
                best, best_ratio = s, ratio
            if ratio >= need:
                break
        self.record_check(token, start_tone, best, grounds, best_ratio, need)
        return ramp[str(best)]

    def record_check(self, token, preferred, chosen, grounds, ratio, need):
        measured = truncate_ratio(ratio)
        record = {
            "token": token, "mode": self.mode, "chosen_stop": chosen,
            "preferred_stop": preferred, "grounds": grounds,
            "ratio": measured, "need": need, "pass": measured >= need,
        }
        if measured < need:
            record["note"] = "no stop reaches %.1f:1" % need
            self.warnings.append("%s %s: %s, best %.2f" % (self.mode, token, record["note"], measured))
        elif chosen != preferred:
            record["note"] = "moved to stop %s" % chosen
        self.checks.append(record)

    def content_on(self, fill, prefer_dark_first=False):
        dark_first = prefer_dark_first or self.mode == "dark"
        first_tone, second_tone = (5, 100) if dark_first else (100, 5)
        first = self.neutral[str(nearest_stop(self.stops, first_tone))]
        second = self.neutral[str(nearest_stop(self.stops, second_tone))]
        r1, r2 = contrast_ratio(first, fill), contrast_ratio(second, fill)
        if r1 >= 4.5 or r1 >= r2:
            best, best_r = first, r1
        else:
            best, best_r = second, r2
        if best_r < 4.5:
            end = self.neutral[str(self.stops[0])] if luminance(fill) > 0.18 else self.neutral[str(self.stops[-1])]
            if contrast_ratio(end, fill) > best_r:
                best = end
        return best

    def darker_fill(self, fill, surfaces):
        r, g, b = hex_to_rgb(fill)
        for i in range(1, 101):
            cand = rgb_to_hex([round(c * (1 - i / 100)) for c in (r, g, b)])
            if all(contrast_ratio(cand, s) >= 3 for s in surfaces):
                return cand
        return "#000000"

    def seed_passes_dark(self, seed, fid):
        content = self.content_on(seed, fid == "warning")
        return contrast_ratio(content, seed) >= 4.5 and all(
            contrast_ratio(seed, s) >= 3 for s in self.surfaces().values()
        )

    def fill_stop(self, fid, intent, ramp, seed, seed_t, surfaces):
        if self.mode == "light":
            return seed_t, True
        if self.seed_passes_dark(seed, fid):
            if ramp[str(seed_t)] == seed:
                return seed_t, True
            reason = "seed pin unavailable"
        else:
            reason = "seed fails contrast"
        self.warnings.append("dark %s fill: %s, searching from stop 70" % (intent, reason))
        inner = sorted(
            [t for t in self.stops if 0 < t < 100],
            key=lambda t: (abs(t - 70), -t),
        )
        for tone in inner:
            color = ramp[str(tone)]
            on_fill = self.content_on(color, fid == "warning")
            if contrast_ratio(on_fill, color) >= 4.5 and all(contrast_ratio(color, s) >= 3 for s in surfaces):
                return tone, False
        self.warnings.append("dark %s fill: no stop passes, using the nearest inner stop to 70" % intent)
        return nearest_stop(self.stops, 70, inner=True), False

    def family_tint(self, ramp, fill_tone, is_accent, surfaces):
        preferred = self.pick_mode(85, 30 if is_accent else 75)
        available = [tone for tone in self.stops if tone != fill_tone]
        tone = min(available, key=lambda t: (abs(t - preferred), -t if self.mode == "light" else t))
        color = ramp[str(tone)]
        if self.mode == "dark" and not is_accent:
            return color + "3d", [composite(color, 0x3d / 255, surface) for surface in surfaces]
        return color, [color]

    def family_roles(self, fid, intent, is_accent):
        ramp = self.ramps[fid][self.mode]
        surfaces = list(self.surfaces().values())
        seed = next(f["seed"] for f in self.req["families"] if f["id"] == fid)
        seed_t = self.seed_stops[fid]
        tone, exact = self.fill_stop(fid, intent, ramp, seed, seed_t, surfaces)
        fill = ramp[str(tone)]
        if self.mode == "light" and any(contrast_ratio(fill, s) < 3 for s in surfaces):
            self.warnings.append(
                "light %s fill %s is under 3:1 against a surface; first darker colour that passes: %s"
                % (intent, fill, self.darker_fill(fill, surfaces))
            )
        on_fill = self.content_on(fill, fid == "warning")
        tint, tint_grounds = self.family_tint(ramp, tone, is_accent, surfaces)
        text_grounds = surfaces + tint_grounds
        start_tone = seed_t if exact else self.pick_mode(45, 80)
        text = self.search(ramp, start_tone, 4.5, text_grounds, intent + "-text")
        tint_token = "accent" if is_accent else intent + "-muted"
        on_tint = self.search(ramp, self.pick_mode(25, 80), 4.5, tint_grounds, tint_token + "-foreground")
        ring = self.search(ramp, tone, 3.0, surfaces, "ring") if is_accent else None
        border = self.search(ramp, self.pick_mode(80, 65), 3.0, surfaces, intent + "-border") if not is_accent else None
        return {
            "fill": fill,
            "on_fill": on_fill,
            "tint": tint,
            "text": text,
            "on_tint": on_tint,
            "ring": ring,
            "border": border,
        }

    def build(self, accent_id, status_ids):
        s = self.surfaces()
        roles = {**s, **{token: self.n(*tones) for token, tones in FIXED_NEUTRALS.items()}}
        roles["popover"] = self.n(100, 10)
        roles["muted"] = self.n(95, 10)
        roles["secondary"] = roles["muted"]
        roles["foreground"] = self.n(0, 100)
        roles["card-foreground"] = roles["foreground"]
        roles["popover-foreground"] = roles["foreground"]
        roles["secondary-foreground"] = roles["foreground"]
        surfaces = list(s.values())
        roles["muted-foreground"] = self.search(
            self.neutral, self.pick_mode(30, 65), 4.5, surfaces + [roles["muted"]], "muted-foreground"
        )
        roles["secondary-icon"] = self.search(self.neutral, self.pick_mode(45, 65), 3.0, surfaces, "secondary-icon")
        roles["overlay-hover"] = self.n(0, 100) + "0d"
        roles["overlay-pressed"] = self.n(0, 100) + "1a"
        roles["border"] = composite(
            self.n(0, 100), 0x14 / 255 if self.mode == "light" else 0x1a / 255, roles["background"]
        )
        edge = self.search(self.neutral, self.pick_mode(60, 50), 3.0, surfaces, "input")
        roles["input"] = edge
        roles["inverted"] = self.n(10, 95)
        roles["inverted-foreground"] = self.n(95, 10)
        if accent_id:
            r = self.family_roles(accent_id, "primary", True)
            roles["primary"] = r["fill"]
            roles["primary-foreground"] = r["on_fill"]
            roles["accent"] = r["tint"]
            roles["accent-foreground"] = r["on_tint"]
            roles["primary-text"] = r["text"]
            roles["ring"] = r["ring"]
        else:
            roles["ring"] = edge
        for fid, intent in status_ids.items():
            r = self.family_roles(fid, intent, False)
            roles[intent] = r["fill"]
            roles[intent + "-foreground"] = r["on_fill"]
            roles[intent + "-muted"] = r["tint"]
            roles[intent + "-muted-foreground"] = r["on_tint"]
            roles[intent + "-text"] = r["text"]
            roles[intent + "-icon"] = r["text"]
            roles[intent + "-border"] = r["border"]
        return roles


def effective_family(fam):
    if fam["id"] not in ROLE_IDS and fam["id"] != "neutral":
        return fam
    if hex_to_oklch(fam["seed"])[1] < 0.02:
        return {**fam, "kind": "neutral", "tint": "from-seed"}
    if fam["id"] == "neutral":
        return {**fam, "kind": "neutral"}
    return fam


def default_neutral(ids):
    fid = "neutral"
    while fid in ids:
        fid += "-0"
    return {"id": fid, "seed": "#808080", "kind": "neutral", "name": fid}


def seed_pin(fam, mode, tone, dark_roles):
    if tone is None:
        return None
    fid, seed = fam["id"], fam["seed"]
    if fam["kind"] == "neutral":
        enabled = seed not in ("#000000", "#ffffff")
    else:
        enabled = fid in ROLE_IDS and (mode == "light" or dark_roles.seed_passes_dark(seed, fid))
    if enabled:
        return {"mode": mode, "stop": tone, "hex": seed, "policy": "pin-exact"}
    return None


def describe_pin(pin, ramp):
    received = ramp[str(pin["stop"])]
    return {**pin, "received": received, "delta_e": delta_e(received, pin["hex"])}


def build_mode(req, fam, mode, pins):
    ramp, mapped = build_pinned_ramp(req, fam, mode, pins) if pins else build_ramp(req, fam, mode)
    diagnostics = ramp_diagnostics(ramp, mapped, req["stops"])
    diagnostics["pins"] = [describe_pin(pin, ramp) for pin in pins]
    return ramp, diagnostics


def build_family(req, fam, tone, dark_roles):
    ramps, diagnostics = {}, {}
    for mode in req["modes"]:
        explicit = [pin for pin in fam.get("pins", []) if pin["mode"] == mode]
        auto = seed_pin(fam, mode, tone, dark_roles)
        if auto and any(pin["stop"] == tone for pin in explicit):
            auto = None
        pins = sorted(explicit + ([auto] if auto else []), key=lambda pin: pin["stop"])
        ramp, diag = build_mode(req, fam, mode, pins)
        if not diag["monotonic"] and auto and mode == "dark" and fam["kind"] == "chromatic":
            pins = explicit
            ramp, diag = build_mode(req, fam, mode, pins)
        if pins and not diag["monotonic"]:
            raise PaletteError("%s %s ramp is not monotonic after pins" % (fam["id"], mode))
        ramps[mode], diagnostics[mode] = ramp, diag
    return ramps, diagnostics


def collect_ramps(req, families):
    neutral = next((fam for fam in families if fam["id"] not in ROLE_IDS and fam["kind"] == "neutral"), None)
    fallback = default_neutral({fam["id"] for fam in families})
    neutral = neutral or fallback
    ramps, diagnostics, errors = {}, {}, []
    seed_stops = {fam["id"]: seed_stop(req, fam) for fam in families}
    neutral_id = neutral["id"]
    try:
        ramps[neutral_id], diagnostics[neutral_id] = build_family(req, neutral, seed_stops.get(neutral_id), None)
    except PaletteError as err:
        errors.append(str(err))
        neutral_id = fallback["id"]
        ramps[neutral_id], diagnostics[neutral_id] = build_family(req, fallback, None, None)
    dark_roles = RoleBuilder(req, ramps, "dark", neutral_id, seed_stops) if "dark" in req["modes"] else None
    for fam in families:
        fid = fam["id"]
        if fid == neutral["id"]:
            continue
        try:
            ramps[fid], diagnostics[fid] = build_family(req, fam, seed_stops[fid], dark_roles)
        except PaletteError as err:
            errors.append(str(err))
    return ramps, diagnostics, seed_stops, neutral_id, errors


def generate(request):
    req = normalize_request(request)
    families = [effective_family(fam) for fam in req["families"]]
    ramps, diagnostics, seed_stops, neutral_id, errors = collect_ramps(req, families)
    successful = [fam for fam in families if fam["id"] in ramps]
    balance = {m: balance_report(ramps, {**req, "families": successful}, m) for m in req["modes"]}
    accent_id = "accent" if "accent" in ramps else None
    status_ids = {fid: STATUS_ROLES[fid] for fid in STATUS_ROLES if fid in ramps}
    roles, warnings, contrast = {}, [], []
    for mode in req["modes"]:
        builder = RoleBuilder(req, ramps, mode, neutral_id, seed_stops)
        roles[mode] = builder.build(accent_id, status_ids)
        warnings.extend(builder.warnings)
        contrast.extend(builder.checks)
    for fid, per_mode in diagnostics.items():
        for mode, diag in per_mode.items():
            if not diag["monotonic"]:
                warnings.append("%s %s ramp is not monotonic" % (fid, mode))
    body = {"families": ramps, "roles": roles}
    digest = hashlib.sha256(json.dumps(body, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
    return {
        "receipt": {
            "schema": RECEIPT_SCHEMA,
            "method": METHOD,
            "method_version": METHOD_VERSION,
            "build": BUILD_ID,
            "sha256": digest,
            "request": req,
        },
        "families": ramps,
        "seed_stops": seed_stops,
        "roles": roles,
        "diagnostics": diagnostics,
        "balance": balance,
        "warnings": warnings,
        "errors": errors,
        "contrast": contrast,
    }


def css_block(selector, lines):
    return "%s {\n%s\n}\n" % (selector, "\n".join("  %s" % l for l in lines))


def to_css(out):
    light = out["receipt"]["request"]["modes"]
    blocks = []
    for mode in light:
        selector = ":root" if mode == "light" else ".dark"
        lines = []
        for fid in sorted(out["families"]):
            ramp = out["families"][fid][mode]
            for t in sorted(ramp, key=int):
                lines.append("--color-%s-%s: %s;" % (fid, t, ramp[t]))
        for name in sorted(out["roles"][mode]):
            lines.append("--%s: %s;" % (name, out["roles"][mode][name]))
        blocks.append(css_block(selector, lines))
    return "\n".join(blocks)


ROLE_PAIRS = [
    ("foreground", "background", 4.5),
    ("foreground", "card", 4.5),
    ("card-foreground", "card", 4.5),
    ("popover-foreground", "popover", 4.5),
    ("muted-foreground", "background", 4.5),
    ("muted-foreground", "muted", 4.5),
    ("secondary-foreground", "secondary", 4.5),
    ("primary-foreground", "primary", 4.5),
    ("accent-foreground", "accent", 4.5),
    ("inverted-foreground", "inverted", 4.5),
    ("primary", "background", 3.0),
    ("input", "background", 3.0),
    ("input", "card", 3.0),
    ("ring", "background", 3.0),
    ("ring", "card", 3.0),
]
ROLE_PAIRS += [("foreground", "surface", 4.5), ("input", "surface", 3.0)]
for _surface in SURFACES:
    ROLE_PAIRS.extend([
        ("primary-icon", _surface, 3.0),
        ("secondary-icon", _surface, 3.0),
        ("primary-text", _surface, 4.5),
    ])
    if _surface != "background":
        ROLE_PAIRS.extend([
            ("muted-foreground", _surface, 4.5),
            ("primary", _surface, 3.0),
        ])
ROLE_PAIRS += [("ring", "surface", 3.0), ("primary-text", "accent", 4.5)]
for _intent in ("destructive", "success", "warning", "info"):
    ROLE_PAIRS += [
        (_intent + "-foreground", _intent, 4.5),
        (_intent + "-muted-foreground", _intent + "-muted", 4.5),
        (_intent + "-text", "background", 4.5),
        (_intent + "-text", "card", 4.5),
        (_intent + "-text", "surface", 4.5),
        (_intent + "-text", _intent + "-muted", 4.5),
        (_intent + "-border", "background", 3.0),
        (_intent, "background", 3.0),
    ]
    for _surface in ("surface", "card"):
        ROLE_PAIRS += [
            (_intent + "-border", _surface, 3.0),
            (_intent, _surface, 3.0),
        ]
    ROLE_PAIRS.extend((_intent + "-icon", surface, 3.0) for surface in SURFACES)


def resolve(value, ground):
    if value is None:
        return None
    digits = value.lstrip("#")
    if len(digits) == 8:
        alpha = int(digits[6:], 16) / 255
        return composite("#" + digits[:6], alpha, ground)
    return normalize_hex(value)


def concrete_role(value):
    return isinstance(value, str) and bool(re.fullmatch(r"#?(?:[a-fA-F0-9]{3}|[a-fA-F0-9]{6}|[a-fA-F0-9]{8})", value))


def contrasting_content(fill, roles):
    preferred = [roles.get("content-on-dark"), roles.get("content-on-light")]
    choices = [normalize_hex(color) for color in preferred if color and HEX_PATTERN.fullmatch(color)]
    if choices:
        best = max(choices, key=lambda color: contrast_ratio(color, fill))
        if contrast_ratio(best, fill) >= 4.5:
            return best
    return max(("#ffffff", "#000000"), key=lambda color: contrast_ratio(color, fill))


def valid_status_color(color):
    L, C, _ = hex_to_oklch(color)
    return 0.20 <= L <= 0.95 and C >= 0.03


def reduce_status_chroma(L, C, h):
    for _ in range(40):
        if in_gamut(oklch_to_linear(L, C, h)):
            break
        C *= 0.9
    return oklch_to_hex(L, C, h)


def solve_status_text(fill, base_fill, grounds):
    def passes(color):
        return min(contrast_ratio(color, ground) for ground in grounds) >= 4.58

    if valid_status_color(fill) and passes(fill):
        return fill
    L, C, h = hex_to_oklch(fill)
    if not valid_status_color(fill):
        _, C, h = hex_to_oklch(base_fill)
    end = 0 if sum(map(luminance, grounds)) / len(grounds) > 0.18 else 1
    if not passes(reduce_status_chroma(end, C, h)):
        return None
    low, high = 0.0, 1.0
    for _ in range(32):
        mid = (low + high) / 2
        if passes(reduce_status_chroma(L + (end - L) * mid, C, h)):
            high = mid
        else:
            low = mid
    color = reduce_status_chroma(L + (end - L) * high, C, h)
    return color if valid_status_color(color) else None


def derive_status_text(roles, base, overrides, intent):
    surfaces = [roles.get(name) for name in SURFACES]
    tint_token, text_token = intent + "-muted", intent + "-text"
    tint = roles.get(tint_token)
    fill, base_fill = roles[intent], base.get(intent)
    if not all(map(concrete_role, [fill, base_fill, *surfaces])):
        return {}
    page, surface, card = [resolve(color, "#ffffff") for color in surfaces]
    fill = resolve(fill, page)
    base_fill = resolve(base_fill, page)
    values = {}
    if {intent, text_token, *SURFACES}.intersection(overrides):
        text = overrides.get(text_token) or solve_status_text(fill, base_fill, [surface, card])
        values.update({text_token: text, intent + "-icon": text, intent + "-border": text})
    if {intent, tint_token, "surface", "background"}.intersection(overrides) and concrete_role(tint):
        values[intent + "-muted-foreground"] = solve_status_text(fill, base_fill, [resolve(tint, surface)])
    return values


def derive_status(roles, base, overrides, intent):
    if intent not in roles:
        return
    values = derive_status_text(roles, base, overrides, intent)
    fill, page = roles[intent], roles.get("background")
    content_inputs = {intent, "background", "content-on-dark", "content-on-light"}
    if content_inputs.intersection(overrides) and concrete_role(fill) and concrete_role(page):
        values[intent + "-foreground"] = contrasting_content(resolve(fill, resolve(page, "#ffffff")), roles)
    for token, value in values.items():
        if token in overrides:
            continue
        if value is None:
            raise PaletteError("cannot derive %s at 4.58:1 with the required chroma and lightness" % token)
        roles[token] = value


def derive_roles(base, overrides):
    roles = {**base, **overrides}
    for intent in STATUS_ROLES.values():
        derive_status(roles, base, overrides, intent)
    return roles


def check_tokens(tokens, modes, pairs):
    results = []
    missing = []
    for mode in modes:
        set_ = tokens.get(mode)
        if set_ is None:
            missing.append("%s missing mode FAIL" % mode)
            set_ = {}
        page = resolve(set_.get("background"), "#ffffff") if set_.get("background") else "#ffffff"
        for fg, bg, need, under in pairs:
            label = "%s over %s" % (bg, under) if under else bg
            absent = [name for name in (fg, bg, under) if name and not set_.get(name)]
            if absent:
                missing.append("%s %s on %s missing %s FAIL" % (mode, fg, label, ", ".join(absent)))
                continue
            ground = resolve(set_[bg], resolve(set_[under], page) if under else page)
            color = resolve(set_[fg], ground)
            ratio = truncate_ratio(contrast_ratio(color, ground))
            results.append((mode, fg, label, ratio, need, ratio >= need))
    return results, missing


def load_tokens(path):
    with open(path) as fh:
        return json.load(fh)


def add_cli_pins(families, entries):
    by_id = {family["id"]: family for family in families}
    for entry in entries:
        try:
            location, settings = entry.split("=", 1)
            fid, mode, stop = location.split(":")
            color, policy, *limits = settings.split(":")
            pin = {"mode": mode, "stop": int(stop), "hex": color, "policy": policy}
            if limits:
                limit, = limits
                pin["max_delta_e"] = float(limit)
        except ValueError:
            raise PaletteError("pin must be ID:MODE:STOP=HEX:POLICY[:MAX_DELTA_E]") from None
        if fid not in by_id:
            raise PaletteError("pin names unknown family: %s" % fid)
        by_id[fid].setdefault("pins", []).append(pin)


def required_pairs(request):
    unused = set()
    unused_tokens = set()
    if "families" in request:
        ids = {family["id"] for family in request["families"]}
        unused = {intent for fid, intent in STATUS_ROLES.items() if fid not in ids}
        if "accent" not in ids:
            unused_tokens = ACCENT_TOKENS
    pairs = []
    for fg, bg, need in ROLE_PAIRS:
        if fg in unused_tokens or fg.split("-", 1)[0] in unused:
            continue
        pairs.append((fg, bg, need, None))
        if bg in STATUS_TINTS:
            pairs.extend((fg, bg, need, under) for under in ("surface", "card"))
    return pairs


def cmd_ramp(args):
    families = []
    for item in args.seed:
        if "=" not in item:
            raise PaletteError("seed must be id=hex: %r" % item)
        fid, value = item.split("=", 1)
        families.append({"id": fid, "seed": value})
    for item in args.neutral or []:
        if "=" not in item:
            raise PaletteError("neutral must be id=hex: %r" % item)
        fid, value = item.split("=", 1)
        families.append({"id": fid, "seed": value, "kind": "neutral"})
    add_cli_pins(families, args.pin)
    request = {
        "families": families,
        "vividness": args.vividness,
        "gray_tint": args.gray_tint,
        "modes": ["light", "dark"] if args.modes == "both" else [args.modes],
    }
    if args.stops:
        request["stops"] = [int(s) for s in args.stops.split(",")]
    if args.mute_keep is not None:
        request["mute"] = {
            "keep": args.mute_keep,
            "full_until": args.mute_full_until,
            "recover_at": args.mute_recover_at,
        }
    out = generate(request)
    text = json.dumps(out, indent=2, sort_keys=True)
    if args.json:
        with open(args.json, "w") as fh:
            fh.write(text + "\n")
    if args.css:
        with open(args.css, "w") as fh:
            fh.write(to_css(out))
    if not args.json and not args.css:
        print(text)
    for w in out["warnings"]:
        print("warning: " + w, file=sys.stderr)
    for error in out["errors"]:
        print("error: " + error, file=sys.stderr)
    return 2 if out["errors"] else 0


def cmd_contrast(args):
    ratio = contrast_ratio(args.foreground, args.background)
    print("%.2f" % truncate_ratio(ratio))
    return 0


def cmd_check(args):
    data = load_tokens(args.tokens)
    request = data.get("receipt", {}).get("request", {})
    modes = request.get("modes", ["light", "dark"])
    if args.modes:
        modes = ["light", "dark"] if args.modes == "both" else [args.modes]
    results, missing = check_tokens(data.get("roles", data), modes, required_pairs(request))
    missing.extend("palette generation: %s FAIL" % error for error in data.get("errors", []))
    for line in missing:
        print(line)
    failed = len(missing)
    for mode, fg, bg, ratio, need, ok in results:
        print("%s %s on %s %.2f need %.1f %s" % (mode, fg, bg, ratio, need, "pass" if ok else "FAIL"))
        failed += 0 if ok else 1
    return 1 if failed else 0


def cmd_derive(args):
    base = load_tokens(args.base)
    authored = load_tokens(args.tokens)
    overrides = authored.get("roles", authored)
    if base.get("errors"):
        raise PaletteError("derive requires a base palette without generation errors")
    base_roles = base.get("roles", base)
    unexpected = set(overrides) - set(base_roles)
    if unexpected:
        raise PaletteError("base is missing modes: %s" % ", ".join(sorted(unexpected)))
    roles = {mode: derive_roles(tokens, overrides.get(mode, {})) for mode, tokens in base_roles.items()}
    print(json.dumps({"roles": roles}, indent=2, sort_keys=True))
    return 0


def build_parser():
    p = argparse.ArgumentParser(prog="palette.py", description="Seeded palettes, contrast and role checks.")
    sub = p.add_subparsers(dest="command", required=True)
    r = sub.add_parser("ramp", help="generate ramps and roles from seed colours")
    r.add_argument("--seed", action="append", required=True, metavar="ID=HEX", help="family seed, repeatable; ids accent, danger, success, warning, info also set roles")
    r.add_argument("--neutral", action="append", metavar="ID=HEX", help="neutral family seed; default is a gray family named neutral")
    r.add_argument("--pin", action="append", default=[], metavar="ID:MODE:STOP=HEX:POLICY[:MAX_DELTA_E]")
    r.add_argument("--vividness", type=float, default=50, help="0 to 100, default 50")
    r.add_argument("--gray-tint", default="none", choices=["none", "warm", "cool", "from-seed"])
    r.add_argument("--modes", default="both", choices=["light", "dark", "both"])
    r.add_argument("--stops", help="comma list of tones, default 0,5,...,100")
    r.add_argument("--mute-keep", type=float, help="dark-edge mute: share of chroma kept")
    r.add_argument("--mute-full-until", type=int, default=25)
    r.add_argument("--mute-recover-at", type=int, default=60)
    r.add_argument("--json", metavar="PATH", help="write JSON here; stdout when no output option is given")
    r.add_argument("--css", metavar="PATH", help="write CSS custom properties here")
    r.set_defaults(func=cmd_ramp)
    c = sub.add_parser("contrast", help="WCAG ratio of 2 colours")
    c.add_argument("foreground")
    c.add_argument("background")
    c.set_defaults(func=cmd_contrast)
    k = sub.add_parser("check", help="check the role pairs of a token JSON file; exit 1 on a fail")
    k.add_argument("tokens", help="JSON from ramp, or {light: {...}, dark: {...}}")
    k.add_argument("--modes", choices=["light", "dark", "both"], help="override the modes to check")
    k.set_defaults(func=cmd_check)
    d = sub.add_parser("derive", help="derive content from status fill overrides and a base palette")
    d.add_argument("tokens", help="JSON with per-mode token overrides")
    d.add_argument("--base", required=True, help="JSON base palette")
    d.set_defaults(func=cmd_derive)
    return p


def main(argv=None):
    args = build_parser().parse_args(argv)
    try:
        return args.func(args)
    except PaletteError as err:
        print("error: %s" % err, file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
